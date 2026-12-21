use super::{Skills, check, skills};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn jsonc(text: &str) -> serde_json::Result<Value> {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match (ch, quoted, chars.peek()) {
            ('\\', true, _) => {
                out.push(ch);
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            ('"', _, _) => {
                quoted = !quoted;
                out.push(ch);
            }
            ('/', false, Some('/')) => {
                chars.next();
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push(next);
                        break;
                    }
                }
            }
            ('/', false, Some('*')) => {
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                    if next == '\n' {
                        out.push(next);
                    }
                }
                out.push(' ');
            }
            _ => out.push(ch),
        }
    }
    let mut clean = String::new();
    let mut chars = out.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        if quoted && ch == '\\' {
            clean.push(ch);
            if let Some(next) = chars.next() {
                clean.push(next);
            }
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
        }
        if !quoted
            && ch == ','
            && matches!(
                chars.clone().find(|next| !next.is_whitespace()),
                Some('}' | ']')
            )
        {
            continue;
        }
        clean.push(ch);
    }
    serde_json::from_str(&clean)
}

pub(super) struct Snapshot {
    files: Vec<PathBuf>,
    digests: BTreeMap<PathBuf, String>,
}

pub(super) fn default_config_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
}

fn candidates(home: &Path, config_home: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for name in ["opencode.json", "opencode.jsonc"] {
        paths.push(config_home.join("opencode").join(name));
    }
    for (base, names) in [
        (
            home.join(".grok"),
            &["config.toml", "config.json", ".mcp.json"][..],
        ),
        (home.join(".cursor"), &["mcp.json", "config.json"][..]),
        (home.join(".codex"), &["config.toml", "mcp.json"][..]),
        (
            home.join(".machineroom"),
            &["config.toml", "config.json"][..],
        ),
    ] {
        for name in names {
            paths.push(base.join(name));
        }
    }
    paths
}

fn file_digest(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| format!("{:x}", Sha256::digest(&bytes)))
}

pub(super) fn snapshot(home: &Path, config_home: &Path) -> Snapshot {
    let mut files = Vec::new();
    let mut digests = BTreeMap::new();
    for path in candidates(home, config_home) {
        if let Some(digest) = file_digest(&path) {
            files.push(path.clone());
            digests.insert(path, digest);
        }
    }
    Snapshot { files, digests }
}

/// Report user config presence and prove the doctor did not rewrite it.
pub(super) fn user_config(home: &Path, config_home: &Path, before: &Snapshot) -> (Value, Value) {
    let after = snapshot(home, config_home);
    let mut changed: Vec<String> = Vec::new();
    for (path, digest) in &after.digests {
        match before.digests.get(path) {
            Some(previous) if previous == digest => {}
            Some(_) => changed.push(format!("modified: {}", path.display())),
            None => changed.push(format!("added: {}", path.display())),
        }
    }
    for path in before.digests.keys() {
        if !after.digests.contains_key(path) {
            changed.push(format!("removed: {}", path.display()));
        }
    }
    let files: Vec<_> = after
        .files
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let report = json!({
        "present": !files.is_empty(), "unchanged": changed.is_empty(),
        "files": files, "changed": changed,
    });
    let check = if changed.is_empty() {
        let detail = if files.is_empty() {
            "no user config files present; nothing to rewrite".to_owned()
        } else {
            format!("{} user config files present and unchanged", files.len())
        };
        check("user-config", "contract", "pass", detail)
    } else {
        check(
            "user-config",
            "contract",
            "fail",
            format!(
                "user config changed during diagnosis: {}",
                changed.join(", ")
            ),
        )
    };
    (report, check)
}

