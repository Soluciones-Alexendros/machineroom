//! Coexistence checks for client surfaces.
//!
//! Level A verifies surface digests and that a settings merge left foreign keys
//! untouched. Level B fails when one client would discover the same skill,
//! agent, rule or hook twice. Level C stays with the existing policy probes.

use super::check;
use crate::surface::{self, CLIENTS, MANIFEST};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub(super) fn checks(repo: &Path, _native: bool) -> Vec<Value> {
    vec![
        digest_check(repo),
        settings_check(repo),
        duplicate_check(repo),
    ]
}

fn digest_check(repo: &Path) -> Value {
    let mut verified = 0usize;
    let mut present = 0usize;
    for spec in surface::SPECS {
        let root = repo.join(spec.root);
        let manifest_path = root.join(MANIFEST);
        if !manifest_path.is_file() {
            continue;
        }
        present += 1;
        let Ok(manifest) = crate::read_json(&manifest_path) else {
            return check(
                "surface-digest",
                "A",
                "fail",
                format!("unreadable {MANIFEST} at {}", root.display()),
            );
        };
        if manifest["surface"].as_str() != Some(spec.surface) {
            continue;
        }
        for entry in manifest["files"].as_array().into_iter().flatten() {
            let Some(relative) = entry["path"].as_str() else {
                return check("surface-digest", "A", "fail", "surface file path missing");
            };
            let path = root.join(relative);
            match surface::digest_file(&path) {
                Ok(digest) if digest == entry["sha256"].as_str().unwrap_or("") => verified += 1,
                Ok(_) => {
                    return check(
                        "surface-digest",
                        "A",
                        "fail",
                        format!("digest drift: {}", path.display()),
                    );
                }
                Err(_) => {
                    return check(
                        "surface-digest",
                        "A",
                        "fail",
                        format!("missing surface file: {}", path.display()),
                    );
                }
            }
        }
    }
    if present == 0 {
        let mut item = check(
            "surface-digest",
            "A",
            "not_applicable",
            "no surface manifest installed",
        );
        item["required"] = serde_json::json!(false);
        return item;
    }
    check(
        "surface-digest",
        "A",
        "pass",
        format!("{verified} surface files match their manifests"),
    )
}

fn settings_check(repo: &Path) -> Value {
    let mut verified = 0usize;
    let mut present = 0usize;
    for spec in surface::SPECS {
        let manifest_path = repo.join(spec.root).join(MANIFEST);
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(manifest) = crate::read_json(&manifest_path) else {
            return check(
                "surface-settings",
                "A",
                "fail",
                format!("unreadable {MANIFEST}"),
            );
        };
        if manifest["surface"].as_str() != Some(spec.surface) {
            continue;
        }
        present += 1;
        for record in manifest["settings"].as_array().into_iter().flatten() {
            let Some(relative) = record["path"].as_str() else {
                return check("surface-settings", "A", "fail", "settings path missing");
            };
            let path = repo.join(relative);
            let Ok(text) = fs::read_to_string(&path) else {
                return check(
                    "surface-settings",
                    "A",
                    "fail",
                    format!("missing settings file: {relative}"),
                );
            };
            let owned = record["owned"].as_str().unwrap_or("");
            if !owned_present(&text, owned) {
                return check(
                    "surface-settings",
                    "A",
                    "fail",
                    format!("owned settings key missing in {relative}"),
                );
            }
            match surface::foreign_digest(&text, owned) {
                Ok(digest) if digest == record["foreign_sha256"].as_str().unwrap_or("") => {
                    verified += 1;
                }
                Ok(_) => {
                    return check(
                        "surface-settings",
                        "A",
                        "fail",
                        format!("foreign settings overwritten or drifted: {relative}"),
                    );
                }
                Err(error) => {
                    return check("surface-settings", "A", "fail", error.to_string());
                }
            }
        }
    }
    if present == 0 {
        let mut item = check(
            "surface-settings",
            "A",
            "not_applicable",
            "no surface settings merge recorded",
        );
        item["required"] = serde_json::json!(false);
        return item;
    }
    check(
        "surface-settings",
        "A",
        "pass",
        format!("{verified} settings merges keep foreign keys"),
    )
}

