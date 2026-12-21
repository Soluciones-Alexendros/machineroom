//! Failure paths of the harness installer: hostile manifests, interrupted installs,
//! partial settings writes and dry runs. Every case checks what is left on disk.
use machineroom_runtime::harness::{install, layout, verify};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every path under `root` with its bytes (directories and links are marked).
fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_owned();
            if path.is_symlink() {
                into.insert(name, b"<link>".to_vec());
            } else if path.is_dir() {
                into.insert(name, b"<dir>".to_vec());
                walk(root, &path, into);
            } else {
                into.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    source: PathBuf,
    repo: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let source = root.join("source");
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        file(&source.join("package.json"), r#"{"version":"9.9.9"}"#);
        for (name, version) in [("alpha", "1.0.0"), ("beta", "2.0.0")] {
            let text = format!("---\nname: {name}\nmetadata:\n  version: \"{version}\"\n---\n");
            file(&source.join(format!("skills/{name}/SKILL.md")), &text);
            file(
                &source.join(format!("rendered/claude-code/skills/{name}/SKILL.md")),
                &text,
            );
        }
        file(
            &source.join(".cursor/hooks.json"),
            r#"{"hooks":{"sessionStart":[{"command":"mr hook session-start --protocol cursor"},{"note":"no command"}]}}"#,
        );
        file(&source.join(".cursor/hooks/.gitkeep"), "");
        file(&source.join(".cursor/rules/machineroom.mdc"), "rule\n");
        file(
            &source.join(".cursor/agents/mr-verifier.md"),
            "---\nname: mr-verifier\ndescription: Verify.\nreadonly: true\n---\nbody\n",
        );
        file(
            &source.join("rendered/claude-code/agents/mr-verifier.md"),
            "---\nname: mr-verifier\n---\n",
        );
        file(
            &source.join("rendered/claude-code/rules/machineroom.md"),
            "# rule\n",
        );
        file(
            &source.join("rendered/claude-code/mcp.json"),
            r#"{"mcpServers":{"machineroom":{"command":"mr-mcp","args":["--repo","."]}}}"#,
        );
        Self {
            _temp: temp,
            root,
            source,
            repo,
        }
    }

    fn request(&self, harness: &str, components: install::Components) -> install::Request {
        install::Request {
            harness: harness.into(),
            source: self.source.clone(),
            repo: self.repo.clone(),
            user: false,
            // Keeps the OpenCode collision check away from the real user config.
            home: Some(self.root.join("home")),
            components,
            dry_run: false,
        }
    }

    fn install(&self, harness: &str, components: install::Components) -> Value {
        install::install(&self.request(harness, components)).unwrap()
    }

    fn install_error(&self, harness: &str, components: install::Components) -> String {
        install::install(&self.request(harness, components))
            .unwrap_err()
            .to_string()
    }

    fn uninstall(&self, harness: &str) -> Value {
        install::uninstall(harness, &self.repo, false, None, false).unwrap()
    }
}

/// A repository can commit its own install manifest, so its names are untrusted.
#[test]
fn uninstall_never_leaves_the_skills_directory() {
    let fixture = Fixture::new();
    let outside = fixture.root.join("outside");
    file(&outside.join("keep.txt"), "user data");
    let target = fixture.repo.join(".agents");
    file(&target.join("skills/mine/notes.md"), "user skill");
    file(&target.join("other/keep.txt"), "user data");
    file(
        &target.join(install::MANIFEST),
        &json!({
            "schema_version": install::SCHEMA_VERSION, "harness": "codex",
            "skills": [
                {"name": outside}, {"name": "../other"}, {"name": ""}, {"name": "mine"}
            ],
            "files": [{"path": "../../outside/keep.txt"}, {"path": "/etc/hostname"}]
        })
        .to_string(),
    );
    let report = fixture.uninstall("codex");
    assert_eq!(report["removed"], json!([]), "{report}");
    assert!(outside.join("keep.txt").is_file());
    assert!(target.join("other/keep.txt").is_file());
    assert!(target.join("skills/mine/notes.md").is_file());
}

