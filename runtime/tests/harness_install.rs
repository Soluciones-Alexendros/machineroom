//! Native harness adapters: materialization, manifests, verification and uninstall.
mod common;
use common::ClearEnv;
use machineroom_runtime::harness::{self, install, layout, verify};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn fixture(root: &Path) -> PathBuf {
    file(
        &root.join("package.json"),
        &json!({"version": "9.9.9"}).to_string(),
    );
    file(
        &root.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\nmetadata:\n  version: \"1.0.0\"\n---\n# Alpha\n",
    );
    file(
        &root.join("skills/beta/SKILL.md"),
        "---\nname: beta\nmetadata:\n  version: \"2.0.0\"\n---\n# Beta\n",
    );
    file(&root.join("skills/beta/references/notes.md"), "notes\n");
    file(
        &root.join(".cursor/hooks.json"),
        r#"{"hooks":{"sessionStart":[{"command":"mr hook session-start --protocol cursor"}],"beforeShellExecution":[{"command":"mr hook shell-gate --protocol cursor"}]}}"#,
    );
    file(&root.join(".cursor/hooks/.gitkeep"), "");
    file(
        &root.join(".cursor/agents/mr-verifier.md"),
        "---\nname: mr-verifier\ndescription: Verify evidence.\nreadonly: true\n---\n# verifier\n",
    );
    file(
        &root.join(".cursor/agents/mr-reviewer.md"),
        "---\nname: mr-reviewer\ndescription: Review changes; never implement.\nreadonly: true\n---\n# reviewer\n",
    );
    file(
        &root.join(".cursor/agents/mr-programmer.md"),
        "---\nname: mr-programmer\ndescription: Implement one packet.\nreadonly: false\n---\n# programmer\n",
    );
    file(
        &root.join(".cursor/rules/machineroom.mdc"),
        "---\nalwaysApply: true\n---\n",
    );
    fs::canonicalize(root).unwrap()
}

fn install_harness(
    source: &Path,
    repo: &Path,
    harness_name: &str,
    user: bool,
    home: Option<&Path>,
    full: bool,
) -> Value {
    install::install(&install::Request {
        harness: harness_name.into(),
        source: source.to_owned(),
        repo: repo.to_owned(),
        user,
        home: home.map(Path::to_owned),
        components: if full {
            install::Components::Full
        } else {
            install::Components::Skills
        },
        dry_run: false,
    })
    .unwrap()
}

#[test]
fn installs_all_three_harnesses_project_and_user_without_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let home = temp.path().join("home");
    fs::create_dir_all(&home).unwrap();

    for harness_name in ["grok-build", "codex", "opencode"] {
        let full = harness_name == "grok-build";
        let report = install_harness(&source, &repo, harness_name, false, Some(&home), full);
        assert_eq!(report["status"], "ok", "{report}");
        assert_eq!(report["installed"], 2, "{report}");
        let target = layout::project_target(harness_name, &repo).unwrap();
        assert!(target.join(install::MANIFEST).is_file(), "{target:?}");
        for skill in ["alpha", "beta"] {
            let directory = target.join("skills").join(skill);
            assert!(directory.is_dir(), "{}", directory.display());
            assert!(!directory.is_symlink());
            assert!(directory.join(install::SKILL_MANIFEST).is_file());
        }
        let verified = verify::report(&source, &target, harness_name).unwrap();
        assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);
        if full {
            assert!(target.join("agents/mr-verifier.md").is_file());
            assert!(target.join("hooks.json").is_file());
            assert!(target.join("rules/machineroom.mdc").is_file());
            let manifest = fs::read_to_string(target.join(install::MANIFEST)).unwrap();
            assert!(manifest.contains("\"components\": \"full\""));
            let hooks = fs::read_to_string(target.join("hooks.json")).unwrap();
            assert!(hooks.contains(&format!("{}/bin/mr hook session-start", source.display())));
        }

        let user_report = install_harness(&source, &repo, harness_name, true, Some(&home), full);
        assert_eq!(user_report["scope"], "user", "{user_report}");
        let user_target = layout::user_target(harness_name, Some(&home)).unwrap();
        assert!(user_target.join(install::MANIFEST).is_file());
        let verified = verify::report(&source, &user_target, harness_name).unwrap();
        assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);
        if full {
            assert!(!user_target.join("rules/machineroom.mdc").exists());
            assert_eq!(user_report["omitted"], json!(["rules/machineroom.mdc"]));
            let hooks = fs::read_to_string(user_target.join("hooks.json")).unwrap();
            assert!(hooks.contains(&format!("{}/bin/mr hook", source.display())));
        }
    }
}

