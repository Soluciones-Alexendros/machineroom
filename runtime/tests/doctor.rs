//! Unified doctor contract: healthy install, broken install and frozen JSON schema.
use machineroom_runtime::doctor::{self, Options};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn checkout(root: &Path, version: &str) {
    file(
        &root.join("package.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join(".cursor-plugin/plugin.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join("scripts/lib/link-skills.sh"),
        &format!("VERSION=\"{version}\"\n"),
    );
    for (name, skill_version) in [("alpha", "1.0.0"), ("beta", "2.0.0")] {
        file(
            &root.join(format!("skills/{name}/SKILL.md")),
            &format!("---\nname: {name}\nmetadata:\n  version: \"{skill_version}\"\n---\n"),
        );
    }
}

fn link_skills(source: &Path, target: &Path, directory: &str) {
    let destination = target.join(directory);
    fs::create_dir_all(&destination).unwrap();
    for name in ["alpha", "beta"] {
        symlink(source.join("skills").join(name), destination.join(name)).unwrap();
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "mr-doctor-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("home")).unwrap();
        Self(path)
    }

    fn source(&self) -> PathBuf {
        self.0.join("source")
    }

    fn target(&self) -> PathBuf {
        self.0.join("project")
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn healthy(&self) {
        checkout(&self.source(), "1.2.3");
        fs::create_dir_all(self.target()).unwrap();
        for directory in [".cursor/skills", ".opencode/skills", ".codex/skills"] {
            link_skills(&self.source(), &self.target(), directory);
        }
    }

    fn options(&self) -> Options {
        Options {
            harness: "all".into(),
            target: self.target(),
            source: Some(self.source()),
            home: Some(self.home()),
            config_home: Some(self.home().join(".config")),
            ..Options::default()
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checks(report: &Value) -> Vec<&Value> {
    report["checks"].as_array().unwrap().iter().collect()
}

fn by_id<'a>(report: &'a Value, id: &str) -> &'a Value {
    checks(report)
        .into_iter()
        .find(|check| check["id"] == id)
        .unwrap_or_else(|| panic!("missing check {id} in {report}"))
}

#[test]
fn healthy_install_passes_and_freezes_the_report_schema() {
    let scratch = Scratch::new();
    scratch.healthy();
    let (report, code) = doctor::report(&scratch.options()).unwrap();
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["outcome"], "pass");
    assert_eq!(report["schema_version"], 1);

    let keys: Vec<_> = report.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys,
        vec![
            "schema_version",
            "harness",
            "harness_version",
            "package_version",
            "source",
            "ref",
            "target",
            "components",
            "checks",
            "capabilities",
            "digest",
            "skill_catalog",
            "config",
            "outcome",
            "reasons",
        ]
    );
    assert!(report["harness"].is_string());
    assert!(report["package_version"].is_string());
    assert!(report["source"].is_string());
    assert!(report["ref"].is_string());
    assert!(report["target"].is_string());
    assert!(report["components"].is_array());
    assert!(report["capabilities"].is_object());
    assert!(report["reasons"].is_array());
    assert!(report["digest"].is_object());
    assert!(report["skill_catalog"].is_object());
    assert!(report["config"].is_object());

    for check in checks(&report) {
        let keys: Vec<_> = check.as_object().unwrap().keys().cloned().collect();
        let mut expected = vec![
            "id", "level", "outcome", "detail", "required", "severity", "title", "why", "doc",
        ];
        if check.get("fix").is_some() {
            expected.push("fix");
        }
        assert_eq!(keys, expected);
        for key in [
            "id", "level", "outcome", "detail", "severity", "title", "why", "doc",
        ] {
            assert!(check[key].is_string(), "{key} must be a string: {check}");
        }
        assert!(check["required"].is_boolean());
        let outcome = check["outcome"].as_str().unwrap();
        let required = check["required"].as_bool().unwrap();
        match check["severity"].as_str().unwrap() {
            "info" => assert!(matches!(outcome, "pass" | "not_applicable"), "{check}"),
            "error" => assert!(required && matches!(outcome, "fail" | "blocked" | "not_run")),
            "warning" => assert!(!required && matches!(outcome, "fail" | "blocked" | "not_run")),
            other => panic!("unknown severity {other}"),
        }
        if outcome == "not_applicable" {
            assert!(!required, "not_applicable checks are not required: {check}");
        }
    }

    let digest = &report["digest"];
    assert_eq!(digest["scope"], "checkout");
    assert_eq!(digest["verified"], false);
    assert!(digest["value"].is_null());
    let catalog = &report["skill_catalog"];
    assert_eq!(catalog["count"], 2);
    assert_eq!(catalog["registry"]["present"], false);
    assert_eq!(catalog["skills"][0]["name"], "alpha");
    assert_eq!(catalog["skills"][0]["version"], "1.0.0");
    assert_eq!(report["config"]["present"], false);
    assert_eq!(report["config"]["unchanged"], true);
    assert_eq!(by_id(&report, "skill-catalog")["outcome"], "pass");
    assert_eq!(
        by_id(&report, "runtime-digest")["outcome"],
        "not_applicable"
    );
    assert_eq!(by_id(&report, "user-config")["outcome"], "pass");
}

#[test]
fn foreign_skills_directory_without_catalog_ids_is_not_an_install() {
    let scratch = Scratch::new();
    scratch.healthy();
    let skills = scratch.target().join(".cursor/skills");
    fs::remove_dir_all(&skills).unwrap();
    fs::create_dir_all(skills.join("someone-elses-skill")).unwrap();
    let (report, _) = doctor::report(&scratch.options()).unwrap();
    let link = by_id(&report, "grok-build-skill-links");
    assert_eq!(link["outcome"], "not_applicable", "{link}");
}

#[test]
fn broken_install_lists_every_deviation() {
    let scratch = Scratch::new();
    scratch.healthy();
    fs::remove_file(scratch.target().join(".cursor/skills/alpha")).unwrap();
    let (report, code) = doctor::report(&scratch.options()).unwrap();
    assert_eq!(code, 1, "{report}");
    assert_eq!(report["outcome"], "fail");
    let link = by_id(&report, "grok-build-skill-links");
    assert_eq!(link["outcome"], "fail");
    assert_eq!(link["severity"], "error");
    assert!(
        report["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("grok-build-skill-links"))
    );
}

#[test]
fn corrupt_digest_fails_and_names_the_deviation() {
    let scratch = Scratch::new();
    scratch.healthy();
    file(
        &scratch.source().join(".runtime-manifest.json"),
        &json!({
            "schema_version": 1, "version": "1.2.3",
            "digest": "0000000000000000000000000000000000000000000000000000000000000000",
            "origin": "test"
        })
        .to_string(),
    );
    let (report, code) = doctor::report(&scratch.options()).unwrap();
    assert_eq!(code, 1, "{report}");
    assert_eq!(report["outcome"], "fail");
    let digest = by_id(&report, "runtime-digest");
    assert_eq!(digest["outcome"], "fail");
    assert_eq!(digest["severity"], "error");
    assert!(digest["detail"].as_str().unwrap().contains("expected="));
    assert_eq!(report["digest"]["scope"], "runtime");
    assert_eq!(report["digest"]["verified"], false);
    assert!(
        report["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("runtime-digest"))
    );
}

#[test]
fn opencode_checks_are_registered_including_native_discovery() {
    let scratch = Scratch::new();
    scratch.healthy();
    let (report, _) = doctor::report(&scratch.options()).unwrap();
    assert_eq!(by_id(&report, "opencode-skill-links")["outcome"], "pass");
    assert_eq!(
        by_id(&report, "opencode-source-collision")["outcome"],
        "pass"
    );
    let mut options = scratch.options();
    options.harness = "opencode".into();
    options.native = true;
    let (report, _) = doctor::report(&options).unwrap();
    let native = by_id(&report, "opencode-native-discovery");
    assert_eq!(native["level"], "B");
}

#[test]
fn cursor_diagnostics_reuse_the_grok_layout_without_being_an_install_target() {
    let scratch = Scratch::new();
    scratch.healthy();
    let mut options = scratch.options();
    options.harness = "cursor".into();
    let (report, _) = doctor::report(&options).unwrap();
    let static_install = by_id(&report, "cursor-static-install");
    assert_eq!(static_install["level"], "A");
    assert_eq!(static_install["outcome"], "fail");
    assert!(
        static_install["detail"]
            .as_str()
            .unwrap()
            .contains("rules/machineroom.mdc missing")
    );
    assert_eq!(report["capabilities"]["A"], "fail");
    assert!(
        !checks(&report)
            .iter()
            .any(|check| check["id"].as_str().unwrap().starts_with("grok-build-"))
    );
}

#[test]
fn native_package_manifest_is_the_doctor_gate_and_tampering_fails() {
    let scratch = Scratch::new();
    checkout(&scratch.source(), "1.2.3");
    fs::create_dir_all(scratch.target()).unwrap();
    let report = machineroom_runtime::harness::install::install(
        &machineroom_runtime::harness::install::Request {
            harness: "codex".into(),
            source: scratch.source(),
            repo: scratch.target(),
            user: false,
            home: Some(scratch.home()),
            components: machineroom_runtime::harness::install::Components::Skills,
            dry_run: false,
        },
    )
    .unwrap();
    assert_eq!(report["status"], "ok");
    assert!(
        scratch
            .target()
            .join(".agents/.machineroom-install.json")
            .is_file()
    );
    let mut options = scratch.options();
    options.harness = "codex".into();
    let (report, code) = doctor::report(&options).unwrap();
    assert_eq!(code, 0, "{report}");
    assert_eq!(by_id(&report, "codex-skill-links")["outcome"], "pass");

    file(
        &scratch.target().join(".agents/skills/alpha/SKILL.md"),
        "tampered\n",
    );
    let (report, code) = doctor::report(&options).unwrap();
    assert_eq!(code, 1, "{report}");
    assert_eq!(by_id(&report, "codex-skill-links")["outcome"], "fail");
    assert!(
        report["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("alpha"))
    );
}

#[test]
fn native_doctor_cli_exit_codes_follow_the_report() {
    let scratch = Scratch::new();
    scratch.healthy();
    let run = |options: &Options| {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .env_remove("MR_CORE")
            .env_remove("XDG_CONFIG_HOME")
            .args(["doctor", "--harness", "all", "--json", "--target"])
            .arg(&options.target)
            .arg("--source")
            .arg(options.source.as_ref().unwrap())
            .arg("--home")
            .arg(options.home.as_ref().unwrap())
            .output()
            .unwrap()
    };
    let healthy = run(&scratch.options());
    assert_eq!(healthy.status.code(), Some(0), "{healthy:?}");
    let report: Value = serde_json::from_slice(&healthy.stdout).unwrap();
    assert_eq!(report["outcome"], "pass");

    fs::remove_file(scratch.target().join(".codex/skills/beta")).unwrap();
    let broken = run(&scratch.options());
    assert_eq!(broken.status.code(), Some(1), "{broken:?}");
    let report: Value = serde_json::from_slice(&broken.stdout).unwrap();
    assert_eq!(by_id(&report, "codex-skill-links")["outcome"], "fail");

    let invalid = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env_remove("MR_CORE")
        .env_remove("XDG_CONFIG_HOME")
        .args(["doctor", "--json", "--target"])
        .arg(scratch.0.join("missing"))
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2), "{invalid:?}");
    assert!(
        String::from_utf8_lossy(&invalid.stderr)
            .starts_with("ERROR: target/source is not a directory:")
    );
}

fn detail(check: &Value) -> &str {
    check["detail"].as_str().unwrap()
}

/// One check of a fresh diagnosis, as `(outcome, severity, detail)`.
fn outcome(options: &Options, id: &str) -> (String, String, String) {
    let (report, _) = doctor::report(options).unwrap();
    let check = by_id(&report, id);
    let text = |key: &str| check[key].as_str().unwrap().to_owned();
    (text("outcome"), text("severity"), text("detail"))
}

#[track_caller]
fn expect(options: &Options, id: &str, expected: (&str, &str), needle: &str) {
    let (state, severity, message) = outcome(options, id);
    assert_eq!((state.as_str(), severity.as_str()), expected, "{message}");
    assert!(message.contains(needle), "{message:?} lacks {needle:?}");
}

const GREEN: (&str, &str) = ("pass", "info");
const AMBER: (&str, &str) = ("fail", "warning");
const RED: (&str, &str) = ("fail", "error");
const ABSENT: (&str, &str) = ("not_applicable", "info");

#[test]
fn versions_must_agree_between_package_plugin_and_expectation() {
    let scratch = Scratch::new();
    scratch.healthy();
    let mut options = scratch.options();
    expect(&options, "package-version", GREEN, "package=1.2.3");
    options.expected_version = Some("9.9.9".into());
    expect(&options, "package-version", RED, "expected=9.9.9");
    expect(&options, "cursor-plugin-version", RED, "expected=9.9.9");
    options.expected_version = None;
    fs::remove_file(scratch.source().join(".cursor-plugin/plugin.json")).unwrap();
    expect(
        &options,
        "cursor-plugin-version",
        RED,
        "cursor-plugin=missing",
    );
    fs::remove_file(scratch.source().join("package.json")).unwrap();
    expect(
        &options,
        "package-version",
        RED,
        "package=missing expected=unknown",
    );
}

#[test]
fn handoffs_must_resolve_to_catalog_skills() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    expect(&options, "handoffs", ABSENT, "no project.yaml");
    let canon = scratch.source().join("config/project.yaml");
    for (text, state, needle) in [
        ("name: x\n", GREEN, "0 handoffs resolve"),
        ("handoffs: [alpha]\n", RED, "not a mapping"),
        ("handoffs: {define: [\n", RED, "cannot read project.yaml"),
        (
            "handoffs: {define: alpha, validate: gone}\n",
            RED,
            "stale: validate=gone",
        ),
        (
            "handoffs: {define: alpha, invented: beta}\n",
            GREEN,
            "2 handoffs resolve; unknown keys: invented",
        ),
    ] {
        file(&canon, text);
        expect(&options, "handoffs", state, needle);
    }
    // The product file wins over the canon one.
    file(
        &scratch.source().join(".machineroom/project.yaml"),
        "handoffs: {define: missing}\n",
    );
    expect(&options, "handoffs", RED, "stale: define=missing");
}

#[test]
fn home_runtime_is_compared_with_the_checkout() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let runtime = scratch.home().join(".machineroom");
    expect(&options, "runtime-version", ABSENT, "no home runtime");
    expect(&options, "legacy-runtime-home", ABSENT, "no home runtime");

    fs::create_dir_all(&runtime).unwrap();
    expect(&options, "runtime-version", RED, "missing version");
    expect(&options, "legacy-runtime-home", GREEN, "runtime at");
    let manifest = |version: &str| {
        file(
            &runtime.join(".runtime-manifest.json"),
            &json!({"schema_version": 1, "version": version}).to_string(),
        );
    };
    manifest("1.0.0");
    expect(
        &options,
        "runtime-version",
        RED,
        "runtime 1.0.0 ≠ checkout 1.2.3",
    );
    expect(&options, "runtime-payload", RED, "missing skills (+");
    manifest("1.2.3");
    expect(
        &options,
        "runtime-version",
        GREEN,
        "runtime=1.2.3 checkout=1.2.3",
    );

    for directory in [
        "skills",
        ".cursor/agents",
        ".cursor/hooks",
        ".cursor/rules",
        "rendered",
    ] {
        fs::create_dir_all(runtime.join(directory)).unwrap();
    }
    for name in [
        "package.json",
        ".cursor/hooks.json",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
    ] {
        file(&runtime.join(name), "{}");
    }
    expect(
        &options,
        "runtime-payload",
        RED,
        "missing tools/structured_failure.py",
    );
    file(&runtime.join("tools/structured_failure.py"), "");
    expect(
        &options,
        "runtime-payload",
        GREEN,
        "payload complete (checkout set",
    );
    // A runtime of another version only owes the stable part of the payload.
    fs::remove_file(runtime.join("tools/structured_failure.py")).unwrap();
    manifest("1.0.0");
    expect(
        &options,
        "runtime-payload",
        GREEN,
        "payload complete (stable set",
    );

    let legacy = scratch.home().join(concat!(".auto", "workspace"));
    fs::create_dir(&legacy).unwrap();
    expect(&options, "legacy-runtime-home", RED, "two runtimes present");
    fs::remove_dir_all(&runtime).unwrap();
    expect(&options, "legacy-runtime-home", RED, "legacy runtime at");

    fs::remove_file(scratch.source().join("package.json")).unwrap();
    fs::create_dir_all(&runtime).unwrap();
    manifest("1.0.0");
    expect(
        &options,
        "runtime-version",
        RED,
        "checkout package.json version missing",
    );
}

