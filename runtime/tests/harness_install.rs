//! Native harness adapters: materialization, manifests, verification and uninstall.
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
        r#"{"hooks":{"sessionStart":[{"command":"python3 .cursor/hooks/session_start.py"}],"beforeShellExecution":[{"command":"python3 hooks/shell_gate.py"}]}}"#,
    );
    file(&root.join(".cursor/hooks/session_start.py"), "# start\n");
    file(&root.join(".cursor/hooks/shell_gate.py"), "# gate\n");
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
            assert!(target.join("hooks/shell_gate.py").is_file());
            assert!(target.join("rules/machineroom.mdc").is_file());
            let manifest = fs::read_to_string(target.join(install::MANIFEST)).unwrap();
            assert!(manifest.contains("\"components\": \"full\""));
            let hooks = fs::read_to_string(target.join("hooks.json")).unwrap();
            assert!(hooks.contains(&format!(
                "{}/.cursor/hooks/session_start.py",
                source.display()
            )));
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
            assert!(hooks.contains(&format!("{}/.cursor/", source.display())));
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
    file(&target.join("hooks/shell_gate.py"), "# tampered\n");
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
            .any(|error| error.contains("shell_gate.py")),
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
        .env_clear()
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
        .env_clear()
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
fn layout_matches_the_three_supported_harnesses() {
    let names: Vec<_> = layout::SPECS.iter().map(|spec| spec.harness).collect();
    assert_eq!(names, ["grok-build", "codex", "opencode"]);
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
