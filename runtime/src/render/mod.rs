//! Render skills, profiles, rules and MCP snippets from the single sources.
//!
//! `mr render` materializes surface files under `rendered/` plus the already
//! versioned checkout outputs (`.cursor/agents`, surface rules). `--check`
//! fails when a generated file is missing or differs. Losses that a client
//! cannot express are recorded in `rendered/manifest.json`.

mod frontmatter;
pub(crate) mod mcp;
mod profiles;
mod rules;
mod skills;

use crate::Result;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "rendered/manifest.json";
pub const PROFILE_FIELDS: [&str; 6] = [
    "read_scope",
    "write_scope",
    "allowed_skills",
    "handoffs",
    "forbidden",
    "readonly",
];
pub const SURFACES: [&str; 6] = [
    "claude-code",
    "grok-tui",
    "grok-agents-window",
    "cursor",
    "codex",
    "opencode",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loss {
    pub surface: String,
    pub component: String,
    pub field: String,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Artifact {
    pub path: String,
    pub bytes: Vec<u8>,
    pub surface: String,
    pub component: String,
    pub mode: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bundle {
    pub artifacts: Vec<Artifact>,
    pub losses: Vec<Loss>,
}

pub struct Options {
    pub root: PathBuf,
    pub check: bool,
    pub json: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            check: false,
            json: false,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Options> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => options.check = true,
            "--json" => options.json = true,
            "--root" => {
                index += 1;
                let value = args.get(index).ok_or("missing --root directory")?;
                options.root = PathBuf::from(value);
            }
            other => return Err(format!("unknown render flag '{other}'").into()),
        }
        index += 1;
    }
    options.root = options.root.canonicalize().unwrap_or(options.root);
    Ok(options)
}

pub fn render(root: &Path) -> Result<Bundle> {
    let mut bundle = Bundle::default();
    rules::render(root, &mut bundle)?;
    profiles::render(root, &mut bundle)?;
    skills::render(root, &mut bundle)?;
    mcp::render(root, &mut bundle)?;
    bundle
        .artifacts
        .sort_by(|left, right| left.path.cmp(&right.path));
    bundle.losses.sort_by(|left, right| {
        (
            left.surface.as_str(),
            left.component.as_str(),
            left.field.as_str(),
        )
            .cmp(&(
                right.surface.as_str(),
                right.component.as_str(),
                right.field.as_str(),
            ))
    });
    let manifest = manifest_bytes(&bundle)?;
    bundle.artifacts.push(Artifact {
        path: MANIFEST.into(),
        bytes: manifest,
        surface: "all".into(),
        component: "manifest".into(),
        mode: 0o644,
    });
    Ok(bundle)
}

pub fn apply(options: &Options) -> Result<u8> {
    let bundle = render(&options.root)?;
    let mut drifted = Vec::new();
    for artifact in &bundle.artifacts {
        let path = options.root.join(&artifact.path);
        let current = fs::read(&path).ok();
        if current.as_deref() == Some(artifact.bytes.as_slice()) {
            continue;
        }
        drifted.push(artifact.path.clone());
        if options.check {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, &artifact.bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(artifact.mode))?;
        }
    }
    let orphans = orphan_rendered(&options.root, &bundle)?;
    drifted.extend(orphans.iter().cloned());
    if !options.check {
        for relative in &orphans {
            let path = options.root.join(relative);
            if path.is_file() {
                fs::remove_file(path)?;
            }
        }
    }
    if options.json {
        println!(
            "{}",
            json!({
                "check": options.check,
                "files": bundle.artifacts.len(),
                "losses": bundle.losses.len(),
                "drift": drifted,
            })
        );
    } else if options.check {
        if drifted.is_empty() {
            println!("render check OK ({} files)", bundle.artifacts.len());
        } else {
            for path in &drifted {
                eprintln!("{path}");
            }
            eprintln!("ERROR: generated render outputs are stale; run mr render");
        }
    } else {
        println!("render OK ({} files)", bundle.artifacts.len());
    }
    Ok(if options.check && !drifted.is_empty() {
        1
    } else {
        0
    })
}

pub fn run(options: Options) -> Result<u8> {
    apply(&options)
}