/// A project manifest must not name settings files of another directory.
#[test]
fn project_uninstall_ignores_settings_outside_the_repository() {
    use sha2::{Digest, Sha256};
    for harness in ["claude-code", "opencode"] {
        for owned in ["mcpServers.machineroom", "hooks.machineroom"] {
            let fixture = Fixture::new();
            let foreign = fixture.root.join("foreign.json");
            let text =
                "{\"mcpServers\":{\"machineroom\":{}},\"mcp\":{\"servers\":{\"machineroom\":{}}}}";
            file(&foreign, text);
            let target = layout::project_target(harness, &fixture.repo).unwrap();
            file(
                &target.join(install::MANIFEST),
                &json!({
                    "schema_version": install::SCHEMA_VERSION, "harness": harness,
                    "skills": [], "files": [],
                    "settings": [{
                        "path": foreign, "created": true, "owned": owned,
                        "sha256": format!("{:x}", Sha256::digest(text))
                    }]
                })
                .to_string(),
            );
            let report = fixture.uninstall(harness);
            assert_eq!(report["removed"], json!([]), "{report}");
            assert_eq!(fs::read_to_string(&foreign).unwrap(), text, "{harness}");
        }
    }
}

/// The MCP file is written before the hooks: a hook conflict must undo it.
#[test]
fn claude_hook_conflict_leaves_no_trace_of_the_install() {
    let fixture = Fixture::new();
    file(
        &fixture.repo.join(".claude/settings.json"),
        r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"foreign","args":["hook","shell-gate","--protocol","claude"]}]}]}}"#,
    );
    let before = tree(&fixture.repo);
    let error = fixture.install_error("claude-code", install::Components::Full);
    assert!(error.contains("settings conflict"), "{error}");
    assert_eq!(tree(&fixture.repo), before);
}

/// Same rollback when the very first settings merge fails.
#[test]
fn claude_mcp_conflict_leaves_no_trace_of_the_install() {
    let fixture = Fixture::new();
    file(
        &fixture.repo.join(".mcp.json"),
        r#"{"mcpServers":{"machineroom":{"command":"foreign"}}}"#,
    );
    let error = fixture.install_error("claude-code", install::Components::Skills);
    assert!(error.contains("settings conflict"), "{error}");
    let after = tree(&fixture.repo);
    assert!(
        after
            .keys()
            .all(|path| !path.to_string_lossy().contains("machineroom")),
        "{after:?}"
    );
}

/// A failure half way through the swap restores the previous version.
#[test]
fn failed_upgrade_restores_the_previous_install() {
    let fixture = Fixture::new();
    fixture.install("grok-build", install::Components::Full);
    let before = tree(&fixture.repo);
    file(
        &fixture.source.join("skills/alpha/SKILL.md"),
        "---\nname: alpha\nmetadata:\n  version: \"1.1.0\"\n---\nnew\n",
    );
    file(&fixture.source.join(".cursor/agents/mr-new.md"), "new\n");
    file(&fixture.source.join(".cursor/hooks/nested/new.sh"), "new\n");
    // `hooks/nested` cannot be created: a foreign file sits on its parent path.
    file(&fixture.repo.join(".cursor/hooks/nested"), "foreign");
    let mut expected = before;
    expected.insert(PathBuf::from(".cursor/hooks/nested"), b"foreign".to_vec());
    fixture.install_error("grok-build", install::Components::Full);
    assert_eq!(tree(&fixture.repo), expected);
}

