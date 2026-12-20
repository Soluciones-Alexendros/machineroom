//! Probador de enrutado: `mr route "<frase>" --json --top 3` contra el catálogo
//! del runtime instalado. Solo lee.
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};

pub const MAX_CHARS: usize = 400;

/// Valida la frase: no vacía, sin control, como mucho [`MAX_CHARS`], y que no
/// empiece por `-` (`mr route` la leería como opción).
pub fn clean(text: &str) -> Result<String, String> {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim().trim_start_matches('-').trim().to_owned();
    if text.is_empty() {
        return Err("escribe una frase".into());
    }
    if text.chars().count() > MAX_CHARS {
        return Err(format!("como mucho {MAX_CHARS} caracteres"));
    }
    Ok(text)
}

pub fn argv(runtime: &Path, text: &str) -> Vec<String> {
    let rt = runtime.to_string_lossy().into_owned();
    vec![
        runtime.join("bin/mr").to_string_lossy().into_owned(),
        "route".into(),
        text.into(),
        "--catalog".into(),
        rt,
        "--top".into(),
        "3".into(),
        "--json".into(),
    ]
}

pub fn route(runtime: &Path, text: &str) -> Result<Value, String> {
    let text = clean(text)?;
    let argv = argv(runtime, &text);
    let output = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(runtime)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("no se pudo lanzar mr: {error}"))?;
    let mut value: Value = serde_json::from_slice(&output.stdout).map_err(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        format!("mr route no devolvió JSON: {}", stderr.trim())
    })?;
    value["query"] = json!(text);
    Ok(value)
}