#[test]
fn runtime_digest_covers_the_home_runtime_and_damaged_manifests() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let manifest = scratch.home().join(".machineroom/.runtime-manifest.json");
    for (text, needle) in [
        ("{", "cannot read runtime manifest"),
        (r#"{"schema_version": 2}"#, "unsupported runtime manifest"),
        (
            r#"{"schema_version": 1, "version": "1.2.3"}"#,
            "missing its digest",
        ),
        (
            r#"{"schema_version": 1, "digest": "00"}"#,
            "version=missing",
        ),
    ] {
        file(&manifest, text);
        expect(&options, "runtime-digest", RED, needle);
    }
    let (report, _) = doctor::report(&options).unwrap();
    assert_eq!(report["digest"]["scope"], "home-runtime");
    // A payload entry that cannot be hashed (here a socket-like special link).
    symlink("nowhere", scratch.home().join(".machineroom/dangling")).unwrap();
    expect(&options, "runtime-digest", RED, "cannot hash runtime");
}

#[test]
fn legacy_links_report_each_kind_of_damage() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let id = "opencode-skill-links";
    let link = scratch.target().join(".opencode/skills/alpha");
    let relink = |target: PathBuf| {
        let _ = fs::remove_file(&link);
        symlink(target, &link).unwrap();
    };
    expect(&options, id, GREEN, "2 links resolve to catalog");
    relink(PathBuf::from("../../../source/skills/alpha"));
    expect(&options, id, GREEN, "(1 relative)");
    relink(scratch.0.join("gone"));
    expect(&options, id, RED, "broken target");
    relink(scratch.source().join("skills/beta"));
    expect(&options, id, RED, "wrong or broken target");
    // A link into the installed runtime is as good as one into the checkout.
    let installed = scratch.home().join(".machineroom/skills/alpha");
    fs::create_dir_all(&installed).unwrap();
    relink(installed);
    expect(&options, id, GREEN, "2 links resolve");
    fs::remove_file(&link).unwrap();
    fs::create_dir(&link).unwrap();
    expect(&options, id, RED, "not a symlink");

    fs::remove_dir_all(scratch.source().join("skills")).unwrap();
    expect(&options, id, RED, "catalog is missing or empty");
    expect(&options, "skill-catalog", RED, "missing or empty");
}