#[test]
fn install_is_idempotent_and_dry_run_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let first = install_harness(&source, &repo, "codex", false, None, false);
    assert_eq!(first["changed"], 2);
    let second = install_harness(&source, &repo, "codex", false, None, false);
    assert_eq!(second["changed"], 0, "{second}");
    assert_eq!(second["skipped"], 2);

    let missing = temp.path().join("missing");
    let dry = install::install(&install::Request {
        harness: "grok-build".into(),
        source: source.clone(),
        repo: missing.clone(),
        user: false,
        home: None,
        components: install::Components::Full,
        dry_run: true,
    })
    .unwrap();
    assert_eq!(dry["dry_run"], true);
    assert!(!missing.join(".cursor").exists());
}

#[test]
fn uninstall_removes_only_owned_paths_and_preserves_foreign_config() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "codex", false, None, false);
    let target = repo.join(".agents");
    file(&target.join("settings.json"), "keep\n");
    file(&target.join("skills/foreign/SKILL.md"), "# foreign\n");
    let report = install::uninstall("codex", &repo, false, None, false).unwrap();
    assert_eq!(report["status"], "ok");
    assert!(
        report["removed"]
            .as_array()
            .unwrap()
            .contains(&json!("alpha"))
    );
    assert!(!target.join("skills/alpha").exists());
    assert!(!target.join("skills/beta").exists());
    assert!(!target.join(install::MANIFEST).exists());
    assert_eq!(
        fs::read_to_string(target.join("settings.json")).unwrap(),
        "keep\n"
    );
    assert!(target.join("skills/foreign/SKILL.md").is_file());
}

#[test]
fn opencode_explicit_skills_entry_is_a_collision() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    file(
        &repo.join("opencode.json"),
        &json!({"skills": [source.join("skills")]}).to_string(),
    );
    let error = install::install(&install::Request {
        harness: "opencode".into(),
        source: source.clone(),
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Skills,
        dry_run: false,
    })
    .unwrap_err();
    assert!(error.to_string().contains("duplicate"), "{error}");
    assert!(!repo.join(".opencode").exists());
}

#[test]
fn tampered_package_and_full_component_fail_verification() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "grok-build", false, None, true);
    let target = repo.join(".cursor");
    file(&target.join("skills/alpha/SKILL.md"), "tampered\n");
    file(&target.join("hooks.json"), "# tampered\n");
    let verified = verify::report(&source, &target, "grok-build").unwrap();
    assert_eq!(verified.outcome(), "fail");
    assert!(
        verified.errors.iter().any(|error| error.contains("alpha")),
        "{:?}",
        verified.errors
    );
    assert!(
        verified
            .errors
            .iter()
            .any(|error| error.contains("hooks.json")),
        "{:?}",
        verified.errors
    );

    // Re-materializing from the catalog repairs the drifted package.
    install_harness(&source, &repo, "grok-build", false, None, true);
    let verified = verify::report(&source, &target, "grok-build").unwrap();
    assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);
}

