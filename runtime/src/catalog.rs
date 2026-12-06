//! Generate and verify the installed skill catalog without an interpreter.
use crate::{Result, doctor::skills};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;

const START: &str = "<!-- SKILL-INDEX:START -->";
const END: &str = "<!-- SKILL-INDEX:END -->";

fn python_string(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Array(values) => {
            let items = values
                .iter()
                .map(|value| match value.as_str() {
                    Some(text) if text.contains('\'') && !text.contains('"') => {
                        format!("\"{text}\"")
                    }
                    Some(text) => format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'")),
                    None => python_string(value),
                })
                .collect::<Vec<_>>();
            format!("[{}]", items.join(", "))
        }
        Value::Null => "None".into(),
        Value::Bool(value) => if *value { "True" } else { "False" }.into(),
        value => value.to_string(),
    }
}

fn triggers(root: &Path) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let path = root.join("tools/skill-router/intent-map.yaml");
    let mut result = BTreeMap::<String, BTreeSet<String>>::new();
    if path.is_file() {
        let data: Value = yaml_serde::from_slice(&fs::read(path)?)?;
        for intent in data["intents"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, value)| value)
        {
            let patterns: Vec<_> = intent["patterns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            for skill in intent["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                result
                    .entry(skill.into())
                    .or_default()
                    .extend(patterns.iter().cloned());
            }
        }
    }
    Ok(result)
}

fn entry(root: &Path, id: &str, triggers: &BTreeMap<String, BTreeSet<String>>) -> Result<Value> {
    let path = format!("skills/{id}/SKILL.md");
    let body = fs::read_to_string(root.join(&path))?;
    let raw = body
        .strip_prefix("---\n")
        .and_then(|text| text.split_once("\n---"))
        .ok_or_else(|| format!("{path}: missing YAML frontmatter"))?
        .0;
    let data: Value = yaml_serde::from_str(raw)?;
    if data["name"].as_str() != Some(id)
        || data["description"]
            .as_str()
            .is_none_or(|value| value.trim().is_empty())
    {
        return Err(format!("{path}: invalid name or description").into());
    }
    let metadata = &data["metadata"];
    let empty = BTreeSet::new();
    let keywords = metadata
        .get("keywords")
        .map(python_string)
        .unwrap_or_default();
    let keywords: Vec<_> = keywords
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect();
    let description: String = data["description"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(1000)
        .collect();
    Ok(json!({
        "name": id, "description": description,
        "domain": metadata.get("domain").unwrap_or(&json!("")),
        "type": metadata.get("type").unwrap_or(&json!("atomic")),
        "language": metadata.get("language").unwrap_or(&json!("en")),
        "keywords": keywords, "triggers": triggers.get(id).unwrap_or(&empty),
        "entry": path, "compatibility": data.get("compatibility").unwrap_or(&json!("cursor, pi"))
    }))
}

pub fn index(root: &Path) -> Result<Value> {
    let names = skills(&root.join("skills"));
    if names.is_empty() {
        return Err("skill catalog is missing or empty".into());
    }
    let triggers = triggers(root)?;
    let entries: Vec<_> = names
        .into_iter()
        .map(|name| entry(root, &name, &triggers))
        .collect::<Result<_>>()?;
    Ok(json!({"version": "9.0.0", "skills": entries}))
}

fn table(index: &Value) -> String {
    let mut result = String::from("| Skill | Domain | Description |\n| --- | --- | --- |\n");
    for row in index["skills"].as_array().into_iter().flatten() {
        let name = row["name"].as_str().unwrap_or_default();
        let domain = row["domain"].as_str().unwrap_or_default();
        let description = row["description"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('|', "\\|");
        result.push_str(&format!("| `{name}` | {domain} | {description} |\n"));
    }
    result
}

fn normalize_table(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            if line.starts_with('|') {
                let mut cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
                if cells.iter().all(|cell| {
                    !cell.is_empty() && cell.bytes().all(|byte| matches!(byte, b'-' | b':'))
                }) {
                    cells.fill("---");
                }
                format!("| {} |", cells.join(" | "))
            } else {
                line.to_owned()
            }
        })
        .collect()
}

pub fn validate(root: &Path, existing_only: bool) -> Result<Value> {
    let generated = index(root)?;
    let path = root.join("skill-index.json");
    let text = format!("{}\n", serde_json::to_string_pretty(&generated)?);
    let mut errors = Vec::new();
    if existing_only {
        match fs::read(&path) {
            Ok(bytes) if bytes != text.as_bytes() => {
                errors.push("[catalog] skill-index.json distinto del generador".to_owned())
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                errors.push("[catalog] falta skill-index.json".to_owned())
            }
            Err(error) => return Err(error.into()),
        }
    } else {
        let mut staging = tempfile::NamedTempFile::new_in(root)?;
        staging.write_all(text.as_bytes())?;
        staging.as_file().sync_all()?;
        staging.persist(path)?;
    }
    let expected = normalize_table(&table(&generated));
    for name in ["README.md", "docs/TAXONOMY.md"] {
        let path = root.join(name);
        if !path.is_file() {
            errors.push(format!("[catalog] falta {name}"));
            continue;
        }
        let doc = fs::read_to_string(path)?;
        match doc
            .split_once(START)
            .and_then(|(_, tail)| tail.split_once(END))
            .map(|(region, _)| normalize_table(region))
        {
            Some(region) if region == expected => {}
            Some(_) => errors.push(format!("[catalog] {name} bloque distinto del generador")),
            None => errors.push(format!("[catalog] {name} sin {START} / {END}")),
        }
    }
    Ok(json!({
        "outcome": if errors.is_empty() {"pass"} else {"fail"},
        "skills": generated["skills"].as_array().map_or(0, Vec::len),
        "errors": errors
    }))
}