#[test]
fn codex_reads_its_old_directory_but_never_both() {
    let scratch = Scratch::new();
    scratch.healthy();
    let mut options = scratch.options();
    options.harness = "codex".into();
    let id = "codex-skill-links";
    expect(&options, id, GREEN, "2 links resolve");
    link_skills(&scratch.source(), &scratch.target(), ".agents/skills");
    expect(&options, id, RED, "duplicate Codex skill ids: alpha, beta");
    fs::remove_dir_all(scratch.target().join(".codex")).unwrap();
    expect(&options, id, GREEN, "2 links resolve");
    fs::remove_dir_all(scratch.target().join(".agents")).unwrap();
    // A native manifest left in the old directory is still diagnosed there.
    file(
        &scratch.target().join(".codex/.machineroom-install.json"),
        "{",
    );
    let (state, _, _) = outcome(&options, id);
    assert_eq!(state, "fail");
}

#[test]
fn claude_code_without_a_manifest_is_not_a_native_install() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let id = "claude-code-skill-links";
    expect(&options, id, ABSENT, "not installed");
    fs::create_dir(scratch.target().join(".claude")).unwrap();
    expect(&options, id, RED, "no native claude-code install manifest");
}

#[test]
fn config_only_opencode_needs_the_claude_catalog_and_its_mcp_server() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let target = scratch.target();
    let manifest = |root: &str, value: Value| {
        file(
            &target.join(root).join(".machineroom-install.json"),
            &value.to_string(),
        );
    };
    manifest(
        ".opencode",
        json!({"components": "config", "source_root": scratch.source()}),
    );
    let single = "opencode-single-catalog";
    expect(&options, single, RED, "no claude-code catalog is installed");
    manifest(".claude", json!({}));
    expect(&options, single, RED, "misses: alpha, beta");
    link_skills(&scratch.source(), &target, ".claude/skills");
    expect(&options, single, GREEN, "discovers 2 skills");

    let config = target.join("opencode.json");
    let server = json!({
        "type": "local",
        "command": [scratch.source().join("bin/mr-mcp"), "--repo", "."]
    });
    // The operator may keep its own config: a missing entry only warns.
    expect(&options, "opencode-mcp", AMBER, "missing from");
    file(&config, "{}");
    expect(&options, "opencode-mcp", AMBER, "missing from");
    let mut other = server.clone();
    other["command"][0] = json!("/elsewhere/mr-mcp");
    file(
        &config,
        &json!({"mcp": {"servers": {"machineroom": other}}}).to_string(),
    );
    expect(&options, "opencode-mcp", RED, "does not point at");
    file(
        &config,
        &format!("// mine\n{{\"mcp\": {{\"servers\": {{\"machineroom\": {server},}}}}}}"),
    );
    expect(
        &options,
        "opencode-mcp",
        GREEN,
        "mcp.servers.machineroom in",
    );

    // The same catalog in a second root of one client costs tokens twice.
    expect(
        &options,
        "discovery-duplicates",
        AMBER,
        "opencode loads 2 skills",
    );
    fs::remove_dir_all(target.join(".opencode/skills")).unwrap();
    symlink(".claude", target.join(".grok")).unwrap();
    expect(&options, "discovery-duplicates", GREEN, "once");
}