#[test]
fn foreign_destination_conflicts_abort_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    file(
        &repo.join(".agents/skills/alpha/SKILL.md"),
        "# user skill\n",
    );
    let error = install::install(&install::Request {
        harness: "codex".into(),
        source,
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Skills,
        dry_run: false,
    })
    .unwrap_err();
    assert!(error.to_string().contains("conflict"), "{error}");
    assert_eq!(
        fs::read_to_string(repo.join(".agents/skills/alpha/SKILL.md")).unwrap(),
        "# user skill\n"
    );
    assert!(!repo.join(".agents/skills/beta").exists());
    assert!(!repo.join(".agents/.machineroom-install.json").exists());
}

#[test]
fn codex_migrates_legacy_owned_links_and_rejects_foreign_ones() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let legacy = repo.join(".codex");
    fs::create_dir_all(legacy.join("skills")).unwrap();
    symlink(source.join("skills/alpha"), legacy.join("skills/alpha")).unwrap();
    file(
        &legacy.join(".machineroom-install-manifest.json"),
        &json!({"schema_version": 2, "source_root": source, "resources": ["alpha"]}).to_string(),
    );
    let report = install_harness(&source, &repo, "codex", false, None, false);
    assert_eq!(report["migrated"], 1);
    assert!(!legacy.join("skills/alpha").exists());
    assert!(
        repo.join(".agents/skills/alpha/.machineroom-skill.json")
            .is_file()
    );

    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let foreign = repo.join(".codex/skills/alpha");
    fs::create_dir_all(&foreign).unwrap();
    let error = install::install(&install::Request {
        harness: "codex".into(),
        source,
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Skills,
        dry_run: false,
    })
    .unwrap_err();
    assert!(
        error.to_string().contains("foreign skill collision"),
        "{error}"
    );
    assert!(foreign.is_dir());
    assert!(!repo.join(".agents").exists());
}

#[test]
fn native_install_and_doctor_work_without_python3_on_path() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let runtime = temp.path().join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    for relative in ["skills", ".cursor"] {
        copy_tree(&source.join(relative), &runtime.join(relative));
    }
    file(
        &runtime.join("package.json"),
        &json!({"version": "9.9.9"}).to_string(),
    );
    file(
        &runtime.join(".runtime-manifest.json"),
        &json!({
            "schema_version": 1, "version": "9.9.9",
            "digest": runtime_digest(&runtime), "origin": "fixture"
        })
        .to_string(),
    );
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env_clear_keep_coverage()
        .env("HOME", &home)
        .env("PATH", "/nonexistent")
        .args(["install", "--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--runtime")
        .arg(&runtime)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(repo.join(".agents/skills/alpha/SKILL.md").is_file());

    let doctor = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env_clear_keep_coverage()
        .env("HOME", &home)
        .env("PATH", "/nonexistent")
        .args(["doctor", "--harness", "codex", "--target"])
        .arg(&repo)
        .arg("--source")
        .arg(&runtime)
        .arg("--home")
        .arg(&home)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        doctor.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&doctor.stdout)
    );
    let report: Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert_eq!(report["outcome"], "pass");
}