fn duplicate_check(repo: &Path) -> Value {
    let mut seen_any = false;
    for (client, roots) in CLIENTS {
        let mut skills = BTreeMap::<String, usize>::new();
        let mut agents = BTreeMap::<String, usize>::new();
        let mut rules = BTreeMap::<String, usize>::new();
        let mut hooks = BTreeMap::<String, usize>::new();
        let mut active = false;
        for root in roots {
            let base = repo.join(root);
            if !base.is_dir() {
                continue;
            }
            active = true;
            collect_skills(&base.join("skills"), &mut skills);
            collect_named_files(&base.join("agents"), "md", &mut agents);
            collect_named_files(&base.join("rules"), "", &mut rules);
            collect_hooks(&base, &mut hooks);
        }
        if !active {
            continue;
        }
        seen_any = true;
        if let Some(detail) = duplicate_detail(client, "skill", &skills)
            .or_else(|| duplicate_detail(client, "agent", &agents))
            .or_else(|| duplicate_detail(client, "rule", &rules))
            .or_else(|| duplicate_detail(client, "hook", &hooks))
        {
            let mut item = check("surface-duplicates", "B", "fail", detail);
            // Without `mr surface` installs the duplicates belong to other tools
            // (Omarchy defaults, operator skills): report them, do not gate on them.
            if !surfaces_installed(repo) {
                item["required"] = serde_json::json!(false);
            }
            return item;
        }
    }
    if !seen_any {
        let mut item = check(
            "surface-duplicates",
            "B",
            "not_applicable",
            "no client discovery root present",
        );
        item["required"] = serde_json::json!(false);
        return item;
    }
    check(
        "surface-duplicates",
        "B",
        "pass",
        "each client discovers every component once",
    )
}

fn surfaces_installed(repo: &Path) -> bool {
    surface::SPECS
        .iter()
        .any(|spec| repo.join(spec.root).join(MANIFEST).is_file())
}

fn duplicate_detail(client: &str, kind: &str, counts: &BTreeMap<String, usize>) -> Option<String> {
    let duplicates: Vec<_> = counts
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(name, _)| name.as_str())
        .collect();
    (!duplicates.is_empty()).then(|| {
        format!(
            "{client} discovers duplicate {kind} ids: {}",
            duplicates.join(", ")
        )
    })
}

fn collect_skills(root: &Path, counts: &mut BTreeMap<String, usize>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.join("SKILL.md").is_file() {
            continue;
        }
        let id =
            skill_id(&path).unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
        *counts.entry(id).or_insert(0) += 1;
    }
}

fn skill_id(directory: &Path) -> Option<String> {
    let text = fs::read_to_string(directory.join("SKILL.md")).ok()?;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("name:") {
            return Some(name.trim().trim_matches('"').to_owned());
        }
    }
    directory
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
}

fn collect_named_files(root: &Path, extension: &str, counts: &mut BTreeMap<String, usize>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !extension.is_empty() && !name.ends_with(&format!(".{extension}")) {
            continue;
        }
        *counts.entry(name).or_insert(0) += 1;
    }
}

fn collect_hooks(root: &Path, counts: &mut BTreeMap<String, usize>) {
    let path = root.join("hooks.json");
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let Ok(document) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let mut names = BTreeSet::new();
    if let Some(map) = document["hooks"].as_object() {
        names.extend(map.keys().cloned());
    } else if let Some(map) = document.as_object() {
        names.extend(map.keys().cloned());
    }
    for name in names {
        *counts.entry(name).or_insert(0) += 1;
    }
}

fn owned_present(text: &str, owned: &str) -> bool {
    match owned {
        "mcpServers.machineroom" => text.contains("\"machineroom\""),
        "mcp.machineroom" => text.contains("\"machineroom\""),
        "mcp_servers.machineroom" => text.contains("[mcp_servers.machineroom]"),
        _ => false,
    }
}