/// The journal is write-ahead: whatever the instant of the crash, the next run
/// finds either the old entry in place or its backup.
#[test]
fn interrupted_install_is_recovered_before_the_next_one() {
    let fixture = Fixture::new();
    fixture.install("codex", install::Components::Skills);
    let target = fixture.repo.join(".agents");
    let before = tree(&target);
    let backups = target.join(".machineroom-install-backups");
    let journal = target.join(".machineroom-install-journal.json");

    // Crash after the swap: `alpha` is new, its backup exists, `gamma` was created.
    fs::create_dir_all(&backups).unwrap();
    fs::rename(target.join("skills/alpha"), backups.join("0-alpha")).unwrap();
    file(&target.join("skills/alpha/SKILL.md"), "half written");
    file(&target.join("skills/gamma/SKILL.md"), "half written");
    // `beta` was journaled but its rename never happened.
    file(
        &journal,
        &json!({"schema_version": 1, "entries": [
            {"dest": "skills/alpha", "backup": "0-alpha"},
            {"dest": "skills/gamma", "backup": null},
            {"dest": "skills/beta", "backup": "2-beta"},
            {"dest": "../../escape", "backup": null},
            {"backup": null}
        ]})
        .to_string(),
    );
    file(&fixture.root.join("escape"), "user data");

    // A dry run writes nothing, so it reports the pending recovery instead.
    let interrupted = tree(&fixture.repo);
    let mut dry = fixture.request("codex", install::Components::Skills);
    dry.dry_run = true;
    for error in [
        install::install(&dry).unwrap_err(),
        install::uninstall("codex", &fixture.repo, false, None, true).unwrap_err(),
    ] {
        assert!(error.to_string().contains("pending recovery"), "{error}");
    }
    assert_eq!(tree(&fixture.repo), interrupted);

    let report = fixture.install("codex", install::Components::Skills);
    assert_eq!(report["changed"], 0, "{report}");
    assert_eq!(tree(&target), before);
    assert!(fixture.root.join("escape").is_file());
}

#[test]
fn unreadable_journal_is_dropped_without_touching_the_install() {
    let fixture = Fixture::new();
    fixture.install("codex", install::Components::Skills);
    let target = fixture.repo.join(".agents");
    let before = tree(&target);
    file(&target.join(".machineroom-install-journal.json"), "{broken");
    fixture.install("codex", install::Components::Skills);
    assert_eq!(tree(&target), before);
}

#[test]
fn requests_that_cannot_be_served_fail_before_writing() {
    let fixture = Fixture::new();
    use install::Components::{Config, Full, Skills};
    for (harness, components, expected) in [
        ("codex", Full, "--components full is only supported"),
        ("codex", Config, "--components config is only supported"),
        ("cursor", Skills, "unsupported harness"),
    ] {
        let error = fixture.install_error(harness, components);
        assert!(error.contains(expected), "{harness}: {error}");
    }
    let mut privileged = fixture.request("opencode", Skills);
    privileged.source = fixture.root.join("empty");
    fs::create_dir_all(&privileged.source).unwrap();
    let error = install::install(&privileged).unwrap_err().to_string();
    assert!(error.contains("missing or empty"), "{error}");
    assert!(tree(&fixture.repo).is_empty());

    assert_eq!(install::Components::parse(None).unwrap(), Skills);
    for value in ["skills", "full", "config"] {
        let parsed = install::Components::parse(Some(value)).unwrap();
        assert_eq!(parsed.as_str(), value);
    }
    let error = install::Components::parse(Some("all")).unwrap_err();
    assert!(error.to_string().contains("got 'all'"), "{error}");
}