fn runtime_digest(root: &Path) -> String {
    fn walk(root: &Path, relative: &Path, files: &mut BTreeMap<PathBuf, ()>) {
        for entry in fs::read_dir(root.join(relative)).unwrap() {
            let entry = entry.unwrap();
            let child = relative.join(entry.file_name());
            if entry.path().is_dir() {
                walk(root, &child, files);
            } else {
                files.insert(child, ());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, Path::new(""), &mut files);
    files.remove(Path::new(".runtime-manifest.json"));
    let mut digest = Sha256::new();
    for path in files.keys() {
        digest.update(path.to_str().unwrap().as_bytes());
        digest.update([0]);
        digest.update(fs::read(root.join(path)).unwrap());
        digest.update([0]);
    }
    format!("{:x}", digest.finalize())
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn layout_matches_the_supported_harnesses() {
    let names: Vec<_> = layout::SPECS.iter().map(|spec| spec.harness).collect();
    assert_eq!(names, ["grok-build", "codex", "opencode", "claude-code"]);
    assert_eq!(
        harness::layout::spec("grok-build").unwrap().project_root,
        ".cursor"
    );
    assert_eq!(
        harness::layout::spec("codex").unwrap().project_root,
        ".agents"
    );
    assert_eq!(
        harness::layout::spec("opencode").unwrap().project_root,
        ".opencode"
    );
    assert_eq!(
        harness::layout::spec("claude-code").unwrap().project_root,
        ".claude"
    );
    assert!(
        harness::layout::spec("claude-code")
            .unwrap()
            .full_components
    );
}

#[test]
fn opencode_receives_the_same_agent_profiles_with_readonly_permissions() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "opencode", false, None, false);
    let agents = repo.join(".opencode/agents");
    for name in ["mr-verifier.md", "mr-reviewer.md", "mr-programmer.md"] {
        assert!(agents.join(name).is_file(), "missing {name}");
    }
    let reviewer = fs::read_to_string(agents.join("mr-reviewer.md")).unwrap();
    assert!(reviewer.contains("mode: subagent"), "{reviewer}");
    assert!(reviewer.contains("effect: deny"), "{reviewer}");
    assert!(reviewer.contains("action: edit"), "{reviewer}");
    assert!(reviewer.contains("action: shell"), "{reviewer}");
    assert!(reviewer.contains("# reviewer"), "{reviewer}");
    let programmer = fs::read_to_string(agents.join("mr-programmer.md")).unwrap();
    assert!(!programmer.contains("permissions:"), "{programmer}");
    assert!(programmer.contains("# programmer"), "{programmer}");
    // Codex has no agent surface: it must not receive agent files.
    install_harness(&source, &repo, "codex", false, None, false);
    assert!(!repo.join(".agents/agents").exists());
}

#[test]
fn uninstall_removes_generated_opencode_agent_profiles() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "opencode", false, None, false);
    let agents = repo.join(".opencode/agents");
    assert!(agents.join("mr-reviewer.md").is_file());
    install::uninstall("opencode", &repo, false, None, false).unwrap();
    assert!(!agents.join("mr-reviewer.md").exists());
}

#[test]
fn tampered_opencode_agent_fails_native_verification() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "opencode", false, None, false);
    let agent = repo.join(".opencode/agents/mr-reviewer.md");
    fs::write(&agent, "tampered\n").unwrap();
    let report = verify::report(&source, &repo.join(".opencode"), "opencode").unwrap();
    assert_eq!(report.outcome(), "fail", "{:?}", report.errors);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("mr-reviewer.md"))
    );
}

fn claude_fixture(root: &Path) -> PathBuf {
    let source = fixture(root);
    file(
        &source.join("skills/alpha/scripts/run.sh"),
        "#!/bin/sh\necho alpha\n",
    );
    file(
        &source.join("rendered/claude-code/skills/alpha/SKILL.md"),
        "---\nname: alpha\nmetadata:\n  version: \"1.0.0\"\n---\n# Alpha Claude\n",
    );
    file(
        &source.join("rendered/claude-code/skills/beta/SKILL.md"),
        "---\nname: beta\nmetadata:\n  version: \"2.0.0\"\n---\n# Beta Claude\n",
    );
    file(
        &source.join("rendered/claude-code/agents/mr-verifier.md"),
        "---\nname: mr-verifier\n---\n# claude verifier\n",
    );
    file(
        &source.join("rendered/claude-code/rules/machineroom.md"),
        "# machineroom\n",
    );
    file(
        &source.join("rendered/claude-code/mcp.json"),
        r#"{"mcpServers":{"machineroom":{"command":"mr-mcp","args":["--repo","."]}}}"#,
    );
    source
}

