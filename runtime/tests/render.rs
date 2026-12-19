//! `mr render` materializes surface files from the single sources.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn mr() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mr"))
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn seed(root: &Path) {
    for relative in [
        "skills",
        "agents",
        "docs/contracts",
        ".cursor/agents",
        ".cursor/rules",
        ".claude/rules",
        ".grok/rules",
    ] {
        let source = repo().join(relative);
        if source.is_dir() {
            copy_tree(&source, &root.join(relative));
        } else if source.is_file() {
            fs::create_dir_all(root.join(relative).parent().unwrap()).unwrap();
            fs::copy(&source, root.join(relative)).unwrap();
        }
    }
}

#[test]
fn repository_render_check_is_clean() {
    let output = mr()
        .args(["render", "--check", "--root"])
        .arg(repo())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn render_twice_is_idempotent_and_covers_six_profiles() {
    let dir = tempdir().unwrap();
    seed(dir.path());
    let first = mr()
        .args(["render", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = mr()
        .args(["render", "--check", "--json", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let report: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(report["drift"].as_array().unwrap().len(), 0);

    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.path().join("rendered/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["schema_version"], 2);
    let files = manifest["files"].as_array().unwrap();
    assert!(!files.is_empty());
    for file in files {
        assert!(file["capability"].as_str().is_some());
        assert!(file["loss"].as_array().is_some());
    }
    let translation = manifest["profile_translation"].as_object().unwrap();
    assert_eq!(translation.len(), 6);
    for surface in [
        "claude-code",
        "grok-tui",
        "grok-agents-window",
        "cursor",
        "codex",
        "opencode",
    ] {
        let fields = translation[surface].as_object().unwrap();
        for field in [
            "read_scope",
            "write_scope",
            "allowed_skills",
            "handoffs",
            "forbidden",
            "readonly",
        ] {
            assert!(fields.contains_key(field), "{surface} missing {field}");
        }
    }
    for name in [
        "orchestrator",
        "planner",
        "programmer",
        "reviewer",
        "verifier",
        "worker",
    ] {
        assert!(
            dir.path()
                .join(format!("rendered/claude-code/agents/mr-{name}.md"))
                .is_file()
        );
    }
}

#[test]
fn skill_or_profile_change_without_regen_fails_check() {
    let dir = tempdir().unwrap();
    seed(dir.path());
    assert!(
        mr().args(["render", "--root"])
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );

    let skill = dir.path().join("skills/role-linux/SKILL.md");
    let mut text = fs::read_to_string(&skill).unwrap();
    text.push_str("\n<!-- drift -->\n");
    fs::write(&skill, text).unwrap();
    let skill_check = mr()
        .args(["render", "--check", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(skill_check.status.code(), Some(1));

    seed(dir.path());
    assert!(
        mr().args(["render", "--root"])
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let profile = dir.path().join("agents/planner.yaml");
    let yaml = fs::read_to_string(&profile).unwrap().replace(
        "You are the machineroom planner.",
        "You are the machineroom planner drifted.",
    );
    fs::write(&profile, yaml).unwrap();
    let profile_check = mr()
        .args(["render", "--check", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(profile_check.status.code(), Some(1));
}
