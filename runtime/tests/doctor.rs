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