#[test]
fn opencode_sources_cannot_repeat_the_catalog() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let id = "opencode-source-collision";
    let config = scratch.home().join(".config/opencode/opencode.jsonc");
    file(
        &config,
        "{ /* skills\n */ \"skills\": [\"C:\\\\x\", \"~/none\",], }",
    );
    expect(&options, id, GREEN, "no duplicate");
    link_skills(&scratch.source(), &scratch.home(), "extra");
    file(&config, "{\"skills\": [\"~/extra\"]}");
    expect(&options, id, RED, "~/extra: alpha, beta");
    file(&config, "{\"skills\": [\".opencode/skills\"]}");
    expect(&options, id, RED, ".opencode/skills: alpha, beta");
    file(&config, "{");
    expect(&options, id, RED, "cannot parse");
    link_skills(&scratch.source(), &scratch.target(), ".agents/skills");
    expect(
        &options,
        id,
        RED,
        "in .opencode/skills and .agents/skills: alpha, beta",
    );
}

#[test]
fn full_components_validate_every_recorded_link() {
    let scratch = Scratch::new();
    scratch.healthy();
    let mut options = scratch.options();
    options.harness = "grok-build".into();
    options.full = true;
    let id = "cursor-full-components";
    let cursor = scratch.target().join(".cursor");
    let manifest = |scope: &str, source: PathBuf, resources: Value| {
        file(
            &cursor.join(".machineroom-full-manifest.json"),
            &json!({"scope": scope, "source_root": source, "resources": resources}).to_string(),
        );
    };
    let component = |name: &str| {
        let real = scratch.source().join(".cursor").join(name);
        file(&real, "x");
        real
    };
    let link = |name: &str, target: &Path| {
        let path = cursor.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let _ = fs::remove_file(&path);
        symlink(target, path).unwrap();
    };
    let source = scratch.source();
    expect(&options, id, RED, "manifest missing or invalid");
    for resources in [json!([7]), json!(["../escape"]), json!(["/etc/hosts"])] {
        manifest("project", source.clone(), resources);
        expect(&options, id, RED, "manifest missing or invalid");
    }
    manifest(
        "project",
        source.clone(),
        json!([{"path": "gen.md", "kind": "generated"}]),
    );
    expect(&options, id, RED, "invalid generated component: gen.md");
    file(&cursor.join("gen.md"), "x");
    expect(&options, id, RED, "manifest is incomplete");

    let names = [
        "agents/mr-verifier.md",
        "hooks.json",
        "rules/machineroom.mdc",
    ];
    manifest("project", source.clone(), json!(names));
    expect(
        &options,
        id,
        RED,
        "invalid full component: agents/mr-verifier.md",
    );
    link(names[0], &scratch.0.join("gone"));
    expect(
        &options,
        id,
        RED,
        "invalid full component: agents/mr-verifier.md",
    );
    for name in names {
        link(name, &component(name));
    }
    expect(
        &options,
        id,
        GREEN,
        "3 full components verified (project scope)",
    );
    let (report, code) = doctor::report(&options).unwrap();
    assert_eq!(code, 0, "{report}");
    let trust = by_id(&report, "grok-tui-project-trust");
    assert_eq!(trust["outcome"], "not_applicable");
    let relative = Path::new("../../source/.cursor/hooks.json");
    link("hooks.json", relative);
    expect(
        &options,
        id,
        RED,
        "project link must be absolute: hooks.json",
    );

    manifest("user", source.clone(), json!(["hooks.json", names[0]]));
    expect(
        &options,
        id,
        RED,
        "user link must be relative: agents/mr-verifier.md",
    );
    link(
        names[0],
        Path::new("../../../source/.cursor/agents/mr-verifier.md"),
    );
    expect(
        &options,
        id,
        GREEN,
        "2 full components verified (user scope)",
    );
    manifest("user", scratch.home(), json!(["hooks.json", names[0]]));
    expect(&options, id, RED, "user link escapes runtime: hooks.json");

    file(&cursor.join(".machineroom-install.json"), "{}");
    let (state, _, _) = outcome(&options, id);
    assert_eq!(state, "fail");
}

