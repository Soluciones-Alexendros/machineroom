//! Versioned, idempotent state migrations applied by `mr update` (M7 / #166).
//!
//! Each migration declares an `id`, the file it owns, its `from_schema`/`to_schema`
//! and one `apply` function. Migrations run in registry order, only when the file
//! needs them, and before the update postvalidation.
//!
//! Every rewrite is reversible: the pre-migration bytes are copied next to the
//! file as `<name>.bak` before the atomic replacement, and the original file is
//! left untouched when any step fails. Restoring the `.bak` rolls the migration
//! back. Applying a migration twice leaves the same bytes (idempotence).
//!
//! Migrations never touch a symlinked `.machineroom` (the user runtime alias) or
//! a project without state: they report `skipped` instead.
use crate::{Result, read_bounded};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const STATE: &str = ".machineroom";
const STATUS: &str = "status.yaml";
const PROJECT: &str = "project.yaml";
const STATE_LIMIT: u64 = 4 * 1024 * 1024;

/// One versioned migration. `from_schema` is the version required to apply it;
/// `0` means "the key is absent" (only for `project-schema-1`).
pub struct Migration {
    pub id: &'static str,
    pub file: &'static str,
    pub from_schema: u64,
    pub to_schema: u64,
    pub apply: fn(&Path) -> Result<Change>,
}

/// Ordered registry: a later migration may assume every earlier one ran.
pub const REGISTRY: &[Migration] = &[
    Migration {
        id: "status-schema-2",
        file: STATUS,
        from_schema: 1,
        to_schema: 2,
        apply: status_schema_2,
    },
    Migration {
        id: "project-schema-1",
        file: PROJECT,
        from_schema: 0,
        to_schema: 1,
        apply: project_schema_1,
    },
];

pub enum Change {
    Applied { backup: PathBuf },
    Unchanged { schema: u64 },
    Skipped { reason: String },
}

/// Apply every pending migration to `<project>/.machineroom`, in registry order.
///
/// Returns a stable report: `outcome`, `applied`, `unchanged` and `skipped`
/// entries. A failed migration aborts the run with an error; earlier files keep
/// their own `.bak` and later files are not touched.
pub fn apply(project: &Path) -> Result<Value> {
    let state = project.join(STATE);
    match fs::symlink_metadata(&state) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Ok(json!({
                "outcome": "skipped", "reason": "project state is a symlink; refusing to migrate it",
                "applied": [], "unchanged": [], "skipped": []
            }));
        }
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(format!("project state is not a directory: {}", state.display()).into());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({
                "outcome": "skipped", "reason": "no .machineroom project state",
                "applied": [], "unchanged": [], "skipped": []
            }));
        }
        Err(error) => return Err(error.into()),
    }
    let mut applied = Vec::new();
    let mut unchanged = Vec::new();
    let mut skipped = Vec::new();
    for migration in REGISTRY {
        let entry = |reason: Value| {
            json!({
                "id": migration.id, "file": migration.file,
                "from_schema": migration.from_schema, "to_schema": migration.to_schema,
                "reason": reason
            })
        };
        let path = state.join(migration.file);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => {
                skipped.push(entry(json!("not a regular file")));
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                skipped.push(entry(json!("file is absent")));
                continue;
            }
            Err(error) => return Err(error.into()),
        }
        match (migration.apply)(&path)? {
            Change::Applied { backup } => applied.push(json!({
                "id": migration.id, "file": migration.file,
                "from_schema": migration.from_schema, "to_schema": migration.to_schema,
                "backup": backup
            })),
            Change::Unchanged { schema } => unchanged.push(json!({
                "id": migration.id, "file": migration.file, "schema_version": schema
            })),
            Change::Skipped { reason } => skipped.push(entry(json!(reason))),
        }
    }
    Ok(json!({
        "outcome": "pass", "applied": applied, "unchanged": unchanged, "skipped": skipped
    }))
}

/// `status.yaml` schema 1 → 2: keep every saved field and fill the canonical
/// schema-2 defaults that the old reader used to add in memory.
fn status_schema_2(path: &Path) -> Result<Change> {
    let bytes = read_bounded(File::open(path)?, STATE_LIMIT)?;
    let saved: Value = yaml_serde::from_slice(&bytes)?;
    if saved.is_null() {
        return Ok(Change::Skipped {
            reason: "status.yaml is empty".into(),
        });
    }
    let saved = saved.as_object().ok_or("status.yaml must be a mapping")?;
    let schema = saved.get("schema_version").and_then(Value::as_u64);
    match schema {
        Some(2) => return Ok(Change::Unchanged { schema: 2 }),
        Some(1) | None => {}
        Some(other) => {
            return Ok(Change::Skipped {
                reason: format!("unsupported status schema_version {other}"),
            });
        }
    }
    let mut migrated = crate::default_status();
    let object = migrated
        .as_object_mut()
        .ok_or("default status is not a mapping")?;
    object.extend(saved.clone());
    object.insert("schema_version".into(), json!(2));
    let text = yaml_serde::to_string(&migrated)?;
    let backup = backup(path, &bytes)?;
    replace(path, text.as_bytes())?;
    Ok(Change::Applied { backup })
}

/// `project.yaml` without `schema_version` gets `schema_version: 1` prepended.
/// Every other byte (comments, ordering, values) is preserved.
fn project_schema_1(path: &Path) -> Result<Change> {
    let bytes = read_bounded(File::open(path)?, STATE_LIMIT)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| "project.yaml must be UTF-8")?;
    let document: Value = yaml_serde::from_slice(&bytes)?;
    if document.is_null() {
        return Ok(Change::Skipped {
            reason: "project.yaml is empty".into(),
        });
    }
    let mapping = document
        .as_object()
        .ok_or("project.yaml must be a mapping")?;
    if let Some(schema) = mapping.get("schema_version") {
        return Ok(Change::Unchanged {
            schema: schema.as_u64().unwrap_or(1),
        });
    }
    // The key goes inside the document: before a `---` marker it would become a
    // document of its own and the project would lose every other value.
    let mut start = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim();
        offset += line.len();
        if content == "---" || content.starts_with("--- #") {
            start = offset;
            break;
        }
        if !(content.is_empty() || content.starts_with(['#', '%'])) {
            break;
        }
    }
    let migrated = format!("{}schema_version: 1\n{}", &text[..start], &text[start..]);
    let mut expected = mapping.clone();
    expected.insert("schema_version".into(), json!(1));
    if yaml_serde::from_str::<Value>(&migrated).ok() != Some(Value::Object(expected)) {
        return Ok(Change::Skipped {
            reason: "cannot add schema_version without rewriting project.yaml; add it by hand"
                .into(),
        });
    }
    let backup = backup(path, &bytes)?;
    replace(path, migrated.as_bytes())?;
    Ok(Change::Applied { backup })
}

fn backup(path: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    let backup = PathBuf::from(name);
    // The project owns this directory: renaming over the path replaces a planted
    // symlink, while opening it would write through to its target.
    replace(&backup, bytes)?;
    Ok(backup)
}

/// Replace `path` atomically so a failed write never truncates the original.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("migration target has no parent")?;
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or("migration target name must be UTF-8")?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = parent.join(format!(".{name}.{}.{stamp}.tmp", std::process::id()));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
