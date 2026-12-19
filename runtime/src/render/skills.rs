use super::frontmatter::{parse_map, split, string_list};
use super::{Bundle, push_artifact, push_artifact_mode, push_loss};
use crate::Result;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const SURFACES: [&str; 6] = [
    "claude-code",
    "grok-tui",
    "grok-agents-window",
    "cursor",
    "codex",
    "opencode",
];

pub fn render(root: &Path, bundle: &mut Bundle) -> Result<()> {
    declare_skill_losses(bundle);
    let skills = root.join("skills");
    let mut names = Vec::new();
    for entry in fs::read_dir(&skills)? {
        let path = entry?.path();
        if path.is_dir() && path.join("SKILL.md").is_file() {
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or("skill directory name must be UTF-8")?;
            names.push(name.to_string());
        }
    }
    names.sort();
    if names.is_empty() {
        return Err("skills/ catalog is empty".into());
    }
    for name in names {
        render_skill(root, bundle, &name)?;
    }
    Ok(())
}

fn declare_skill_losses(bundle: &mut Bundle) {
    push_loss(
        bundle,
        "claude-code",
        "skills",
        "compatibility",
        "Claude Code accepts compatibility and does not apply it",
    );
    push_loss(
        bundle,
        "claude-code",
        "skills",
        "license",
        "Claude Code accepts license and does not apply it",
    );
    for surface in ["grok-tui", "grok-agents-window"] {
        for field in [
            "allowed-tools",
            "model",
            "effort",
            "license",
            "compatibility",
        ] {
            push_loss(
                bundle,
                surface,
                "skills",
                field,
                &format!("Grok accepts {field} and does not apply it"),
            );
        }
    }
    push_loss(
        bundle,
        "opencode",
        "skills",
        "allowed-tools",
        "OpenCode V2 ignores allowed-tools",
    );
    push_loss(
        bundle,
        "opencode",
        "skills",
        "compatibility",
        "OpenCode V2 ignores compatibility",
    );
    push_loss(
        bundle,
        "codex",
        "skills",
        "disable-model-invocation",
        "Codex Agent Skills frontmatter has no disable-model-invocation field",
    );
    push_loss(
        bundle,
        "cursor",
        "skills",
        "allowed-tools",
        "Cursor catalog field does not authorize; execution stays in tools/execution",
    );
}

fn render_skill(root: &Path, bundle: &mut Bundle, name: &str) -> Result<()> {
    let skill_dir = root.join("skills").join(name);
    let source = fs::read_to_string(skill_dir.join("SKILL.md"))?;
    let (front, body) = split(&source)?;
    let meta = parse_map(front)?;
    validate_source(name, &meta)?;
    for surface in SURFACES {
        let rendered = render_frontmatter(surface, name, &meta, body)?;
        validate_surface(surface, name, &rendered)?;
        push_artifact(
            bundle,
            format!("rendered/{surface}/skills/{name}/SKILL.md"),
            rendered.into_bytes(),
            surface,
            "skills",
        );
        copy_support_files(root, bundle, surface, name, &skill_dir)?;
    }
    Ok(())
}

fn validate_source(name: &str, meta: &Value) -> Result<()> {
    if meta["name"].as_str() != Some(name) {
        return Err(format!("{name}: frontmatter name must match directory").into());
    }
    if meta["description"].as_str().unwrap_or("").trim().is_empty() {
        return Err(format!("{name}: description missing").into());
    }
    if string_list(&meta["allowed-tools"]).is_empty() && meta.get("allowed-tools").is_none() {
        return Err(format!("{name}: allowed-tools missing").into());
    }
    let compatibility = meta["compatibility"].as_str().unwrap_or("");
    let parts: Vec<_> = compatibility
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts != ["grok-build", "claude-code", "codex", "opencode"] {
        return Err(format!("{name}: unexpected compatibility {compatibility:?}").into());
    }
    Ok(())
}