#[test]
fn skill_versions_and_registry_must_match() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let registry = scratch.source().join("skills/registry.yaml");
    let id = "skills-registry";
    expect(&options, id, ABSENT, "no ");
    for (text, state, needle) in [
        (
            "schema_version: 1\nalpha: {version: 1.0.0}\nbeta: 2.0.0\n",
            GREEN,
            "registry matches 2 skills",
        ),
        (
            "skills:\n  - {name: alpha, version: 1.0.0}\n  - {id: beta, version: 2.0.0}\n",
            GREEN,
            "registry matches 2 skills",
        ),
        (
            "skills: {alpha: 1.0.1, ghost: 1.0.0}\n",
            RED,
            "alpha: catalog 1.0.0 ≠ registry 1.0.1, beta: missing from registry, ghost: registry entry has no SKILL.md",
        ),
        ("skills: 3\n", RED, "alpha: missing from registry"),
        ("skills: [\n", RED, "cannot parse registry"),
    ] {
        file(&registry, text);
        expect(&options, id, state, needle);
    }
    for text in [
        "no frontmatter\n",
        "---\nname: beta\n",
        "---\nname: beta\n---\n",
    ] {
        file(&scratch.source().join("skills/beta/SKILL.md"), text);
        expect(
            &options,
            "skill-catalog",
            RED,
            "missing metadata.version: beta",
        );
    }
    file(
        &scratch.source().join("skills/beta/SKILL.md"),
        "---\nmetadata: {version: 2.5}\n---\n",
    );
    expect(&options, "skill-catalog", GREEN, "2 skills declare");
}

