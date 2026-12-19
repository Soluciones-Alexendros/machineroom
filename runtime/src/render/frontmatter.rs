use crate::Result;
use serde_json::Value;

pub fn split(text: &str) -> Result<(&str, &str)> {
    let rest = text
        .strip_prefix("---\n")
        .ok_or("missing opening frontmatter")?;
    let end = rest.find("\n---\n").ok_or("missing closing frontmatter")?;
    Ok((&rest[..end], &rest[end + 5..]))
}

pub fn parse_map(front: &str) -> Result<Value> {
    let value: Value = yaml_serde::from_str(front)?;
    if !value.is_object() {
        return Err("frontmatter must be a YAML map".into());
    }
    Ok(value)
}

pub fn string_list(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        Value::String(text) => text
            .split([',', ' '])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// Wrap like `textwrap.wrap(..., width, break_on_hyphens=True)`.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in collapsed.split(' ') {
        for chunk in split_hyphen_chunks(word, width) {
            if current.is_empty() {
                current.push_str(&chunk);
                continue;
            }
            if current.len() + 1 + chunk.len() <= width {
                current.push(' ');
                current.push_str(&chunk);
            } else {
                lines.push(current);
                current = chunk;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn split_hyphen_chunks(word: &str, width: usize) -> Vec<String> {
    if word.len() <= width {
        return vec![word.to_string()];
    }
    let mut chunks = Vec::new();
    let mut rest = word;
    while rest.len() > width {
        let window = &rest[..width];
        if let Some(index) = window.rfind('-') {
            chunks.push(rest[..=index].to_string());
            rest = &rest[index + 1..];
        } else {
            chunks.push(window.to_string());
            rest = &rest[width..];
        }
    }
    if !rest.is_empty() {
        chunks.push(rest.to_string());
    }
    chunks
}