fn home_names(home: &Path) -> Vec<String> {
    let mut names = fs::read_dir(home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn claude_project_install_keeps_scripts_and_leaves_home_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    let before = home_names(&home);

    let report = install_harness(&source, &repo, "claude-code", false, Some(&home), false);
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(home_names(&home), before);
    assert!(!home.join(".claude").exists());
    assert!(!home.join(".claude.json").exists());

    let skill = repo.join(".claude/skills/alpha");
    assert!(skill.join("scripts/run.sh").is_file());
    assert!(skill.join(".machineroom-skill.json").is_file());
    let installed = fs::read_to_string(skill.join("SKILL.md")).unwrap();
    assert!(installed.contains("# Alpha Claude"), "{installed}");
    assert!(!installed.contains("# Alpha\n"));
    assert!(repo.join(".claude/agents/mr-verifier.md").is_file());
    assert!(repo.join(".claude/rules/machineroom.md").is_file());
    let mcp = fs::read_to_string(repo.join(".mcp.json")).unwrap();
    assert!(mcp.contains("\"machineroom\""), "{mcp}");

    let verified = verify::report(&source, &repo.join(".claude"), "claude-code").unwrap();
    assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);

    fs::write(skill.join("SKILL.md"), "tampered\n").unwrap();
    let broken = verify::report(&source, &repo.join(".claude"), "claude-code").unwrap();
    assert_eq!(broken.outcome(), "fail", "{:?}", broken.errors);
}

#[test]
fn claude_user_install_omits_the_project_rule() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();

    let report = install_harness(&source, &repo, "claude-code", true, Some(&home), false);
    assert_eq!(
        report["omitted"],
        json!(["rules/machineroom.md"]),
        "{report}"
    );
    assert!(home.join(".claude/skills/alpha/scripts/run.sh").is_file());
    assert!(!home.join(".claude/rules/machineroom.md").exists());
    assert!(home.join(".claude.json").is_file());
    assert!(!repo.join(".claude").exists());
    assert!(!repo.join(".mcp.json").exists());
    let verified = verify::report(&source, &home.join(".claude"), "claude-code").unwrap();
    assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);
}

#[test]
fn claude_user_install_writes_an_absolute_mcp_command_and_migrates_the_legacy_one() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    // A config written by <= 12.9.3: neither Claude Code nor Grok expanded it.
    fs::write(
        home.join(".claude.json"),
        json!({"theme": "dark", "mcpServers": {"machineroom": {
            "command": "${MACHINEROOM_RUNTIME:-$HOME/.local/share/machineroom/current}/bin/mr-mcp",
            "args": ["--repo", "."]
        }}})
        .to_string(),
    )
    .unwrap();

    install_harness(&source, &repo, "claude-code", true, Some(&home), false);
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
    let command = config["mcpServers"]["machineroom"]["command"]
        .as_str()
        .unwrap();
    assert!(Path::new(command).is_absolute(), "{command}");
    assert!(command.ends_with("/bin/mr-mcp"), "{command}");
    assert!(!command.contains('$'), "{command}");
    assert_eq!(config["theme"], "dark");
}

#[test]
fn claude_user_doctor_tolerates_claude_rewriting_its_own_state_file() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join(".claude.json"), r#"{"numStartups": 1}"#).unwrap();
    install_harness(&source, &repo, "claude-code", true, Some(&home), false);
    // Claude Code updates its own keys on every start.
    let path = home.join(".claude.json");
    let mut config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    config["numStartups"] = json!(2);
    fs::write(&path, config.to_string()).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .args([
            "doctor",
            "--harness",
            "claude-code",
            "--user",
            "--json",
            "--source",
        ])
        .arg(&source)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let settings = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["id"] == "claude-code-settings")
        .unwrap();
    assert_eq!(settings["outcome"], "pass", "{settings}");
}