#[test]
fn unknown_harness_is_an_error_in_the_library_and_the_cli() {
    let scratch = Scratch::new();
    scratch.healthy();
    let mut options = scratch.options();
    options.harness = "vim".into();
    let error = doctor::report(&options).unwrap_err().to_string();
    assert_eq!(error, "unsupported harness 'vim'");
    let text = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["doctor", "--harness", "opencode", "--target"])
        .arg(scratch.target())
        .arg("--source")
        .arg(scratch.source())
        .arg("--home")
        .arg(scratch.home())
        .args(["--expected-version", "9.9.9"])
        .output()
        .unwrap();
    assert_eq!(text.status.code(), Some(1), "{text:?}");
    let stdout = String::from_utf8(text.stdout).unwrap();
    assert!(
        stdout.starts_with("opencode: fail\npackage-version: "),
        "{stdout}"
    );
}

#[test]
fn every_check_explains_itself_with_a_specific_title() {
    let scratch = Scratch::new();
    scratch.healthy();
    for harness in ["all", "cursor"] {
        let mut options = scratch.options();
        options.harness = harness.into();
        options.full = true;
        let (report, _) = doctor::report(&options).unwrap();
        for check in checks(&report) {
            assert_ne!(check["title"], "Comprobación", "no guide for {check}");
            assert!(!detail(check).is_empty(), "{check}");
        }
    }
}