#[test]
fn incomplete_payloads_name_the_missing_component() {
    for (harness, missing, expected) in [
        ("grok-build", ".cursor/agents", "missing .cursor/agents"),
        (
            "grok-build",
            ".cursor/hooks.json",
            "missing .cursor/hooks.json",
        ),
        (
            "grok-build",
            ".cursor/rules/machineroom.mdc",
            "missing .cursor/rules/machineroom.mdc",
        ),
        (
            "claude-code",
            "rendered/claude-code/agents",
            "missing rendered/claude-code agents or rules",
        ),
        (
            "claude-code",
            "rendered/claude-code/skills/alpha",
            "rendered Claude skill missing",
        ),
        (
            "claude-code",
            "rendered/claude-code/mcp.json",
            "missing MCP snippet",
        ),
    ] {
        let fixture = Fixture::new();
        let path = fixture.source.join(missing);
        if path.is_dir() {
            fs::remove_dir_all(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        let error = fixture.install_error(harness, install::Components::Full);
        assert!(error.contains(expected), "{missing}: {error}");
        let left = tree(&fixture.repo);
        assert!(
            left.keys()
                .all(|path| !path.to_string_lossy().contains("machineroom")),
            "{missing}: {left:?}"
        );
    }
}

#[test]
fn component_links_are_rejected() {
    let fixture = Fixture::new();
    symlink(
        "/etc/hostname",
        fixture.source.join(".cursor/agents/link.md"),
    )
    .unwrap();
    let error = fixture.install_error("grok-build", install::Components::Full);
    assert!(error.contains("rejects symlink"), "{error}");
    assert!(tree(&fixture.repo).is_empty());
}

#[test]
fn foreign_component_file_is_preserved() {
    let fixture = Fixture::new();
    file(&fixture.repo.join(".cursor/agents/mr-verifier.md"), "mine");
    let before = tree(&fixture.repo);
    let error = fixture.install_error("grok-build", install::Components::Full);
    assert!(error.contains("foreign resource preserved"), "{error}");
    assert_eq!(tree(&fixture.repo), before);
}

#[test]
fn uninstall_retains_what_the_operator_changed() {
    let fixture = Fixture::new();
    fixture.install("grok-build", install::Components::Full);
    let target = fixture.repo.join(".cursor");
    file(&target.join("hooks.json"), "edited");
    file(
        &target.join("skills/alpha").join(install::SKILL_MANIFEST),
        r#"{"digest":"other"}"#,
    );
    fs::remove_dir_all(target.join("skills/beta")).unwrap();
    fs::remove_file(target.join("agents/mr-verifier.md")).unwrap();

    let before = tree(&fixture.repo);
    let dry = install::uninstall("grok-build", &fixture.repo, false, None, true).unwrap();
    assert_eq!(dry["status"], "simulated", "{dry}");
    assert_eq!(tree(&fixture.repo), before);

    let report = fixture.uninstall("grok-build");
    assert_eq!(report["retained"], json!(["alpha", "hooks.json"]));
    assert_eq!(report["removed"], dry["removed"]);
    assert_eq!(
        fs::read_to_string(target.join("hooks.json")).unwrap(),
        "edited"
    );
    assert!(!target.join("agents").exists());
    assert_eq!(fixture.uninstall("grok-build")["status"], "absent");
}

#[test]
fn legacy_link_manifest_removes_only_links_into_its_source() {
    let fixture = Fixture::new();
    let target = fixture.repo.join(".agents");
    fs::create_dir_all(target.join("skills")).unwrap();
    symlink(
        fixture.source.join("skills/alpha"),
        target.join("skills/alpha"),
    )
    .unwrap();
    symlink(&fixture.root, target.join("skills/beta")).unwrap();
    file(&target.join("generated.json"), "{}");
    file(
        &target.join(install::LEGACY_MANIFEST),
        &json!({
            "schema_version": 1, "source_root": fixture.source,
            "resources": [
                "alpha", "beta", "absent", 7,
                {"path": "generated.json", "kind": "generated"},
                {"path": "../../outside"}
            ]
        })
        .to_string(),
    );
    let dry = install::uninstall("codex", &fixture.repo, false, None, true).unwrap();
    assert_eq!(dry["status"], "simulated", "{dry}");
    assert!(target.join(install::LEGACY_MANIFEST).is_file());

    let report = fixture.uninstall("codex");
    assert_eq!(report["legacy"], true, "{report}");
    assert_eq!(report["removed"], json!(["skills/alpha"]));
    assert_eq!(report["retained"], json!(["skills/beta", "generated.json"]));
    assert!(target.join("skills/beta").is_symlink());
    assert!(fixture.source.join("skills/alpha/SKILL.md").is_file());
    assert!(!target.join(install::LEGACY_MANIFEST).exists());
}

/// Pre-M11 Codex installs lived in `.codex`; uninstall still finds them.
#[test]
fn codex_uninstall_falls_back_to_the_legacy_directory() {
    let fixture = Fixture::new();
    file(
        &fixture.repo.join(".codex").join(install::MANIFEST),
        &json!({"schema_version": 1, "resources": []}).to_string(),
    );
    let report = fixture.uninstall("codex");
    assert_eq!(report["target"], json!(fixture.repo.join(".codex")));
    assert_eq!(report["legacy"], true, "{report}");
}

#[test]
fn verification_names_every_kind_of_drift() {
    let fixture = Fixture::new();
    let target = fixture.repo.join(".cursor");
    let absent = verify::report(&fixture.source, &target, "grok-build").unwrap();
    assert!(absent.detail("grok-build").contains("no native grok-build"));

    fixture.install("grok-build", install::Components::Full);
    let clean = verify::report(&fixture.source, &target, "grok-build").unwrap();
    assert_eq!(clean.outcome(), "pass", "{:?}", clean.errors);
    assert!(clean.detail("grok-build").starts_with("2 skill packages"));

    let alpha = target.join("skills/alpha");
    file(&alpha.join("references/extra.md"), "extra");
    symlink("SKILL.md", alpha.join("link")).unwrap();
    fs::set_permissions(alpha.join("SKILL.md"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(target.join("skills/beta/SKILL.md")).unwrap();
    fs::remove_file(target.join("agents/mr-verifier.md")).unwrap();
    fs::set_permissions(target.join("hooks.json"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(target.join("rules/machineroom.mdc")).unwrap();
    fs::create_dir(target.join("rules/machineroom.mdc")).unwrap();
    let drift = verify::report(&fixture.source, &target, "grok-build").unwrap();
    let detail = drift.detail("grok-build");
    for expected in [
        "alpha: unexpected file references/extra.md",
        "alpha: unexpected non-regular entry link",
        "alpha: SKILL.md mode 600 != 644",
        "beta: missing SKILL.md",
        "agents/mr-verifier.md: missing",
        "hooks.json: mode 600 != 644",
        "rules/machineroom.mdc: not a regular file",
    ] {
        assert!(detail.contains(expected), "{expected}: {detail}");
    }
}

#[test]
fn verification_rejects_a_rewritten_manifest() {
    let fixture = Fixture::new();
    fixture.install("grok-build", install::Components::Full);
    let target = fixture.repo.join(".cursor");
    file(
        &target.join(install::MANIFEST),
        &json!({
            "schema_version": 1, "harness": "codex", "components": "full",
            "skills": [{"name": "alpha", "digest": "0"}, {"name": "ghost", "digest": "0"}],
            "files": [{"path": "../x"}, {}]
        })
        .to_string(),
    );
    file(
        &target.join("skills/alpha").join(install::SKILL_MANIFEST),
        r#"{"schema_version":9,"name":"x","version":"0","digest":"0","files":[{},{"path":"a"}]}"#,
    );
    let detail = verify::report(&fixture.source, &target, "grok-build")
        .unwrap()
        .detail("grok-build");
    for expected in [
        "unsupported install manifest schema_version",
        "manifest harness codex != grok-build",
        "alpha: manifest digest differs from catalog",
        "alpha: unsupported skill manifest",
        "alpha: skill manifest name mismatch",
        "alpha: version 0 != expected 1.0.0",
        "alpha: invalid skill file entry",
        "alpha: a has no digest",
        "alpha: package differs from the catalog",
        "beta: missing from install manifest",
        "ghost: orphan skill registered in manifest",
        "unsafe component path ../x",
        "invalid component entry",
        "full component manifest is incomplete: hooks.json",
    ] {
        assert!(detail.contains(expected), "{expected}: {detail}");
    }
    file(
        &target.join("skills/alpha").join(install::SKILL_MANIFEST),
        "{}",
    );
    let detail = verify::report(&fixture.source, &target, "grok-build")
        .unwrap()
        .detail("grok-build");
    assert!(detail.contains("alpha: skill manifest has no files"));
}

#[test]
fn layout_resolves_every_scope() {
    let home = Path::new("/home/someone");
    let repo = Path::new("/work/repo");
    for (harness, project, user) in [
        ("grok-build", ".cursor", ".cursor"),
        ("codex", ".agents", ".agents"),
        ("opencode", ".opencode", ".config/opencode"),
        ("claude-code", ".claude", ".claude"),
    ] {
        assert_eq!(
            layout::target(harness, repo, false, None).unwrap(),
            repo.join(project)
        );
        assert_eq!(
            layout::target(harness, repo, true, Some(home)).unwrap(),
            home.join(user)
        );
        assert_eq!(layout::expand(harness).unwrap()[0].harness, harness);
        let legacy = layout::legacy_target(harness, repo, false, None).unwrap();
        assert_eq!(legacy.is_some(), harness == "codex");
    }
    assert_eq!(
        layout::expand("all").unwrap().len(),
        layout::HARNESSES.len()
    );
    assert!(layout::expand("cursor").is_err());
    assert_eq!(
        layout::legacy_target("codex", repo, true, Some(home)).unwrap(),
        Some(home.join(".codex"))
    );
}