fn manifest_bytes(bundle: &Bundle) -> Result<Vec<u8>> {
    let files: Vec<Value> = bundle
        .artifacts
        .iter()
        .map(|artifact| {
            let (capability, loss) = file_capability(artifact, &bundle.losses);
            json!({
                "path": artifact.path,
                "surface": artifact.surface,
                "component": artifact.component,
                "sha256": sha256(&artifact.bytes),
                "capability": capability,
                "loss": loss,
            })
        })
        .collect();
    let losses: Vec<Value> = bundle
        .losses
        .iter()
        .map(|loss| {
            json!({
                "surface": loss.surface,
                "component": loss.component,
                "field": loss.field,
                "reason": loss.reason,
            })
        })
        .collect();
    let mut coverage = BTreeMap::new();
    for surface in SURFACES {
        let mut fields = BTreeMap::new();
        for field in PROFILE_FIELDS {
            fields.insert(field, profiles::mapping(surface, field));
        }
        coverage.insert(surface, fields);
    }
    let document = json!({
        "schema_version": 2,
        "generator": "mr render",
        "sources": {
            "skills": "skills/",
            "profiles": "agents/",
            "rules": "docs/contracts/execution-contract.md",
            "mcp": "bin/mr-mcp",
        },
        "profile_fields": PROFILE_FIELDS,
        "surfaces": SURFACES,
        "profile_translation": coverage,
        "files": files,
        "losses": losses,
    });
    let mut bytes = serde_json::to_vec_pretty(&document)?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn file_capability(artifact: &Artifact, losses: &[Loss]) -> (&'static str, Vec<Value>) {
    let related: Vec<Value> = losses
        .iter()
        .filter(|loss| loss.surface == artifact.surface && loss.component == artifact.component)
        .map(|loss| {
            json!({
                "field": loss.field,
                "reason": loss.reason,
            })
        })
        .collect();
    let capability = match artifact.component.as_str() {
        "mcp" => "not_expressible",
        "profiles" => profile_capability(&artifact.surface),
        "skills" | "rules" => "instructed",
        _ => "instructed",
    };
    (capability, related)
}

fn profile_capability(surface: &str) -> &'static str {
    match surface {
        "codex" => "not_expressible",
        "cursor" | "opencode" => "instructed",
        _ => "imposed",
    }
}

pub(crate) fn push_artifact(
    bundle: &mut Bundle,
    path: impl Into<String>,
    bytes: impl Into<Vec<u8>>,
    surface: &str,
    component: &str,
) {
    push_artifact_mode(bundle, path, bytes, surface, component, 0o644);
}

pub(crate) fn push_artifact_mode(
    bundle: &mut Bundle,
    path: impl Into<String>,
    bytes: impl Into<Vec<u8>>,
    surface: &str,
    component: &str,
    mode: u32,
) {
    bundle.artifacts.push(Artifact {
        path: path.into(),
        bytes: bytes.into(),
        surface: surface.into(),
        component: component.into(),
        mode,
    });
}

fn orphan_rendered(root: &Path, bundle: &Bundle) -> Result<Vec<String>> {
    let expected: std::collections::BTreeSet<_> = bundle
        .artifacts
        .iter()
        .map(|artifact| artifact.path.clone())
        .collect();
    let rendered = root.join("rendered");
    let mut orphans = Vec::new();
    if rendered.is_dir() {
        collect_files(root, Path::new("rendered"), &expected, &mut orphans)?;
    }
    orphans.sort();
    Ok(orphans)
}

fn collect_files(
    root: &Path,
    relative: &Path,
    expected: &std::collections::BTreeSet<String>,
    orphans: &mut Vec<String>,
) -> Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = relative.join(entry.file_name());
        let info = entry.path().symlink_metadata()?;
        if info.is_dir() {
            collect_files(root, &name, expected, orphans)?;
        } else if info.is_file() {
            let key = name.to_string_lossy().replace('\\', "/");
            if !expected.contains(&key) {
                orphans.push(key);
            }
        }
    }
    Ok(())
}

pub(crate) fn push_loss(
    bundle: &mut Bundle,
    surface: &str,
    component: &str,
    field: &str,
    reason: &str,
) {
    bundle.losses.push(Loss {
        surface: surface.into(),
        component: component.into(),
        field: field.into(),
        reason: reason.into(),
    });
}