pub(super) fn opencode_collision(
    root: &Path,
    home: &Path,
    config_home: &Path,
    names: &Skills,
) -> Value {
    let report =
        |outcome, detail: String| check("opencode-source-collision", "contract", outcome, detail);
    let native = skills(&root.join(".opencode/skills"));
    let compat = skills(&root.join(".agents/skills"));
    let duplicates: Vec<_> = names
        .intersection(&native)
        .filter(|name| compat.contains(*name))
        .cloned()
        .collect();
    if !duplicates.is_empty() {
        return report(
            "fail",
            format!(
                "duplicate skill ids in .opencode/skills and .agents/skills: {}",
                duplicates.join(", ")
            ),
        );
    }
    let config = config_home.join("opencode");
    let mut collisions = Vec::new();
    for base in [config, root.to_owned(), root.join(".opencode")] {
        for name in ["opencode.json", "opencode.jsonc"] {
            let file = base.join(name);
            if !file.is_file() {
                continue;
            }
            let parsed = fs::read_to_string(&file)
                .map_err(|error| error.to_string())
                .and_then(|text| jsonc(&text).map_err(|error| error.to_string()));
            let data = match parsed {
                Ok(data) => data,
                Err(error) => {
                    return report("fail", format!("cannot parse {}: {error}", file.display()));
                }
            };
            for entry in data["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let candidate = entry
                    .strip_prefix("~/")
                    .map(|path| home.join(path))
                    .unwrap_or_else(|| root.join(entry));
                let found: Vec<_> = names.intersection(&skills(&candidate)).cloned().collect();
                if !found.is_empty() {
                    collisions.push(format!("{entry}: {}", found.join(", ")));
                }
            }
        }
    }
    if collisions.is_empty() {
        report("pass", "no duplicate registered catalog".into())
    } else {
        report(
            "fail",
            format!(
                "duplicate skill ids from config sources: {}",
                collisions.join("; ")
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_config_is_present_and_never_rewritten() {
        let home = std::env::temp_dir().join(format!("mr-doctor-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".config/opencode")).unwrap();
        let config = home.join(".config/opencode/opencode.json");
        fs::write(&config, "{\"theme\":\"dark\"}").unwrap();
        let config_home = home.join(".config");
        let before = snapshot(&home, &config_home);
        let (report, check) = user_config(&home, &config_home, &before);
        assert_eq!(report["present"], true);
        assert_eq!(report["unchanged"], true);
        assert_eq!(check["outcome"], "pass");
        assert_eq!(fs::read_to_string(&config).unwrap(), "{\"theme\":\"dark\"}");

        fs::write(&config, "{\"theme\":\"light\"}").unwrap();
        let (report, check) = user_config(&home, &config_home, &before);
        assert_eq!(report["unchanged"], false);
        assert_eq!(check["outcome"], "fail");
        assert!(report["changed"][0].as_str().unwrap().contains("modified"));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn added_and_removed_files_count_as_changes() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let config_home = home.join(".config");
        fs::create_dir(home.join(".codex")).unwrap();
        fs::write(home.join(".codex/config.toml"), "").unwrap();
        let before = snapshot(home, &config_home);
        fs::remove_file(home.join(".codex/config.toml")).unwrap();
        fs::write(home.join(".codex/mcp.json"), "{}").unwrap();
        let (report, check) = user_config(home, &config_home, &before);
        assert_eq!(check["outcome"], "fail");
        let changed = report["changed"].to_string();
        assert!(
            changed.contains("added: ") && changed.contains("removed: "),
            "{changed}"
        );
    }

    #[test]
    fn jsonc_drops_comments_and_trailing_commas_only_outside_strings() {
        let text = r#"{
            // line "quoted
            "url": "http://x/*no*/,}", /* block
            */ "esc": "a\\\"//,]",
            "list": [1, 2, ],
        }"#;
        let data = jsonc(text).unwrap();
        assert_eq!(
            data,
            json!({"url": "http://x/*no*/,}", "esc": "a\\\"//,]", "list": [1, 2]})
        );
        assert!(jsonc("{\"a\": 1 /* open").is_err());
    }
}