#[test]
fn surface_manifests_guard_their_files_and_foreign_settings() {
    let scratch = Scratch::new();
    scratch.healthy();
    let options = scratch.options();
    let grok = scratch.target().join(".grok");
    let manifest = grok.join(".machineroom-surface.json");
    let sha =
        |text: &str| machineroom_runtime::surface::foreign_digest(text, "mcpServers.machineroom");
    expect(&options, "surface-digest", ABSENT, "no surface manifest");
    expect(&options, "surface-settings", ABSENT, "no surface settings");

    file(&manifest, "{");
    expect(&options, "surface-digest", RED, "unreadable");
    expect(&options, "surface-settings", RED, "unreadable");

    let write = |files: Value, settings: Value| {
        file(
            &manifest,
            &json!({"surface": "grok-tui", "files": files, "settings": settings}).to_string(),
        );
    };
    write(json!([{}]), json!([{}]));
    expect(&options, "surface-digest", RED, "file path missing");
    expect(&options, "surface-settings", RED, "settings path missing");

    let entry = json!({"path": "rules/x.md", "sha256": "0"});
    let record = |owned: &str, foreign: &str| json!([{"path": ".mcp.json", "owned": owned, "foreign_sha256": foreign}]);
    write(json!([entry]), record("mcpServers.machineroom", "0"));
    expect(&options, "surface-digest", RED, "missing surface file");
    expect(
        &options,
        "surface-settings",
        RED,
        "missing settings file: .mcp.json",
    );

    file(&grok.join("rules/x.md"), "rule");
    expect(&options, "surface-digest", RED, "digest drift");
    let settings = scratch.target().join(".mcp.json");
    file(&settings, "{}");
    expect(
        &options,
        "surface-settings",
        RED,
        "owned settings key missing in .mcp.json",
    );
    let text = r#"{"theme": 1, "mcpServers": {"machineroom": {}}}"#;
    file(&settings, text);
    expect(
        &options,
        "surface-settings",
        RED,
        "overwritten or drifted: .mcp.json",
    );
    write(json!([]), record("invented", "0"));
    expect(
        &options,
        "surface-settings",
        RED,
        "owned settings key missing",
    );

    let good = machineroom_runtime::surface::digest_file(&grok.join("rules/x.md")).unwrap();
    write(
        json!([{"path": "rules/x.md", "sha256": good}]),
        record("mcpServers.machineroom", &sha(text).unwrap()),
    );
    expect(&options, "surface-digest", GREEN, "1 surface files match");
    expect(
        &options,
        "surface-settings",
        GREEN,
        "1 settings merges keep",
    );
    file(&settings, "\"machineroom\"");
    expect(&options, "surface-settings", RED, "must be a JSON object");
}