fn render_frontmatter(surface: &str, name: &str, meta: &Value, body: &str) -> Result<String> {
    let description = meta["description"].as_str().unwrap_or("").to_string();
    let mut lines = vec![
        "---".into(),
        format!("name: {name}"),
        format!("description: {}", serde_json::to_string(&description)?),
    ];
    match surface {
        "cursor" | "codex" => {
            lines.push(format!(
                "license: {}",
                meta["license"].as_str().unwrap_or("MIT")
            ));
            lines.push(format!(
                "compatibility: {}",
                meta["compatibility"].as_str().unwrap_or("")
            ));
            if let Some(tools) = meta.get("allowed-tools") {
                lines.push(format!("allowed-tools: {}", emit_tools(tools)));
            }
            if surface == "cursor"
                && meta
                    .get("disable-model-invocation")
                    .and_then(Value::as_bool)
                    == Some(true)
            {
                lines.push("disable-model-invocation: true".into());
            }
        }
        "claude-code" => {
            lines.push(format!(
                "license: {}",
                meta["license"].as_str().unwrap_or("MIT")
            ));
            lines.push(format!(
                "compatibility: {}",
                meta["compatibility"].as_str().unwrap_or("")
            ));
            if let Some(tools) = meta.get("allowed-tools") {
                lines.push(format!("allowed-tools: {}", emit_tools(tools)));
            }
            let disabled = meta
                .get("disable-model-invocation")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            lines.push(format!(
                "disable-model-invocation: {}",
                if disabled { "true" } else { "false" }
            ));
            lines.push("user-invocable: true".into());
            if let Some(paths) = meta.get("paths") {
                lines.push(format!("paths: {}", emit_tools(paths)));
            }
            if let Some(model) = meta.get("model").and_then(Value::as_str) {
                lines.push(format!("model: {model}"));
            }
            if let Some(effort) = meta.get("effort").and_then(Value::as_str) {
                lines.push(format!("effort: {effort}"));
            }
        }
        "grok-tui" | "grok-agents-window" => {
            lines.push(format!(
                "license: {}",
                meta["license"].as_str().unwrap_or("MIT")
            ));
            lines.push(format!(
                "compatibility: {}",
                meta["compatibility"].as_str().unwrap_or("")
            ));
            if let Some(tools) = meta.get("allowed-tools") {
                lines.push(format!("allowed-tools: {}", emit_tools(tools)));
            }
            let disabled = meta
                .get("disable-model-invocation")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if disabled {
                lines.push("disable-model-invocation: true".into());
            }
            lines.push("user-invocable: true".into());
        }
        "opencode" => {
            if meta
                .get("disable-model-invocation")
                .and_then(Value::as_bool)
                == Some(true)
            {
                lines.push("disable-model-invocation: true".into());
            }
        }
        other => return Err(format!("unknown skill surface {other}").into()),
    }
    if let Some(metadata) = meta.get("metadata") {
        lines.push("metadata:".into());
        emit_metadata(metadata, 2, &mut lines)?;
    }
    lines.push("---".into());
    let mut text = lines.join("\n");
    text.push('\n');
    if !body.starts_with('\n') {
        text.push('\n');
    }
    text.push_str(body);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

fn emit_tools(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn emit_metadata(value: &Value, indent: usize, lines: &mut Vec<String>) -> Result<()> {
    let map = value.as_object().ok_or("metadata must be a map")?;
    let pad = " ".repeat(indent);
    let mut keys: Vec<_> = map.keys().cloned().collect();
    keys.sort();
    for key in keys {
        let item = &map[&key];
        match item {
            Value::Object(_) => {
                lines.push(format!("{pad}{key}:"));
                emit_metadata(item, indent + 2, lines)?;
            }
            Value::Array(items) => {
                lines.push(format!("{pad}{key}:"));
                for entry in items {
                    let text = entry
                        .as_str()
                        .ok_or("metadata list items must be strings")?;
                    lines.push(format!("{pad}  - {text}"));
                }
            }
            Value::String(text) => lines.push(format!("{pad}{key}: {}", yaml_scalar(text))),
            Value::Bool(flag) => lines.push(format!("{pad}{key}: {flag}")),
            Value::Number(number) => lines.push(format!("{pad}{key}: {number}")),
            other => return Err(format!("unsupported metadata value {other}").into()),
        }
    }
    Ok(())
}

fn yaml_scalar(text: &str) -> String {
    if text.is_empty()
        || text.contains(':')
        || text.contains('#')
        || text.contains('"')
        || text.starts_with(' ')
    {
        serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
    } else {
        format!("\"{text}\"")
    }
}

fn validate_surface(surface: &str, name: &str, rendered: &str) -> Result<()> {
    let (front, _) = split(rendered)?;
    let meta = parse_map(front)?;
    let allowed = match surface {
        "claude-code" => &[
            "name",
            "description",
            "license",
            "compatibility",
            "allowed-tools",
            "disable-model-invocation",
            "user-invocable",
            "paths",
            "model",
            "effort",
            "metadata",
        ][..],
        "grok-tui" | "grok-agents-window" => &[
            "name",
            "description",
            "license",
            "compatibility",
            "allowed-tools",
            "disable-model-invocation",
            "user-invocable",
            "metadata",
        ][..],
        "cursor" => &[
            "name",
            "description",
            "license",
            "compatibility",
            "allowed-tools",
            "disable-model-invocation",
            "metadata",
        ][..],
        "codex" => &[
            "name",
            "description",
            "license",
            "compatibility",
            "allowed-tools",
            "metadata",
        ][..],
        "opencode" => &[
            "name",
            "description",
            "disable-model-invocation",
            "metadata",
        ][..],
        other => return Err(format!("unknown surface {other}").into()),
    };
    let object = meta
        .as_object()
        .ok_or("rendered frontmatter must be a map")?;
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{name} {surface}: unexpected frontmatter field {key}").into());
        }
    }
    if meta["name"].as_str() != Some(name) || meta["description"].as_str().is_none() {
        return Err(format!("{name} {surface}: name/description required").into());
    }
    Ok(())
}

fn copy_support_files(
    root: &Path,
    bundle: &mut Bundle,
    surface: &str,
    name: &str,
    skill_dir: &Path,
) -> Result<()> {
    walk_support(root, bundle, surface, name, skill_dir, PathBuf::new())
}

fn walk_support(
    root: &Path,
    bundle: &mut Bundle,
    surface: &str,
    name: &str,
    skill_dir: &Path,
    relative: PathBuf,
) -> Result<()> {
    let directory = if relative.as_os_str().is_empty() {
        skill_dir.to_path_buf()
    } else {
        skill_dir.join(&relative)
    };
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let child = relative.join(&file_name);
        let info = entry.path().symlink_metadata()?;
        if info.is_dir() {
            if file_name == "__pycache__" {
                continue;
            }
            walk_support(root, bundle, surface, name, skill_dir, child)?;
            continue;
        }
        if !info.is_file() || child == Path::new("SKILL.md") {
            continue;
        }
        let bytes = fs::read(entry.path())?;
        let mode = info.permissions().mode() & 0o777;
        let rendered_path = format!(
            "rendered/{surface}/skills/{name}/{}",
            child.to_string_lossy().replace('\\', "/")
        );
        let _ = root;
        push_artifact_mode(bundle, rendered_path, bytes, surface, "skills", mode);
    }
    Ok(())
}