#[test]
fn claude_user_uninstall_keeps_a_preexisting_config_valid_json() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join(".claude.json"), "{}\n").unwrap();
    install_harness(&source, &repo, "claude-code", true, Some(&home), false);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_mr"))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .args(["uninstall", "--harness", "claude-code", "--user", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = fs::read_to_string(home.join(".claude.json")).unwrap();
    let config: serde_json::Value = serde_json::from_str(&text).expect(&text);
    assert!(config.get("mcpServers").is_none(), "{text}");
}

#[test]
fn claude_uninstall_preserves_other_harnesses_and_restores_mcp() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    install_harness(&source, &repo, "codex", false, None, false);
    file(
        &repo.join(".mcp.json"),
        "{\n  \"mcpServers\": {\n    \"other\": {\"command\": \"keep\"}\n  }\n}\n",
    );
    install_harness(&source, &repo, "claude-code", false, None, false);
    let report = install::uninstall("claude-code", &repo, false, None, false).unwrap();
    assert_eq!(report["status"], "ok", "{report}");
    assert!(!repo.join(".claude/skills/alpha").exists());
    assert!(repo.join(".agents/skills/alpha/SKILL.md").is_file());
    let mcp = fs::read_to_string(repo.join(".mcp.json")).unwrap();
    assert!(mcp.contains("\"other\""), "{mcp}");
    assert!(!mcp.contains("machineroom"), "{mcp}");
}

#[test]
fn claude_mcp_conflict_aborts_without_rewriting_settings() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let foreign =
        "{\n  \"mcpServers\": {\n    \"machineroom\": {\"command\": \"foreign\"}\n  }\n}\n";
    file(&repo.join(".mcp.json"), foreign);
    let error = install::install(&install::Request {
        harness: "claude-code".into(),
        source: source.clone(),
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Skills,
        dry_run: false,
    })
    .unwrap_err();
    assert!(error.to_string().contains("settings conflict"), "{error}");
    assert_eq!(fs::read_to_string(repo.join(".mcp.json")).unwrap(), foreign);
    assert!(!repo.join(".claude/.machineroom-install.json").exists());
}

#[test]
fn claude_full_install_writes_native_hooks_and_keeps_foreign_settings() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    file(
        &repo.join(".claude/settings.json"),
        r#"{
  "permissions": {"allow": ["Read"]},
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "keep-session"}]}],
    "PreToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "keep-edit"}]}]
  }
}
"#,
    );

    let report = install_harness(&source, &repo, "claude-code", false, Some(&home), true);
    assert_eq!(report["status"], "ok", "{report}");
    assert!(!home.join(".claude").exists());
    let settings = fs::read_to_string(repo.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("\"permissions\""), "{settings}");
    assert!(settings.contains("keep-session"), "{settings}");
    assert!(settings.contains("keep-edit"), "{settings}");
    assert!(settings.contains("session-start"), "{settings}");
    assert!(settings.contains("route-context"), "{settings}");
    assert!(settings.contains("shell-gate"), "{settings}");
    assert!(settings.contains("--protocol"), "{settings}");
    assert!(settings.contains("claude"), "{settings}");
    assert!(
        settings.contains(&format!("{}/bin/mr", source.display())),
        "{settings}"
    );
    assert!(!settings.contains("python"), "{settings}");
    let verified = verify::report(&source, &repo.join(".claude"), "claude-code").unwrap();
    assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);

    let again = install_harness(&source, &repo, "claude-code", false, Some(&home), true);
    assert_eq!(again["status"], "ok", "{again}");

    let uninstall = install::uninstall("claude-code", &repo, false, None, false).unwrap();
    assert_eq!(uninstall["status"], "ok", "{uninstall}");
    let restored = fs::read_to_string(repo.join(".claude/settings.json")).unwrap();
    assert!(restored.contains("keep-session"), "{restored}");
    assert!(restored.contains("keep-edit"), "{restored}");
    assert!(restored.contains("\"permissions\""), "{restored}");
    assert!(!restored.contains("shell-gate"), "{restored}");
    assert!(!restored.contains("/bin/mr"), "{restored}");
}

