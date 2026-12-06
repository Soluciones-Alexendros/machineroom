//! Generate and verify the installed skill catalog without an interpreter.
use crate::{Result, doctor::skills};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;

const START: &str = "<!-- SKILL-INDEX:START -->";
const END: &str = "<!-- SKILL-INDEX:END -->";

fn normalize_keywords(value: Option<&Value>) -> Vec<String> {
    match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect(),
        Some(Value::String(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect(),
        Some(other) => other
            .to_string()
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect(),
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
    let keywords = normalize_keywords(metadata.get("keywords"));
    let trigger_set = triggers.get(id).unwrap_or(&empty);
    let discovery_vocab: Vec<String> = trigger_set.iter().cloned().collect();
    let allowed_tools = data
        .get("allowed-tools")
        .or_else(|| data.get("allowed_tools"))
        .and_then(|value| match value {
            Value::String(text) => Some(
                text.split(|c: char| c == ',' || c.is_whitespace())
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Value::Array(items) => Some(
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            _ => None,
        })
        .unwrap_or_default();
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
        "keywords": keywords, "triggers": trigger_set,
        "entry": path, "compatibility": data.get("compatibility").unwrap_or(&json!("cursor, pi")),
        "metadata_portable": {
            "keywords": keywords.join(", "),
            "allowed-tools": allowed_tools,
            "discovery_vocab": discovery_vocab,
        }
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

#[cfg(test)]
mod tests {
    use super::{index, normalize_keywords};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn normalize_keywords_keeps_yaml_list_items() {
        let value = json!(["local-maintenance", "local", "health"]);
        assert_eq!(
            normalize_keywords(Some(&value)),
            vec![
                "local-maintenance".to_owned(),
                "local".to_owned(),
                "health".to_owned()
            ]
        );
    }

    #[test]
    fn normalize_keywords_accepts_historic_comma_string() {
        let value = Value::String("alpha, beta, gamma".into());
        assert_eq!(
            normalize_keywords(Some(&value)),
            vec!["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned()]
        );
    }

    #[test]
    fn catalog_keywords_match_shared_fixture() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let fixture_path = root.join("tools/skill-index/fixtures/expected_keywords.json");
        let fixture: BTreeMap<String, Vec<String>> =
            serde_json::from_str(&fs::read_to_string(fixture_path).unwrap()).unwrap();
        let generated = index(&root).unwrap();
        let skills = generated["skills"].as_array().unwrap();
        assert_eq!(skills.len(), fixture.len());
        for skill in skills {
            let name = skill["name"].as_str().unwrap();
            let keywords: Vec<String> = skill["keywords"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            assert_eq!(
                &keywords,
                fixture.get(name).unwrap(),
                "keywords drifted for {name}"
            );
            assert!(
                keywords.iter().all(|word| !word.contains('[') && !word.contains('\'')),
                "mangled keyword in {name}: {keywords:?}"
            );
        }
    }
}
