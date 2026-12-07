use super::{Skills, check, skills};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn jsonc(text: &str) -> serde_json::Result<Value> {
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

pub(super) fn opencode_collision(root: &Path, home: &Path, names: &Skills) -> Value {
    let report =
        |outcome, detail: String| check("opencode-source-collision", "contract", outcome, detail);
    let native = skills(&root.join(".opencode/skills"));
    let compat = skills(&root.join(".agents/skills"));
    let same_catalog = |name: &str| {
        let opencode = root.join(".opencode/skills").join(name).canonicalize();
        let codex = root.join(".agents/skills").join(name).canonicalize();
        matches!((opencode, codex), (Ok(opencode), Ok(codex)) if opencode == codex)
    };
    let duplicates: Vec<_> = names
        .intersection(&native)
        .filter(|name| compat.contains(*name) && !same_catalog(name))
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
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("opencode");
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