#[test]
fn a_client_that_finds_a_component_twice_is_reported() {
    let scratch = Scratch::new();
    checkout(&scratch.source(), "1.2.3");
    fs::create_dir_all(scratch.target()).unwrap();
    let options = scratch.options();
    let id = "surface-duplicates";
    let target = scratch.target();
    expect(&options, id, ABSENT, "no client discovery root");
    for root in [".agents", ".codex"] {
        fs::create_dir(target.join(root)).unwrap();
    }
    expect(&options, id, GREEN, "every component once");
    // Ids come from the frontmatter, not from the directory.
    for (path, name) in [
        (".agents/skills/one", "same"),
        (".codex/skills/two", "same"),
    ] {
        file(
            &target.join(path).join("SKILL.md"),
            &format!("---\nname: \"{name}\"\n---\n"),
        );
    }
    expect(
        &options,
        id,
        AMBER,
        "codex discovers duplicate skill ids: same",
    );
    fs::remove_dir_all(target.join(".codex/skills")).unwrap();
    for (name, kind) in [("agents/a.md", "agent"), ("rules/r.rules", "rule")] {
        for root in [".agents", ".codex"] {
            file(&target.join(root).join(name), "x");
        }
        expect(&options, id, AMBER, &format!("duplicate {kind} ids"));
        fs::remove_file(target.join(".codex").join(name)).unwrap();
    }
    file(
        &target.join(".agents/hooks.json"),
        r#"{"hooks": {"Stop": []}}"#,
    );
    file(&target.join(".codex/hooks.json"), r#"{"Stop": []}"#);
    expect(&options, id, AMBER, "duplicate hook ids: Stop");
    // With surfaces installed by MachineRoom the same finding blocks.
    file(
        &target.join(".agents/.machineroom-surface.json"),
        r#"{"surface": "codex"}"#,
    );
    expect(&options, id, RED, "duplicate hook ids: Stop");
    file(&target.join(".codex/hooks.json"), "{");
    expect(&options, id, GREEN, "every component once");
}

#[test]
fn sandbox_and_fast_doctors_report_without_touching_the_project() {
    let scratch = Scratch::new();
    let mr = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .arg("doctor")
            .args(args)
            .current_dir(scratch.home())
            .output()
            .unwrap()
    };
    // The verdict depends on the host; its shape and exit code do not.
    let sandbox = mr(&["--sandbox", "--json"]);
    let report: Value = serde_json::from_slice(&sandbox.stdout).unwrap();
    let names: Vec<_> = report["checks"].as_object().unwrap().keys().collect();
    assert_eq!(names, ["landlock", "namespaces", "cgroup"]);
    let pass = report["checks"]
        .as_object()
        .unwrap()
        .values()
        .all(|check| check["outcome"] == "pass");
    assert_eq!(report["outcome"], if pass { "pass" } else { "blocked" });
    assert_eq!(sandbox.status.code(), Some(if pass { 0 } else { 3 }));
    assert_eq!(mr(&["--sandbox", "--native"]).status.code(), Some(2));

    let runtime = scratch.0.join("runtime");
    file(&runtime.join("package.json"), "{}");
    file(
        &runtime.join(".runtime-manifest.json"),
        r#"{"schema_version": 1, "digest": "0"}"#,
    );
    let mut options = scratch.options();
    options.target = runtime.clone();
    options.source = Some(runtime.clone());
    let digest = doctor::report(&options).unwrap().0["digest"]["value"].clone();
    let path = runtime.to_str().unwrap().to_owned();
    for (manifest, code, needle) in [
        (
            json!({"schema_version": 2}),
            1,
            "unsupported runtime manifest",
        ),
        (
            json!({"schema_version": 1, "digest": "0"}),
            1,
            "package.json",
        ),
        (
            json!({"schema_version": 1, "digest": digest, "version": "1.2.3"}),
            0,
            "\"outcome\":\"pass\"",
        ),
    ] {
        file(
            &runtime.join(".runtime-manifest.json"),
            &manifest.to_string(),
        );
        let fast = mr(&["--fast", "--runtime", &path]);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&fast.stdout),
            String::from_utf8_lossy(&fast.stderr)
        );
        assert_eq!(fast.status.code(), Some(code), "{text}");
        assert!(text.contains(needle), "{text}");
    }
    assert_eq!(fs::read_dir(scratch.home()).unwrap().count(), 0);
}