#[test]
fn claude_hook_conflict_aborts_without_rewriting_settings() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let foreign = r#"{
  "hooks": {
    "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "foreign", "args": ["hook", "shell-gate", "--protocol", "claude"]}]}]
  }
}
"#;
    file(&repo.join(".claude/settings.json"), foreign);
    let error = install::install(&install::Request {
        harness: "claude-code".into(),
        source,
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Full,
        dry_run: false,
    })
    .unwrap_err();
    assert!(error.to_string().contains("settings conflict"), "{error}");
    assert_eq!(
        fs::read_to_string(repo.join(".claude/settings.json")).unwrap(),
        foreign
    );
    assert!(!repo.join(".claude/.machineroom-install.json").exists());
}

#[test]
fn doctor_user_checks_user_scope_destinations() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    // In-process install resolves OpenCode under the ambient XDG_CONFIG_HOME (CI runners
    // set one); hand the same base to the doctor subprocess.
    let config = layout::user_target("opencode", Some(&home))
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let doctor = |harness_name: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_mr"))
            .env_clear_keep_coverage()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("PATH", "/nonexistent")
            .args(["doctor", "--harness", harness_name, "--user", "--source"])
            .arg(&source)
            .arg("--json")
            .current_dir(&repo)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        (output.status.code(), report)
    };
    let skill_check = |report: &Value, harness_name: &str| -> Value {
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["id"] == format!("{harness_name}-skill-links"))
            .cloned()
            .unwrap()
    };

    for harness_name in ["grok-build", "opencode"] {
        let (_, report) = doctor(harness_name);
        assert_eq!(
            skill_check(&report, harness_name)["outcome"],
            "not_applicable",
            "{report}"
        );
        let installed = install_harness(&source, &repo, harness_name, true, Some(&home), false);
        assert_eq!(installed["scope"], "user", "{installed}");
        // The bare fixture fails unrelated release checks; only the harness gate matters here.
        let (_, report) = doctor(harness_name);
        let check = skill_check(&report, harness_name);
        assert_eq!(check["outcome"], "pass", "{report}");
        let target = layout::user_target(harness_name, Some(&home)).unwrap();
        file(&target.join("skills/alpha/SKILL.md"), "tampered\n");
        let (code, report) = doctor(harness_name);
        assert_eq!(code, Some(1), "{report}");
        assert_eq!(skill_check(&report, harness_name)["outcome"], "fail");
    }
}

#[test]
fn opencode_config_install_prunes_owned_skills_and_keeps_agents() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let target = layout::project_target("opencode", &repo).unwrap();
    let request = |components| install::Request {
        harness: "opencode".into(),
        source: source.clone(),
        repo: repo.clone(),
        user: false,
        home: None,
        components,
        dry_run: false,
    };
    install::install(&request(install::Components::Skills)).unwrap();
    assert!(target.join("skills/alpha/SKILL.md").is_file());
    // A foreign skill next to ours must survive the switch.
    file(&target.join("skills/foreign/SKILL.md"), "# foreign\n");

    let report = install::install(&request(install::Components::Config)).unwrap();
    assert_eq!(report["components"], "config", "{report}");
    assert_eq!(report["installed"], 0, "{report}");
    assert_eq!(report["pruned"], 2, "{report}");
    assert!(!target.join("skills/alpha").exists());
    assert!(!target.join("skills/beta").exists());
    assert!(target.join("skills/foreign/SKILL.md").is_file());
    let manifest: Value =
        serde_json::from_slice(&fs::read(target.join(install::MANIFEST)).unwrap()).unwrap();
    assert_eq!(manifest["components"], "config");
    assert_eq!(manifest["skills"], json!([]));
    assert!(
        manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == "agents/mr-verifier.md"),
        "{manifest}"
    );
    let verified = verify::report(&source, &target, "opencode").unwrap();
    assert_eq!(verified.outcome(), "pass", "{:?}", verified.errors);

    let error = install::install(&install::Request {
        harness: "codex".into(),
        ..request(install::Components::Config)
    })
    .unwrap_err();
    assert!(error.to_string().contains("only supported for opencode"));
}

