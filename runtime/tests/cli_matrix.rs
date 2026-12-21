//! `mr` argument matrix for install, update and life-cycle commands: every flag
//! conflict, repeated flag and missing value is a usage error (exit 2) that writes
//! nothing, and the human output of each command says what its JSON says.
mod common;
use common::ClearEnv;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

struct Sandbox {
    temp: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let sandbox = Self {
            temp: tempfile::tempdir().unwrap(),
        };
        fs::create_dir(sandbox.path("home")).unwrap();
        fs::create_dir(sandbox.path("work")).unwrap();
        sandbox
    }

    fn path(&self, name: &str) -> PathBuf {
        self.temp.path().join(name)
    }

    fn mr(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .env_clear_keep_coverage()
            .env("HOME", self.path("home"))
            // No network: a command that tried to resolve a release fails here.
            .env("MR_GH_BIN", self.path("no-gh"))
            .current_dir(self.path("work"))
            .args(args)
            .output()
            .unwrap()
    }

    fn untouched(&self) -> bool {
        ["home", "work"]
            .iter()
            .all(|name| fs::read_dir(self.path(name)).unwrap().next().is_none())
    }

    fn release(&self, version: &str) -> PathBuf {
        let root = self.path(version);
        write(
            &root,
            "package.json",
            &json!({"version": version}).to_string(),
        );
        write(
            &root,
            ".cursor/hooks.json",
            r#"{"hooks":{"sessionStart":[{"command":"mr hook session-start --protocol cursor"}]}}"#,
        );
        let skill = "---\nname: example\nmetadata:\n  version: \"1.0.0\"\n---\n";
        write(&root, "skills/example/SKILL.md", skill);
        write(
            &root,
            ".cursor/agents/mr-verifier.md",
            "---\ndescription: d\n---\nbody\n",
        );
        for name in [
            ".cursor/hooks/.gitkeep",
            ".cursor/rules/machineroom.mdc",
            "extensions/machineroom/deny-list.json",
            "tools/execution/__init__.py",
            "tools/execution/deny_list.py",
            "tools/structured_failure.py",
            "rendered/.machineroom-payload",
        ] {
            write(&root, name, version);
        }
        let output = self.mr(&["release", "lock", "--root", root.to_str().unwrap()]);
        assert!(output.status.success(), "{output:?}");
        root
    }
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn usage_errors_exit_two_and_write_nothing() {
    let sandbox = Sandbox::new();
    let usage = "Usage: mr";
    let cases: &[(&str, &str)] = &[
        ("", usage),
        ("unknown", usage),
        // Release installer.
        ("install --unknown", usage),
        ("install --version", "missing version"),
        ("install --version 1.0.0 --version 2.0.0", usage),
        ("install --source", "missing release source"),
        ("install --source a --source b", usage),
        ("install --runtime", "missing runtime directory"),
        ("install --latest", usage),
        ("runtime-sync --source a", usage),
        ("runtime-sync --allow-unauthenticated", usage),
        (
            "runtime-sync --latest --version 1.0.0",
            "--version and --latest are mutually exclusive",
        ),
        // Harness installer.
        ("install --user", usage),
        ("install --harness", "--harness requires a value"),
        ("install --harness emacs", "unsupported harness 'emacs'"),
        ("install --harness codex --harness codex", usage),
        ("install --harness codex --latest", usage),
        (
            "install --harness codex --repo . --user",
            "--repo and --user are mutually exclusive",
        ),
        (
            "install --harness codex --components full",
            "--components full is only supported",
        ),
        (
            "install --harness codex --components config",
            "--components config is only supported",
        ),
        (
            "install --harness codex --components other",
            "--components must be skills|full|config",
        ),
        (
            "install --harness codex --verify --uninstall",
            "--verify and --uninstall are mutually exclusive",
        ),
        // Update.
        ("update --unknown", usage),
        ("update --check --apply", "are mutually exclusive"),
        ("update --check --auto", "are mutually exclusive"),
        ("update --apply --auto", "are mutually exclusive"),
        ("update --channel nightly", "unsupported update channel"),
        ("update --channel", "--channel requires a value"),
        ("update --channel beta --channel beta", usage),
        (
            "update --maintenance-window 01:00-02:00",
            "--maintenance-window requires --auto",
        ),
        (
            "update --auto --maintenance-window 1",
            "must be HH:MM-HH:MM",
        ),
        (
            "update --auto --maintenance-window 1-2",
            "must be HH:MM-HH:MM",
        ),
        (
            "update --auto --maintenance-window 24:00-02:00",
            "must be HH:MM-HH:MM",
        ),
        (
            "update --auto --maintenance-window 01:60-02:00",
            "must be HH:MM-HH:MM",
        ),
        (
            "update --auto --maintenance-window x:00-02:00",
            "hours must be numeric",
        ),
        (
            "update --auto --maintenance-window 01:00-02:x",
            "minutes must be numeric",
        ),
        // Uninstall.
        ("uninstall --unknown", usage),
        ("uninstall --user", "--repo and --user require --harness"),
        ("uninstall --repo .", "--repo and --user require --harness"),
        (
            "uninstall --harness codex --repo . --user",
            "--repo and --user are mutually exclusive",
        ),
        ("uninstall --harness emacs", "unsupported harness 'emacs'"),
        ("uninstall --runtime", "--runtime requires a value"),
        // Diagnose, repair, verify.
        ("diagnose --dry-run", usage),
        ("verify --dry-run", usage),
        ("repair --dry-run --dry-run", usage),
        ("repair --harness cursor", "unsupported harness"),
        ("repair --source", "--source requires a value"),
        // Rollback, promote, package.
        ("rollback --version 1.0.0", usage),
        ("rollback --runtime", "missing directory"),
        ("promote --repo", "missing promote repo"),
        ("promote --run", "missing promote run"),
        ("promote --unknown", usage),
        ("package", usage),
        ("package --out", "--out requires a value"),
        ("package --out a --out b", usage),
    ];
    for (line, expected) in cases {
        let args: Vec<&str> = line.split_whitespace().collect();
        let output = sandbox.mr(&args);
        let error = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "mr {line}: {output:?}");
        assert!(error.contains(expected), "mr {line}: {error}");
        assert!(stdout(&output).is_empty(), "mr {line}");
        assert!(sandbox.untouched(), "mr {line} wrote to disk");
    }
}

