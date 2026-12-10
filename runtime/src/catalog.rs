//! Generate and verify the installed skill catalog without an interpreter.
use crate::{Result, doctor::skills};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const START: &str = "<!-- SKILL-INDEX:START -->";
const END: &str = "<!-- SKILL-INDEX:END -->";
const REGISTRY_PATH: &str = "skills/registry.yaml";
const REGISTRY_SCHEMA_VERSION: i64 = 1;
const RESIDUE_PARTS: [&str; 2] = ["__pycache__", ".pytest_cache"];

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

/// Parsed frontmatter of `skills/<id>/SKILL.md`; validates name and description.
fn frontmatter(root: &Path, id: &str) -> Result<Value> {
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
    Ok(data)
}

fn entry(root: &Path, id: &str, triggers: &BTreeMap<String, BTreeSet<String>>) -> Result<Value> {
    let path = format!("skills/{id}/SKILL.md");
    let data = frontmatter(root, id)?;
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

const VERSION_SOURCE: &str = "package.json";

/// Version del indice: la del producto en `package.json`, nunca un literal.
///
/// `package.json` es la fuente unica: el indice no puede quedarse atras respecto
/// al manifiesto ni declarar una version distinta a la publicada.
fn product_version(root: &Path) -> Result<String> {
    let text = fs::read_to_string(root.join(VERSION_SOURCE)).map_err(|error| {
        format!("{VERSION_SOURCE}: no se puede leer la fuente de version del indice ({error})")
    })?;
    let data: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{VERSION_SOURCE}: JSON invalido ({error})"))?;
    let version = data["version"]
        .as_str()
        .ok_or_else(|| format!("{VERSION_SOURCE}: falta la cadena 'version'"))?
        .trim();
    semver::Version::parse(version)
        .map_err(|error| format!("{VERSION_SOURCE}: '{version}' no es SemVer ({error})"))?;
    Ok(version.to_owned())
}

pub fn index(root: &Path) -> Result<Value> {
    let version = product_version(root)?;
    let names = skills(&root.join("skills"));
    if names.is_empty() {
        return Err("skill catalog is missing or empty".into());
    }
    let triggers = triggers(root)?;
    let entries: Vec<_> = names
        .into_iter()
        .map(|name| entry(root, &name, &triggers))
        .collect::<Result<_>>()?;
    Ok(json!({"version": version, "skills": entries}))
}

/// Bytes canonicos de `skill-index.json` (JSON pretty + salto final).
pub fn index_json(root: &Path) -> Result<String> {
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&index(root)?)?
    ))
}

/// Write only `skill-index.json`; docs and registry are checked elsewhere.
pub fn write_index(root: &Path) -> Result<()> {
    atomic_write(&root.join("skill-index.json"), &index_json(root)?)
}

fn registry_keywords(metadata: &Value) -> Vec<String> {
    match metadata.get("keywords") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        Some(Value::String(text)) => text
            .split(',')
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn is_residue(rel: &str) -> bool {
    // Mirrors tools/skill-index/generate.py: run-time residue stays out of the registry.
    let parts: Vec<&str> = rel.split('/').collect();
    let name = parts.last().copied().unwrap_or_default();
    parts
        .iter()
        .any(|part| RESIDUE_PARTS.contains(part) || part.starts_with(".archivado"))
        || [".pyc", ".log", ".tmp", ".bak"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || (name.starts_with("clean-routine-") && name.ends_with(".json"))
        || (name.starts_with("audit-quick-") && name.ends_with(".json"))
        || (name.starts_with("proteccion-") && (name.ends_with(".json") || name.ends_with(".zip")))
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for item in entries {
        let path = item.path();
        let rel = path
            .strip_prefix(base)?
            .to_string_lossy()
            .replace('\\', "/");
        if is_residue(&rel) {
            continue;
        }
        let meta = item.metadata()?;
        if meta.is_dir() {
            walk(&path, base, out)?;
        } else if meta.is_file() {
            out.push((rel, path));
        }
    }
    Ok(())
}

fn skill_files(skill_dir: &Path) -> Result<Vec<Value>> {
    let mut files = Vec::new();
    walk(skill_dir, skill_dir, &mut files)?;
    files.sort_by(|left, right| left.0.cmp(&right.0));
    files
        .into_iter()
        .map(|(rel, path)| {
            let mode = if fs::metadata(&path)?.permissions().mode() & 0o111 != 0 {
                "100755"
            } else {
                "100644"
            };
            let digest = format!("{:x}", Sha256::digest(fs::read(&path)?));
            Ok(json!({"path": rel, "sha256": digest, "mode": mode}))
        })
        .collect()
}

/// Registry derived from frontmatter plus the real skill trees.
fn registry(root: &Path) -> Result<Value> {
    let index = index(root)?;
    let mut entries = Vec::new();
    for row in index["skills"].as_array().into_iter().flatten() {
        let name = row["name"].as_str().ok_or("skill entry without name")?;
        let data = frontmatter(root, name)?;
        let metadata = &data["metadata"];
        entries.push(json!({
            "name": name,
            "version": metadata.get("version").and_then(Value::as_str).unwrap_or_default(),
            "description": row["description"],
            "domain": row["domain"],
            "type": row["type"],
            "compatibility": row["compatibility"],
            "keywords": registry_keywords(metadata),
            "entry": row["entry"],
            "files": skill_files(&root.join("skills").join(name))?,
        }));
    }
    Ok(json!({"schema_version": REGISTRY_SCHEMA_VERSION, "skills": entries}))
}

fn names(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_owned))
        .collect()
}

