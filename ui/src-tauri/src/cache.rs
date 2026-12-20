//! Último snapshot en disco, para que la ventana abra al instante con datos
//! (marcados como cache) mientras se vuelve a comprobar detrás.
use crate::status::Snapshot;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `${XDG_CACHE_HOME:-~/.cache}/machineroom/panel/snapshot.json`.
pub fn cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    base.join("machineroom/panel/snapshot.json")
}

/// Lee la cache; un fichero ausente o ilegible es simplemente "sin cache".
pub fn load(path: &Path) -> Option<Snapshot> {
    let text = fs::read_to_string(path).ok()?;
    let mut snapshot: Snapshot = serde_json::from_str(&text).ok()?;
    snapshot.cached = true;
    Some(snapshot)
}

/// Escribe de forma atómica (temporal + rename) para no dejar JSON a medias.
pub fn save(path: &Path, snapshot: &Snapshot) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("ruta de cache sin directorio"))?;
    fs::create_dir_all(parent)?;
    let tmp = path.with_extension("json.tmp");
    let mut stored = snapshot.clone();
    stored.cached = false;
    fs::write(&tmp, serde_json::to_vec(&stored).map_err(io::Error::other)?)?;
    fs::rename(&tmp, path)
}