#[test]
fn doctor_all_user_requires_one_catalog_per_client() {
    let temp = tempfile::tempdir().unwrap();
    let source = claude_fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    let home = temp.path().join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();
    let config = layout::user_target("opencode", Some(&home))
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let user_install = |harness_name: &str, components| {
        install::install(&install::Request {
            harness: harness_name.into(),
            source: source.clone(),
            repo: repo.clone(),
            user: true,
            home: Some(home.clone()),
            components,
            dry_run: false,
        })
        .unwrap()
    };
    let doctor = || -> BTreeMap<String, String> {
        let output = Command::new(env!("CARGO_BIN_EXE_mr"))
            .env_clear_keep_coverage()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config)
            .env("PATH", "/nonexistent")
            .args(["doctor", "--harness", "all", "--user", "--source"])
            .arg(&source)
            .arg("--json")
            .current_dir(&repo)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|check| {
                (
                    check["id"].as_str().unwrap().to_owned(),
                    check["outcome"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };

    user_install("opencode", install::Components::Config);
    let checks = doctor();
    assert_eq!(checks["opencode-single-catalog"], "fail", "{checks:?}");

    user_install("claude-code", install::Components::Full);
    let checks = doctor();
    assert_eq!(checks["opencode-single-catalog"], "pass", "{checks:?}");
    assert_eq!(checks["discovery-duplicates"], "pass", "{checks:?}");

    // Codex writes ~/.agents/skills, which Grok Build and OpenCode also read.
    user_install("codex", install::Components::Skills);
    let checks = doctor();
    assert_eq!(checks["discovery-duplicates"], "fail", "{checks:?}");
}

#[test]
fn opencode_install_registers_mcp_and_uninstall_restores_foreign_config() {
    let temp = tempfile::tempdir().unwrap();
    let source = fixture(&temp.path().join("source"));
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let config = repo.join("opencode.json");
    file(&config, r#"{"theme":"dark"}"#);

    let report = install_harness(&source, &repo, "opencode", false, None, false);
    assert!(report["notes"].is_null(), "{report}");
    let data: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert_eq!(data["theme"], "dark");
    assert_eq!(
        data["mcp"]["servers"]["machineroom"],
        json!({
            "type": "local",
            "command": [source.join("bin/mr-mcp").to_str().unwrap(), "--repo", "."]
        })
    );
    // Idempotent: a second install keeps one identical entry.
    install_harness(&source, &repo, "opencode", false, None, false);

    install::uninstall("opencode", &repo, false, None, false).unwrap();
    let data: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert_eq!(data, json!({"theme": "dark"}));

    // A config with comments is never rewritten.
    let commented = "// mine\n{\"theme\":\"dark\"}\n";
    file(&config, commented);
    let report = install_harness(&source, &repo, "opencode", false, None, false);
    assert!(
        report["notes"][0].as_str().unwrap().contains("comments"),
        "{report}"
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), commented);

    // A foreign machineroom entry is a conflict, not an overwrite.
    install::uninstall("opencode", &repo, false, None, false).unwrap();
    let foreign = r#"{"mcp":{"servers":{"machineroom":{"type":"local","command":["other"]}}}}"#;
    file(&config, foreign);
    let error = install::install(&install::Request {
        harness: "opencode".into(),
        source: source.clone(),
        repo: repo.clone(),
        user: false,
        home: None,
        components: install::Components::Skills,
        dry_run: false,
    })
    .unwrap_err();
    assert!(error.to_string().contains("already differs"), "{error}");
    assert_eq!(fs::read_to_string(&config).unwrap(), foreign);
}