#[test]
fn help_and_version_answer_without_an_installation() {
    let sandbox = Sandbox::new();
    for flag in ["-h", "--help"] {
        let output = sandbox.mr(&[flag]);
        assert!(output.status.success());
        assert!(stdout(&output).starts_with("Usage: mr status"));
    }
    let version = stdout(&sandbox.mr(&["--version"]));
    assert_eq!(version.trim(), format!("mr {}", env!("CARGO_PKG_VERSION")));
}

/// Install, drift, repair, roll back and uninstall through the human output.
#[test]
fn life_cycle_reads_the_same_without_json() {
    let sandbox = Sandbox::new();
    let old = sandbox.release("1.0.0");
    let new = sandbox.release("2.0.0");
    let (old, new) = (old.to_str().unwrap(), new.to_str().unwrap());
    let current = sandbox.path("home/.local/share/machineroom/current");
    let version = || -> Value {
        let text = fs::read(current.join(".runtime-manifest.json")).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()["version"].clone()
    };

    let missing = sandbox.mr(&["verify"]);
    assert_eq!(missing.status.code(), Some(3), "{missing:?}");
    assert!(stdout(&missing).contains("verify: not_run"));
    assert!(stdout(&missing).contains("no runtime manifest at"));

    // Refused without the opt-in; nothing is activated.
    let refused = sandbox.mr(&["install", "--source", old]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(stdout(&refused).contains("not authenticated"));
    assert!(!current.exists());
    let opt_in = "--allow-unauthenticated";
    assert!(
        sandbox
            .mr(&["install", "--source", old, opt_in])
            .status
            .success()
    );

    let update = ["update", "--version", "2.0.0", "--source", new, opt_in];
    let checked = sandbox.mr(&[&update[..], &["--check"]].concat());
    assert_eq!(stdout(&checked).trim(), "update: checked v2.0.0 (stable)");
    assert_eq!(version(), "1.0.0");
    let applied = sandbox.mr(&update);
    assert_eq!(stdout(&applied).trim(), "update: applied v2.0.0 (stable)");
    assert_eq!(version(), "2.0.0");
    let again = sandbox.mr(&update);
    assert_eq!(stdout(&again).trim(), "update: up_to_date v2.0.0 (stable)");
    let failed = sandbox.mr(&["update", "--version", "1.0.0", "--source", old, opt_in]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(stderr(&failed).contains("update: local runtime 2.0.0 is newer"));
    let broken = sandbox.mr(&["update"]);
    assert_eq!(broken.status.code(), Some(1));
    assert!(stderr(&broken).starts_with("update: "), "{broken:?}");
    let broken = sandbox.mr(&["update", "--json"]);
    let report: Value = serde_json::from_slice(&broken.stdout).unwrap();
    assert_eq!(report["outcome"], "fail", "{report}");

    // Drift: one corrupt file, one missing, one with another mode, one untracked.
    fs::write(current.join("skills/example/SKILL.md"), "x").unwrap();
    fs::remove_file(current.join("tools/structured_failure.py")).unwrap();
    write(&current, "notes.txt", "mine");
    let diagnosed = sandbox.mr(&["diagnose"]);
    assert_eq!(diagnosed.status.code(), Some(1));
    let text = stdout(&diagnosed);
    assert!(
        text.contains("missing=1, corrupt=1, mode_drift=0, untracked=1"),
        "{text}"
    );
    for line in [
        "corrupt skills/example/SKILL.md",
        "missing tools/structured_failure.py",
        "untracked notes.txt",
    ] {
        assert!(text.lines().any(|found| found == line), "{line}: {text}");
    }
    let blocked = sandbox.mr(&["repair"]);
    assert_eq!(blocked.status.code(), Some(3), "{blocked:?}");
    assert!(stdout(&blocked).contains("repair needs --source"));
    let other = sandbox.mr(&["repair", "--source", old]);
    assert_eq!(other.status.code(), Some(3));
    assert!(stdout(&other).contains("does not match the installed manifest"));
    let repaired = sandbox.mr(&["repair", "--source", new]);
    assert!(repaired.status.success(), "{repaired:?}");
    assert!(stdout(&repaired).starts_with("repair: pass"));
    assert_eq!(
        fs::read_to_string(current.join("notes.txt")).unwrap(),
        "mine"
    );
    fs::remove_file(current.join("notes.txt")).unwrap();
    assert!(
        sandbox
            .mr(&["verify", "--harness", "codex"])
            .status
            .success()
    );

    assert!(sandbox.mr(&["rollback"]).status.success());
    assert_eq!(version(), "1.0.0");

    let dry = sandbox.mr(&["uninstall", "--dry-run"]);
    assert_eq!(
        stdout(&dry).trim(),
        "uninstall: ok (runtime=true, harnesses=0)"
    );
    assert!(current.is_dir());
    assert!(sandbox.mr(&["uninstall"]).status.success());
    assert!(!current.exists());
    assert!(!sandbox.path("home/.machineroom").is_symlink());
    let absent = sandbox.mr(&["uninstall", "--json"]);
    let report: Value = serde_json::from_slice(&absent.stdout).unwrap();
    assert_eq!(report["runtime"]["status"], "absent", "{report}");
}

/// Files the installer generates are repaired too, not copied from the payload.
#[test]
fn repair_regenerates_the_inventory_and_the_rewritten_hooks() {
    let sandbox = Sandbox::new();
    let source = sandbox.release("1.0.0");
    let source = source.to_str().unwrap();
    let runtime = sandbox.path("runtime");
    let target = runtime.to_str().unwrap();
    let install = ["install", "--source", source, "--allow-unauthenticated"];
    let output = sandbox.mr(&[&install[..], &["--runtime", target]].concat());
    assert!(output.status.success(), "{output:?}");
    let inventory = fs::read(runtime.join("machineroom.lock")).unwrap();
    let hooks = fs::read(runtime.join(".cursor/hooks.json")).unwrap();
    fs::write(runtime.join("machineroom.lock"), "{}").unwrap();
    fs::write(runtime.join(".cursor/hooks.json"), "{}").unwrap();
    // A tracked path replaced by a link: the link goes, its target stays.
    let victim = sandbox.path("victim");
    fs::write(&victim, "user data").unwrap();
    let linked = runtime.join("tools/structured_failure.py");
    fs::remove_file(&linked).unwrap();
    std::os::unix::fs::symlink(&victim, &linked).unwrap();

    let repair = ["repair", "--runtime", target, "--source", source, "--json"];
    let simulated = sandbox.mr(&[&repair[..], &["--dry-run"]].concat());
    let report: Value = serde_json::from_slice(&simulated.stdout).unwrap();
    assert_eq!(report["status"], "simulated", "{report}");
    assert_eq!(report["planned"].as_array().unwrap().len(), 3, "{report}");
    assert!(linked.is_symlink());

    let output = sandbox.mr(&repair);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read(runtime.join("machineroom.lock")).unwrap(),
        inventory
    );
    assert_eq!(fs::read(runtime.join(".cursor/hooks.json")).unwrap(), hooks);
    assert!(!linked.is_symlink());
    assert_eq!(fs::read_to_string(&victim).unwrap(), "user data");
    let doctor = sandbox.mr(&["doctor", "--fast", "--runtime", target]);
    assert!(doctor.status.success(), "{doctor:?}");
}

#[test]
fn unusable_runtime_manifests_are_not_run_instead_of_clean() {
    let sandbox = Sandbox::new();
    let runtime = sandbox.path("runtime");
    let target = runtime.to_str().unwrap();
    for (manifest, expected) in [
        ("{broken", "cannot read runtime manifest"),
        (r#"{"schema_version":7}"#, "unsupported runtime manifest"),
        (r#"{"schema_version":1}"#, "no per-file digests"),
    ] {
        write(&runtime, ".runtime-manifest.json", manifest);
        for command in ["diagnose", "repair", "verify"] {
            let output = sandbox.mr(&[command, "--runtime", target]);
            assert_eq!(output.status.code(), Some(3), "{command}: {output:?}");
            assert!(stdout(&output).contains(expected), "{command}: {output:?}");
        }
    }
}

/// A runtime path that is a link is unlinked; the directory behind it survives.
#[test]
fn uninstall_never_traverses_a_runtime_link() {
    let sandbox = Sandbox::new();
    let real = sandbox.path("real");
    write(&real, ".runtime-manifest.json", "{}");
    let link = sandbox.path("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let args = ["uninstall", "--json", "--runtime", link.to_str().unwrap()];
    assert!(
        sandbox
            .mr(&[&args[..], &["--dry-run"]].concat())
            .status
            .success()
    );
    assert!(link.is_symlink());
    assert!(sandbox.mr(&args).status.success());
    assert!(!link.is_symlink());
    assert!(real.join(".runtime-manifest.json").is_file());

    // A directory without a manifest is not ours.
    let foreign = sandbox.path("foreign");
    write(&foreign, "data", "keep");
    let output = sandbox.mr(&[
        "uninstall",
        "--json",
        "--runtime",
        foreign.to_str().unwrap(),
    ]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["runtime"]["status"], "absent", "{report}");
    assert!(foreign.join("data").is_file());

    // A dangling home alias is the only thing left of a removed runtime.
    let alias = sandbox.path("home/.machineroom");
    std::os::unix::fs::symlink(sandbox.path("gone"), &alias).unwrap();
    assert!(sandbox.mr(&["uninstall"]).status.success());
    assert!(!alias.is_symlink());
}

#[test]
fn packages_report_drift_in_human_output() {
    let sandbox = Sandbox::new();
    let root = sandbox.release("1.0.0");
    let out = sandbox.path("out");
    let args = [
        "package",
        "--root",
        root.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ];
    let check = [&args[..], &["--check"]].concat();
    let missing = sandbox.mr(&check);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr(&missing).contains("missing skills-packages.json"));
    let written = sandbox.mr(&args);
    assert!(
        stdout(&written).starts_with("package: 1 skills -> "),
        "{written:?}"
    );
    assert!(sandbox.mr(&check).status.success());
    fs::write(out.join("skills-packages.json"), "{broken").unwrap();
    fs::write(out.join("skills/example-1.0.0.tar.gz"), "x").unwrap();
    let drift = sandbox.mr(&check);
    assert_eq!(drift.status.code(), Some(1));
    let text = stderr(&drift);
    assert!(
        text.contains("archive differs: skills/example-1.0.0.tar.gz"),
        "{text}"
    );
    assert!(text.contains("invalid skills-packages.json"), "{text}");
}

/// `mr install --harness` end to end: simulate, install, verify, uninstall and fail.
#[test]
fn harness_installer_reports_each_outcome() {
    let sandbox = Sandbox::new();
    let source = sandbox.release("1.0.0");
    let source = source.to_str().unwrap();
    let work = sandbox.path("work");
    let base = [
        "install",
        "--source",
        source,
        "--allow-unauthenticated",
        "--json",
        "--harness",
    ];
    let run = |args: &[&str]| {
        let output = sandbox.mr(&[&base[..], args].concat());
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{args:?}: {error} {output:?}"));
        (output.status.code().unwrap(), report)
    };
    let (code, report) = run(&["codex", "--dry-run"]);
    assert_eq!((code, &report["status"]), (0, &json!("simulated")));
    assert!(sandbox.untouched());

    let (code, report) = run(&["codex", "--verify"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["verify"]["harnesses"]["codex"]["outcome"], "pass");
    assert!(work.join(".agents/skills/example/SKILL.md").is_file());
    let (code, report) = run(&["opencode", "--components", "config"]);
    assert_eq!(code, 0, "{report}");
    assert!(!work.join(".opencode/skills").exists());
    assert!(work.join(".opencode/agents/mr-verifier.md").is_file());

    // A foreign skill stops the second harness; its files and the first survive.
    write(&work, ".cursor/skills/example/SKILL.md", "mine");
    let (code, report) = run(&["grok-build"]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(report["failure"]["harness"], "grok-build");
    assert_eq!(report["failure"]["rollback"], "none", "{report}");
    let mine = fs::read_to_string(work.join(".cursor/skills/example/SKILL.md")).unwrap();
    assert_eq!(mine, "mine");

    let (code, report) = run(&["all", "--uninstall", "--dry-run"]);
    assert_eq!(code, 0, "{report}");
    assert!(work.join(".agents/skills/example").is_dir());
    write(&work, ".opencode/.machineroom-install.json", "{broken");
    let (code, report) = run(&["all", "--uninstall"]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(report["harnesses"]["codex"]["status"], "ok", "{report}");
    assert_eq!(
        report["harnesses"]["opencode"]["status"], "failed",
        "{report}"
    );
    assert!(!work.join(".agents/skills").exists());
}

#[test]
fn catalog_commands_agree_on_the_index() {
    let sandbox = Sandbox::new();
    let root = sandbox.release("1.0.0");
    let root = root.to_str().unwrap();
    for conflict in [
        ["--print-index", "--write-index"],
        ["--print-table", "--json"],
        ["--sync-docs", "--check-index"],
    ] {
        let output = sandbox.mr(&[&["validate", "--root", root], &conflict[..]].concat());
        assert_eq!(output.status.code(), Some(2), "{conflict:?}");
    }
    let output = sandbox.mr(&["validate", "--development", "--root", root]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("missing run-validation.sh"));
    // The gate's own exit code and the forwarded flags reach the caller.
    write(
        Path::new(root),
        "run-validation.sh",
        "[ \"$*\" = --skip-pytest ] && exit 7\nexit 9\n",
    );
    let gate = ["validate", "--development", "--root", root, "--skip-pytest"];
    assert_eq!(sandbox.mr(&gate).status.code(), Some(7));
    let unknown = [&gate[..], &["--other"]].concat();
    assert_eq!(sandbox.mr(&unknown).status.code(), Some(2));
}