fn registry_drift(expected: &Value, observed: &Value) -> String {
    if expected["schema_version"] != observed["schema_version"] {
        return format!(
            "schema_version esperado {}, encontrado {}",
            expected["schema_version"], observed["schema_version"]
        );
    }
    let empty = Vec::new();
    let expected_skills = expected["skills"].as_array().unwrap_or(&empty);
    let observed_skills = observed["skills"].as_array().unwrap_or(&empty);
    let expected_names = names(expected_skills);
    let observed_names = names(observed_skills);
    if expected_names != observed_names {
        let missing: Vec<_> = expected_names
            .iter()
            .filter(|name| !observed_names.contains(name))
            .cloned()
            .collect();
        let extra: Vec<_> = observed_names
            .iter()
            .filter(|name| !expected_names.contains(name))
            .cloned()
            .collect();
        return format!(
            "skills esperadas {} y encontradas {} (faltan: [{}]; sobran: [{}])",
            expected_names.len(),
            observed_names.len(),
            missing.join(", "),
            extra.join(", ")
        );
    }
    for (expected, observed) in expected_skills.iter().zip(observed_skills.iter()) {
        let name = expected["name"].as_str().unwrap_or_default();
        for key in [
            "version",
            "description",
            "domain",
            "type",
            "compatibility",
            "keywords",
            "entry",
        ] {
            if expected[key] != observed[key] {
                return format!("{name}: {key} distinto del derivado");
            }
        }
        if expected["files"] != observed["files"] {
            let none = Vec::new();
            let expected_files = expected["files"].as_array().unwrap_or(&none);
            let observed_files = observed["files"].as_array().unwrap_or(&none);
            for file in expected_files {
                if !observed_files.contains(file) {
                    return format!(
                        "{name}: fichero {} ausente o con digest/mode distinto",
                        file["path"].as_str().unwrap_or_default()
                    );
                }
            }
            for file in observed_files {
                if !expected_files.contains(file) {
                    return format!(
                        "{name}: fichero {} registrado y no derivado",
                        file["path"].as_str().unwrap_or_default()
                    );
                }
            }
            return format!("{name}: files distinto del derivado");
        }
    }
    "contenido distinto del derivado".to_owned()
}

fn registry_errors(root: &Path) -> Result<Vec<String>> {
    let expected = registry(root)?;
    let path = root.join(REGISTRY_PATH);
    match fs::read_to_string(&path) {
        Ok(text) => match yaml_serde::from_str::<Value>(&text) {
            Ok(observed) if observed == expected => Ok(Vec::new()),
            Ok(observed) => Ok(vec![format!(
                "[catalog] registry desincronizado: {}",
                registry_drift(&expected, &observed)
            )]),
            Err(error) => Ok(vec![format!(
                "[catalog] registry desincronizado: {REGISTRY_PATH} ilegible ({error})"
            )]),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(vec![format!(
            "[catalog] registry desincronizado: falta {REGISTRY_PATH}"
        )]),
        Err(error) => Err(error.into()),
    }
}

pub fn table(index: &Value) -> String {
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

fn atomic_write(path: &Path, text: &str) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut staging = tempfile::NamedTempFile::new_in(parent)?;
    staging.write_all(text.as_bytes())?;
    staging.as_file().sync_all()?;
    staging.persist(path)?;
    Ok(())
}

/// Rewrite the marked catalog tables from the canonical index.
pub fn write_docs(root: &Path) -> Result<()> {
    let block = format!("{START}\n{}{END}", table(&index(root)?));
    for name in ["README.md", "docs/TAXONOMY.md"] {
        let path = root.join(name);
        let doc = fs::read_to_string(&path).map_err(|error| format!("{name}: {error}"))?;
        let (pre, rest) = doc
            .split_once(START)
            .ok_or_else(|| format!("{name} sin {START} / {END}"))?;
        let (_, post) = rest
            .split_once(END)
            .ok_or_else(|| format!("{name} sin {START} / {END}"))?;
        atomic_write(&path, &format!("{pre}{block}{post}"))?;
    }
    Ok(())
}

pub fn validate(root: &Path, existing_only: bool) -> Result<Value> {
    validate_mode(root, existing_only, false)
}

/// Write the index and the doc tables, then validate the result.
pub fn sync(root: &Path) -> Result<Value> {
    validate_mode(root, false, true)
}

fn validate_mode(root: &Path, existing_only: bool, sync_docs: bool) -> Result<Value> {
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
        atomic_write(&path, &text)?;
    }
    if sync_docs {
        write_docs(root)?;
    }
    let expected = normalize_table(&table(&generated));
    errors.extend(registry_errors(root)?);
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
