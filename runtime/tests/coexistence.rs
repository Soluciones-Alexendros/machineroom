//! Surface coexistence: merge, duplicates, settings drift and surgical uninstall.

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

fn install(root: &Path, surface: &str) {
    let output = mr()
        .args(["surface", "install", "--surface", surface, "--repo"])
        .arg(root)
        .args(["--source"])
        .arg(repo())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn doctor(root: &Path) -> (i32, Value) {
    let output = mr()
        .args(["doctor", "--harness", "all", "--target"])
        .arg(root)
        .args(["--source"])
        .arg(repo())
        .arg("--json")
        .env("HOME", root.join("home"))
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output.status.code().unwrap_or(1), report)
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()
}

#[test]
fn three_surfaces_coexist_and_uninstall_is_surgical() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("home")).unwrap();
    fs::write(
        dir.path().join(".mcp.json"),
        "{\n  \"mcpServers\": {\n    \"other\": {\"command\": \"keep\"}\n  }\n}\n",
    )
    .unwrap();
    for surface in ["claude-code", "grok-tui", "cursor"] {
        install(dir.path(), surface);
    }
    let (_code, report) = doctor(dir.path());
    assert_eq!(check(&report, "surface-digest")["outcome"], "pass");
    assert_eq!(check(&report, "surface-settings")["outcome"], "pass");
    assert_eq!(check(&report, "surface-duplicates")["outcome"], "pass");
    let mcp = fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    assert!(mcp.contains("\"other\""));
    assert!(mcp.contains("\"machineroom\""));

    let output = mr()
        .args(["surface", "uninstall", "--surface", "grok-tui", "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        dir.path()
            .join(".claude/skills/role-linux/SKILL.md")
            .is_file()
    );
    assert!(
        dir.path()
            .join(".cursor/skills/role-linux/SKILL.md")
            .is_file()
    );
    assert!(
        !dir.path()
            .join(".grok/skills/role-linux/SKILL.md")
            .is_file()
    );
    assert!(dir.path().join(".mcp.json").is_file());
}

#[test]
fn foreign_duplicates_without_surfaces_are_advisory() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("home")).unwrap();
    for name in ["tool", "tool.bak"] {
        let skill = dir.path().join(".grok/skills").join(name);
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "---\nname: tool\n---\n").unwrap();
    }
    let (_code, report) = doctor(dir.path());
    let item = check(&report, "surface-duplicates");
    assert_eq!(item["outcome"], "fail", "{item}");
    assert_eq!(item["required"], false, "{item}");
}

#[test]
fn doctor_fails_on_seeded_duplicate_and_foreign_settings_drift() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("home")).unwrap();
    install(dir.path(), "claude-code");
    let alias = dir.path().join(".claude/skills/role-linux-alias");
    fs::create_dir_all(&alias).unwrap();
    fs::copy(
        dir.path().join(".claude/skills/role-linux/SKILL.md"),
        alias.join("SKILL.md"),
    )
    .unwrap();
    let (_code, report) = doctor(dir.path());
    assert_eq!(check(&report, "surface-duplicates")["outcome"], "fail");

    fs::remove_dir_all(&alias).unwrap();
    let mut mcp = fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    mcp = mcp.replace("\"mcpServers\"", "\"theme\": \"dark\",\n  \"mcpServers\"");
    fs::write(dir.path().join(".mcp.json"), mcp).unwrap();
    let (_code, report) = doctor(dir.path());
    assert_eq!(check(&report, "surface-settings")["outcome"], "fail");
}

#[test]
fn settings_conflict_aborts_without_rewriting_foreign_keys() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join(".mcp.json"),
        "{\n  \"mcpServers\": {\n    \"machineroom\": {\"command\": \"operator\"}\n  }\n}\n",
    )
    .unwrap();
    let output = mr()
        .args(["surface", "install", "--surface", "claude-code", "--repo"])
        .arg(dir.path())
        .args(["--source"])
        .arg(repo())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    assert!(text.contains("operator"));
    assert!(
        !dir.path()
            .join(".claude/.machineroom-surface.json")
            .is_file()
    );
}
