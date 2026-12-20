//! Historial de acciones del panel: JSON Lines en
//! `${XDG_STATE_HOME:-~/.local/state}/machineroom/panel/journal.jsonl`.
//! Se queda con las últimas [`KEEP`] entradas.
use crate::actions::Outcome;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const KEEP: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    /// Segundos Unix al terminar.
    pub at: u64,
    #[serde(flatten)]
    pub outcome: Outcome,
}

pub fn journal_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("machineroom/panel/journal.jsonl")
}

/// Entradas de la más reciente a la más antigua; ignora líneas ilegibles.
pub fn read(path: &Path) -> Vec<Entry> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut entries: Vec<Entry> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    entries.reverse();
    entries
}

/// Añade una entrada y recorta a [`KEEP`], con escritura atómica.
pub fn append(path: &Path, entry: &Entry) -> std::io::Result<()> {
    let mut entries = read(path);
    entries.reverse();
    entries.push(entry.clone());
    let skip = entries.len().saturating_sub(KEEP);
    let mut text = String::new();
    for entry in entries.iter().skip(skip) {
        text.push_str(&serde_json::to_string(entry).map_err(std::io::Error::other)?);
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("jsonl.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}
