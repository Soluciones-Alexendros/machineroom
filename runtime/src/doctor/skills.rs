//! Skill catalog inventory and optional registry drift.
use super::{check, skills};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Catalog entries keyed by skill id; `None` means the frontmatter has no version.
pub(super) struct Catalog {
    entries: BTreeMap<String, Option<String>>,
    registry_present: bool,
    registry_path: String,
    drift: Vec<String>,
}

impl Catalog {
    pub(super) fn report(&self) -> Value {
        let entries: Vec<_> = self
            .entries
            .iter()
            .map(|(name, version)| json!({"name": name, "version": version}))
            .collect();
        json!({
            "count": entries.len(),
            "skills": entries,
            "registry": {
                "present": self.registry_present,
                "path": self.registry_path,
                "drift": self.drift,
            },
        })
    }

    pub(super) fn checks(&self) -> Vec<Value> {
        let missing: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(name, version)| version.is_none().then_some(name.as_str()))
            .collect();
        let (outcome, detail) = if self.entries.is_empty() {
            ("fail", "skill catalog is missing or empty".to_owned())
        } else if !missing.is_empty() {
            (
                "fail",
                format!("missing metadata.version: {}", missing.join(", ")),
            )
        } else {
            (
                "pass",
                format!("{} skills declare metadata.version", self.entries.len()),
            )
        };
        let mut checks = vec![check("skill-catalog", "contract", outcome, detail)];
        if !self.registry_present {
            checks.push(check(
                "skills-registry",
                "contract",
                "not_applicable",
                format!("no {} yet", self.registry_path),
            ));
        } else if self.drift.is_empty() {
            checks.push(check(
                "skills-registry",
                "contract",
                "pass",
                format!("registry matches {} skills", self.entries.len()),
            ));
        } else {
            checks.push(check(
                "skills-registry",
                "contract",
                "fail",
                format!("drift: {}", self.drift.join(", ")),
            ));
        }
        checks
    }
}

pub(super) fn catalog(root: &Path) -> Catalog {
    let directory = root.join("skills");
    let entries = skills(&directory)
        .into_iter()
        .map(|name| {
            let version = version_of(&directory.join(&name).join("SKILL.md"));
            (name, version)
        })
        .collect();
    let registry = root.join("skills/registry.yaml");
    let registry_path = registry.display().to_string();
    let (registry_present, drift) = match fs::read(&registry) {
        Ok(bytes) => match yaml_serde::from_slice::<Value>(&bytes) {
            Ok(data) => (true, drift(&entries, &registry_versions(&data))),
            Err(error) => (true, vec![format!("cannot parse registry: {error}")]),
        },
        Err(_) => (false, Vec::new()),
    };
    Catalog {
        entries,
        registry_present,
        registry_path,
        drift,
    }
}

pub(crate) fn version_of(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut body = String::new();
    for line in lines {
        if line.trim() == "---" {
            let data: Value = yaml_serde::from_str(&body).ok()?;
            let value = &data["metadata"]["version"];
            return value
                .as_str()
                .map(str::to_owned)
                .or_else(|| value.as_f64().map(|number| number.to_string()));
        }
        body.push_str(line);
        body.push('\n');
    }
    None
}

fn registry_versions(data: &Value) -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    let entries = data.get("skills").cloned().unwrap_or_else(|| data.clone());
    match &entries {
        Value::Array(items) => {
            for item in items {
                if let Some(name) = item["name"].as_str().or_else(|| item["id"].as_str())
                    && let Some(version) = item["version"].as_str()
                {
                    versions.insert(name.to_owned(), version.to_owned());
                }
            }
        }
        Value::Object(map) => {
            for (name, value) in map {
                if name == "schema_version" {
                    continue;
                }
                let version = value.as_str().or_else(|| value["version"].as_str());
                if let Some(version) = version {
                    versions.insert(name.clone(), version.to_owned());
                }
            }
        }
        _ => {}
    }
    versions
}

fn drift(
    entries: &BTreeMap<String, Option<String>>,
    registry: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut drift = Vec::new();
    for (name, version) in entries {
        match registry.get(name) {
            None => drift.push(format!("{name}: missing from registry")),
            Some(declared) => {
                if let Some(version) = version
                    && version != declared
                {
                    drift.push(format!("{name}: catalog {version} ≠ registry {declared}"));
                }
            }
        }
    }
    for name in registry.keys() {
        if !entries.contains_key(name) {
            drift.push(format!("{name}: registry entry has no SKILL.md"));
        }
    }
    drift
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("mr-doctor-skills-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("skills/demo")).unwrap();
        fs::write(
            path.join("skills/demo/SKILL.md"),
            "---\nname: demo\nmetadata:\n  version: \"1.2.3\"\n---\n",
        )
        .unwrap();
        path
    }

    #[test]
    fn catalog_reads_versions_and_tolerates_absent_registry() {
        let root = scratch("absent");
        let catalog = catalog(&root);
        assert_eq!(
            catalog.entries.get("demo").cloned().flatten().as_deref(),
            Some("1.2.3")
        );
        assert!(!catalog.registry_present);
        let checks = catalog.checks();
        assert_eq!(checks[0]["outcome"], "pass");
        assert_eq!(checks[1]["outcome"], "not_applicable");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registry_drift_is_reported_when_the_file_exists() {
        let root = scratch("drift");
        fs::write(
            root.join("skills/registry.yaml"),
            "schema_version: 1\nskills:\n  demo: \"1.2.2\"\n  ghost: \"1.0.0\"\n",
        )
        .unwrap();
        let catalog = catalog(&root);
        assert!(catalog.registry_present);
        assert!(catalog.drift.iter().any(|item| item.contains("1.2.2")));
        assert!(catalog.drift.iter().any(|item| item.contains("ghost")));
        assert_eq!(catalog.checks()[1]["outcome"], "fail");
        fs::remove_dir_all(root).unwrap();
    }
}
