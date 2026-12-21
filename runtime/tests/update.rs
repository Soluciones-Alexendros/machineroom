//! M7 / #166: auto-update delta, versioned migrations, channels and modes.
//!
//! `gh` is injected through `MR_GH_BIN` pointing at a shell fixture, so no test
//! reaches the network or needs a real GitHub CLI. The fixture publishes local
//! release archives and records every invocation, which lets the tests prove what
//! was (and was not) downloaded.
mod common;
use common::ClearEnv;
use flate2::{Compression, write::GzEncoder};
use machineroom_runtime::migrations;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn write_inventory(root: &Path) {
    fn inventory(dir: &Path, root: &Path, lock: &mut BTreeMap<String, Value>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inventory(&path, root, lock);
            } else if path != root.join("machineroom.lock") {
                let mode = path.metadata().unwrap().mode();
                let digest = Sha256::digest(fs::read(&path).unwrap());
                lock.insert(
                    path.strip_prefix(root).unwrap().to_str().unwrap().into(),
                    json!([mode, format!("{digest:x}")]),
                );
            }
        }
    }
    let mut lock = BTreeMap::new();
    inventory(root, root, &mut lock);
    file(
        &root.join("machineroom.lock"),
        &json!({"schema_version": 1, "files": lock}).to_string(),
    );
}

/// Payload that satisfies the activation contract (`activation::PATHS/FILES`).
fn fixture(root: &Path, version: &str) {
    file(
        &root.join("package.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    file(&root.join(".cursor/agents/example.md"), version);
    file(&root.join("skills/example/SKILL.md"), version);
    for name in [
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "skills/unchanged/SKILL.md",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
    ] {
        file(&root.join(name), "stable");
    }
    write_inventory(root);
}

const GH: &str = r#"#!/bin/sh
log="$GH_LOG"
[ -n "$log" ] && printf '%s\n' "$*" >> "$log"
case "$1" in
  release)
    if [ "$2" = list ]; then cat "$FIXTURE/tags"; exit 0; fi
    dir=""
    prev=""
    for arg in "$@"; do
      [ "$prev" = "--dir" ] && dir="$arg"
      prev="$arg"
    done
    [ -n "$dir" ] || exit 3
    prev=""
    for arg in "$@"; do
      if [ "$prev" = "--pattern" ]; then
        if [ "$arg" = "SHA256SUMS" ]; then
          cp "$FIXTURE/SHA256SUMS" "$dir"
        else
          cp "$FIXTURE/releases/$arg" "$dir"
        fi
      fi
      prev="$arg"
    done
    ;;
  attestation)
    [ "$2" = verify ] || exit 3
    touch "$FIXTURE/attestation-called"
    ;;
  *) exit 3 ;;
esac
"#;

struct Fixture {
    root: TempDir,
    home: PathBuf,
    data: PathBuf,
    project: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let data = root.path().join("data");
        let project = root.path().join("project");
        for path in [&home, &project, &root.path().join("releases")] {
            fs::create_dir_all(path).unwrap();
        }
        file(&root.path().join("SHA256SUMS"), "");
        file(&root.path().join("tags"), "");
        let gh = root.path().join("bin/gh");
        file(&gh, GH);
        fs::set_permissions(&gh, Permissions::from_mode(0o700)).unwrap();
        Self {
            root,
            home,
            data,
            project,
        }
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn source(&self, version: &str) -> PathBuf {
        let source = self.root.path().join("sources").join(version);
        fixture(&source, version);
        source
    }

    /// Publish a local payload as `machineroom-<version>.tar.gz` + `SHA256SUMS`.
    fn publish(&self, source: &Path) -> PathBuf {
        let version = fs::read_to_string(source.join("package.json")).unwrap();
        let version: Value = serde_json::from_str(&version).unwrap();
        let version = version["version"].as_str().unwrap();
        let name = format!("machineroom-{version}.tar.gz");
        let archive = self.root.path().join("releases").join(&name);
        let mut tar = tar::Builder::new(GzEncoder::new(
            File::create(&archive).unwrap(),
            Compression::fast(),
        ));
        tar.append_dir_all(format!("machineroom-{version}"), source)
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let digest = Sha256::digest(fs::read(&archive).unwrap());
        let mut sums = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.path().join("SHA256SUMS"))
            .unwrap();
        writeln!(sums, "{digest:x}  {name}").unwrap();
        archive
    }

    fn tags(&self, tags: &[&str]) {
        file(
            &self.root.path().join("tags"),
            &format!("{}\n", tags.join("\n")),
        );
    }

    fn mr(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
        command
            .env_clear_keep_coverage()
            .env("HOME", &self.home)
            .env("XDG_DATA_HOME", &self.data)
            .env("MR_GH_BIN", self.root.path().join("bin/gh"))
            .env("FIXTURE", self.root.path())
            .env("GH_LOG", self.root.path().join("gh.log"))
            .env("MR_BOOTSTRAP_REPOSITORY", "fixture/machineroom")
            .current_dir(&self.project);
        command
    }

    fn install(&self, source: &Path) -> Value {
        let output = self
            .mr()
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(source)
            .arg("--json")
            .output()
            .unwrap();
        success(&output)
    }

    fn update(&self, args: &[&str]) -> Output {
        self.mr().arg("update").args(args).output().unwrap()
    }

    fn current(&self) -> PathBuf {
        self.data.join("machineroom/current")
    }

    fn manifest(&self) -> Value {
        serde_json::from_slice(&fs::read(self.current().join(".runtime-manifest.json")).unwrap())
            .unwrap()
    }

    fn version(&self) -> String {
        self.manifest()["version"].as_str().unwrap().to_owned()
    }

    fn slots(&self) -> Vec<PathBuf> {
        let store = self.data.join("machineroom/.activation-current");
        if !store.is_dir() {
            return Vec::new();
        }
        let mut slots: Vec<PathBuf> = fs::read_dir(store)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.len() == 32
                            && name
                                .bytes()
                                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                    })
            })
            .filter(|path| path.symlink_metadata().is_ok_and(|info| info.is_dir()))
            .collect();
        slots.sort();
        slots
    }

    fn downloads(&self) -> usize {
        let log = self.root.path().join("gh.log");
        fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains("download"))
            .count()
    }

    fn attestation_ran(&self) -> bool {
        self.root.path().join("attestation-called").exists()
    }
}

fn success(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(output: &Output) -> Value {
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn names(report: &Value, key: &str) -> Vec<String> {
    report["update"][key]
        .as_array()
        .unwrap_or_else(|| panic!("missing {key} in {report}"))
        .iter()
        .map(|name| name.as_str().unwrap().to_owned())
        .collect()
}

/// A window that cannot contain the current local minute for the next two hours.
fn closed_window() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // See `now_minutes`: the alias is the `localtime_r` parameter type.
    #[allow(deprecated)]
    let time = libc::time_t::try_from(seconds).unwrap();
    let mut local = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `time` is a valid timestamp and `local` points to writable memory.
    let result = unsafe { libc::localtime_r(&time, local.as_mut_ptr()) };
    assert!(!result.is_null());
    // SAFETY: `localtime_r` initialized `local`.
    let local = unsafe { local.assume_init() };
    let now = local.tm_hour * 60 + local.tm_min;
    let start = (now + 120) % 1440;
    let end = (now + 180) % 1440;
    format!(
        "{:02}:{:02}-{:02}:{:02}",
        start / 60,
        start % 60,
        end / 60,
        end % 60
    )
}

#[test]
fn check_reports_the_delta_without_writing_or_creating_slots() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.publish(&old);
    fixture.publish(&new);
    fixture.tags(&["v1.0.0", "v2.0.0"]);
    fixture.install(&old);
    let inode = fs::metadata(fixture.current()).unwrap().ino();
    let slots = fixture.slots();

    let report = success(&fixture.update(&["--check", "--json"]));
    assert_eq!(report["outcome"], "checked");
    assert_eq!(report["status"], "simulated");
    assert_eq!(report["version"], "2.0.0");
    assert_eq!(report["update"]["from"], "1.0.0");
    assert_eq!(report["update"]["to"], "2.0.0");
    assert_eq!(report["update"]["downloaded_archive"], true);
    assert!(names(&report, "changed_files").contains(&"skills/example/SKILL.md".into()));

    assert_eq!(fixture.version(), "1.0.0");
    assert_eq!(fs::metadata(fixture.current()).unwrap().ino(), inode);
    assert_eq!(fixture.slots(), slots);
}

#[test]
fn up_to_date_does_not_download_or_activate() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    fixture.publish(&old);
    fixture.tags(&["v1.0.0"]);
    fixture.install(&old);
    let slots = fixture.slots();
    let _ = fs::remove_file(fixture.root().join("gh.log"));
    let _ = fs::remove_file(fixture.root().join("attestation-called"));

    let report = success(&fixture.update(&["--json"]));
    assert_eq!(report["outcome"], "up_to_date");
    assert_eq!(report["version"], "1.0.0");
    assert_eq!(fixture.downloads(), 0);
    assert!(!fixture.attestation_ran());
    assert_eq!(fixture.version(), "1.0.0");
    assert_eq!(fixture.slots(), slots);
}

#[test]
fn apply_records_added_changed_removed_and_unchanged_files_in_the_manifest() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    file(&new.join("skills/example/SKILL.md"), "2.0.0");
    file(&new.join("skills/added/SKILL.md"), "new");
    fs::remove_file(new.join("skills/unchanged/SKILL.md")).unwrap();
    fs::remove_file(new.join(".cursor/agents/example.md")).unwrap();
    write_inventory(&new);
    fixture.publish(&old);
    fixture.publish(&new);
    fixture.tags(&["v1.0.0", "v2.0.0"]);
    fixture.install(&old);

    let report = success(&fixture.update(&["--apply", "--json"]));
    assert_eq!(report["outcome"], "applied");
    assert_eq!(report["version"], "2.0.0");
    let update = &report["update"];
    assert_eq!(update["from"], "1.0.0");
    assert_eq!(update["to"], "2.0.0");
    assert_eq!(update["downloaded_archive"], true);
    assert!(names(&report, "added_files").contains(&"skills/added/SKILL.md".into()));
    let changed = names(&report, "changed_files");
    assert!(
        changed.contains(&"skills/example/SKILL.md".into()),
        "{changed:?}"
    );
    assert!(changed.contains(&"package.json".into()), "{changed:?}");
    let removed = names(&report, "removed_files");
    assert!(
        removed.contains(&".cursor/agents/example.md".into()),
        "{removed:?}"
    );
    assert!(
        removed.contains(&"skills/unchanged/SKILL.md".into()),
        "{removed:?}"
    );
    assert!(
        !removed.contains(&"machineroom.lock".into()),
        "the lock is not a payload entry: {removed:?}"
    );
    let unchanged = names(&report, "unchanged_files");
    assert!(
        unchanged.contains(&"tools/execution/__init__.py".into()),
        "{unchanged:?}"
    );
    assert!(
        unchanged.contains(&".cursor/hooks/.gitkeep".into()),
        "{unchanged:?}"
    );

    let manifest = fixture.manifest();
    assert_eq!(manifest["update"], *update);
    assert!(!fixture.current().join("skills/unchanged/SKILL.md").exists());
    assert!(fixture.current().join("skills/added/SKILL.md").is_file());
}

#[test]
fn status_schema_migration_writes_a_backup_and_is_idempotent() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.publish(&old);
    fixture.publish(&new);
    fixture.tags(&["v1.0.0", "v2.0.0"]);
    fixture.install(&old);
    let state = fixture.project.join(".machineroom");
    let status = state.join("status.yaml");
    let project = state.join("project.yaml");
    let original_status =
        "schema_version: 1\nversion: 0.3.0\nphase: VALIDATE\nadvance: 3\nstate_revision: 9\n";
    let original_project =
        "# project config\nname: demo\nprofile: P1\nstack:\n  languages: [rust]\n";
    file(&status, original_status);
    file(&project, original_project);

    let report = success(&fixture.update(&["--apply", "--json"]));
    assert_eq!(report["outcome"], "applied");
    let applied = report["migrations"]["applied"].as_array().unwrap();
    assert_eq!(applied.len(), 2, "{report}");
    assert!(applied.iter().any(|entry| entry["id"] == "status-schema-2"));
    assert!(
        applied
            .iter()
            .any(|entry| entry["id"] == "project-schema-1")
    );

    let migrated: Value = yaml_serde::from_slice(&fs::read(&status).unwrap()).unwrap();
    assert_eq!(migrated["schema_version"], 2);
    assert_eq!(migrated["phase"], "VALIDATE");
    assert_eq!(migrated["state_revision"], 9);
    assert_eq!(
        fs::read(state.join("status.yaml.bak")).unwrap(),
        original_status.as_bytes()
    );

    let project_text = fs::read_to_string(&project).unwrap();
    assert_eq!(
        project_text,
        format!("schema_version: 1\n{original_project}")
    );
    assert_eq!(
        fs::read(state.join("project.yaml.bak")).unwrap(),
        original_project.as_bytes()
    );

    let first = fs::read(&status).unwrap();
    let second = migrations::apply(&fixture.project).unwrap();
    assert_eq!(second["outcome"], "pass");
    assert_eq!(second["applied"].as_array().unwrap().len(), 0, "{second}");
    assert_eq!(second["unchanged"].as_array().unwrap().len(), 2, "{second}");
    assert_eq!(fs::read(&status).unwrap(), first);
}

#[test]
fn downgrade_is_refused_without_the_flag_and_allowed_with_it() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let newer = fixture.source("2.0.0");
    fixture.publish(&old);
    fixture.tags(&["v1.0.0"]);
    fixture.install(&newer);

    let report = failure(&fixture.update(&["--json"]));
    assert_eq!(report["outcome"], "fail");
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("newer than latest"),
        "{report}"
    );
    assert_eq!(fixture.version(), "2.0.0");

    let report = success(&fixture.update(&["--allow-downgrade", "--json"]));
    assert_eq!(report["outcome"], "applied");
    assert_eq!(report["version"], "1.0.0");
    assert_eq!(report["update"]["from"], "2.0.0");
    assert_eq!(report["update"]["to"], "1.0.0");
}

#[test]
fn auto_outside_the_maintenance_window_is_deferred_without_writing() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.publish(&old);
    fixture.publish(&new);
    fixture.tags(&["v1.0.0", "v2.0.0"]);
    fixture.install(&old);
    let _ = fs::remove_file(fixture.root().join("gh.log"));
    let window = closed_window();

    let report = success(&fixture.update(&["--auto", "--maintenance-window", &window, "--json"]));
    assert_eq!(report["outcome"], "deferred");
    assert_eq!(report["window"], window);
    assert_eq!(fixture.version(), "1.0.0");
    assert_eq!(fixture.downloads(), 0);
    assert!(!fixture.attestation_ran());
}

#[test]
fn beta_channel_accepts_prereleases_with_semver_order() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let beta = fixture.source("2.0.0-beta.1");
    fixture.publish(&old);
    fixture.publish(&beta);
    fixture.tags(&["v1.0.0", "v2.0.0-beta.1"]);
    fixture.install(&old);

    let stable = success(&fixture.update(&["--channel", "stable", "--check", "--json"]));
    assert_eq!(stable["outcome"], "up_to_date");
    assert_eq!(stable["version"], "1.0.0");

    let prerelease = success(&fixture.update(&["--channel", "beta", "--check", "--json"]));
    assert_eq!(prerelease["outcome"], "checked");
    assert_eq!(prerelease["version"], "2.0.0-beta.1");
    assert_eq!(prerelease["channel"], "beta");
}

#[test]
fn offline_source_update_applies_and_rolls_back_without_gh() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.install(&old);
    assert_eq!(fixture.version(), "1.0.0");
    let source = new.to_str().unwrap();

    let checked = success(&fixture.update(&[
        "--version",
        "2.0.0",
        "--allow-unauthenticated",
        "--source",
        source,
        "--check",
        "--json",
    ]));
    assert_eq!(checked["outcome"], "checked");
    assert_eq!(fixture.version(), "1.0.0");

    let applied = success(&fixture.update(&[
        "--version",
        "2.0.0",
        "--allow-unauthenticated",
        "--source",
        source,
        "--apply",
        "--json",
    ]));
    assert_eq!(applied["outcome"], "applied");
    assert_eq!(applied["version"], "2.0.0");
    assert_eq!(applied["update"]["to"], "2.0.0");
    assert_eq!(fixture.version(), "2.0.0");
    assert_eq!(fixture.downloads(), 0, "an offline source must not call gh");

    let rolled = success(&fixture.mr().args(["rollback", "--json"]).output().unwrap());
    assert_eq!(rolled["version"], "1.0.0");
    assert_eq!(fixture.version(), "1.0.0");
}

/// `.machineroom` belongs to the project: a planted `.bak` link must not redirect a write.
#[test]
fn migration_backup_never_follows_a_link() {
    let temp = tempfile::tempdir().unwrap();
    let state = temp.path().join("project/.machineroom");
    let victim = temp.path().join("victim");
    file(&victim, "user data");
    let original = "schema_version: 1\nphase: VALIDATE\n";
    file(&state.join("status.yaml"), original);
    std::os::unix::fs::symlink(&victim, state.join("status.yaml.bak")).unwrap();
    let report = migrations::apply(&temp.path().join("project")).unwrap();
    assert_eq!(report["applied"][0]["id"], "status-schema-2", "{report}");
    assert_eq!(fs::read_to_string(&victim).unwrap(), "user data");
    let backup = state.join("status.yaml.bak");
    assert!(!backup.is_symlink());
    assert_eq!(fs::read_to_string(backup).unwrap(), original);
}

/// The migrated `project.yaml` is still one document with every original value.
#[test]
fn project_migration_keeps_a_single_document() {
    for original in [
        "name: demo\n",
        "---\nname: demo\n",
        "# comment\n---\nname: demo\n",
        "--- # comment\nname: demo\n",
        "\n---\r\nname: demo\r\n",
        "%YAML 1.2\n---\nname: demo\n",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".machineroom/project.yaml");
        file(&path, original);
        let report = migrations::apply(temp.path()).unwrap();
        assert_eq!(report["applied"][0]["id"], "project-schema-1", "{report}");
        let text = fs::read_to_string(&path).unwrap();
        let migrated: Value = yaml_serde::from_str(&text)
            .unwrap_or_else(|error| panic!("{original:?} -> {text:?}: {error}"));
        assert_eq!(migrated, json!({"schema_version": 1, "name": "demo"}));
        assert_eq!(text.replacen("schema_version: 1\n", "", 1), original);
        let again = migrations::apply(temp.path()).unwrap();
        assert_eq!(again["unchanged"][0]["schema_version"], 1, "{again}");
    }
}

/// Documents the text edit cannot express are reported, never rewritten.
#[test]
fn project_migration_skips_what_it_cannot_edit() {
    for original in ["{name: demo}\n", "--- {name: demo}\n", "  name: demo\n"] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".machineroom/project.yaml");
        file(&path, original);
        let report = migrations::apply(temp.path()).unwrap();
        assert_eq!(report["skipped"][1]["id"], "project-schema-1", "{report}");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(!path.with_extension("yaml.bak").exists());
    }
}

#[test]
fn migrations_report_state_they_must_not_touch() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir(&project).unwrap();
    let state = project.join(".machineroom");
    assert_eq!(migrations::apply(&project).unwrap()["outcome"], "skipped");
    std::os::unix::fs::symlink(temp.path(), &state).unwrap();
    let report = migrations::apply(&project).unwrap();
    assert!(
        report["reason"].as_str().unwrap().contains("symlink"),
        "{report}"
    );
    fs::remove_file(&state).unwrap();
    file(&state, "not a directory");
    assert!(migrations::apply(&project).is_err());
    fs::remove_file(&state).unwrap();

    fs::create_dir_all(state.join("project.yaml")).unwrap();
    for (text, reason) in [
        ("", "status.yaml is empty"),
        ("schema_version: 9\n", "unsupported status schema_version 9"),
    ] {
        file(&state.join("status.yaml"), text);
        let report = migrations::apply(&project).unwrap();
        assert_eq!(report["skipped"][0]["reason"], reason, "{report}");
        assert_eq!(report["skipped"][1]["reason"], "not a regular file");
        assert_eq!(fs::read_to_string(state.join("status.yaml")).unwrap(), text);
    }
    file(&state.join("status.yaml"), "- a list\n");
    let error = migrations::apply(&project).unwrap_err().to_string();
    assert!(error.contains("must be a mapping"), "{error}");
    fs::remove_file(state.join("status.yaml")).unwrap();
    fs::remove_dir(state.join("project.yaml")).unwrap();
    file(&state.join("project.yaml"), "");
    let report = migrations::apply(&project).unwrap();
    assert_eq!(report["skipped"][1]["reason"], "project.yaml is empty");
}

/// The runtime is current but the project state is broken: the update says so.
#[test]
fn update_fails_when_the_project_state_cannot_be_migrated() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.publish(&new);
    fixture.tags(&["v2.0.0"]);
    fixture.install(&old);
    file(
        &fixture.project.join(".machineroom/status.yaml"),
        "- a list\n",
    );
    let report = failure(&fixture.update(&["--json"]));
    assert_eq!(report["migrations"]["outcome"], "fail", "{report}");
    assert_eq!(fixture.version(), "2.0.0");
}

/// An open window (equal bounds) lets `--auto` apply; an empty channel is an error.
#[test]
fn auto_applies_inside_the_window_and_needs_a_release() {
    let fixture = Fixture::new();
    let old = fixture.source("1.0.0");
    let new = fixture.source("2.0.0");
    fixture.publish(&new);
    fixture.install(&old);
    fixture.tags(&["nightly", "v3.0.0-rc.1"]);
    let report = failure(&fixture.update(&["--auto", "--json"]));
    let detail = report["detail"].as_str().unwrap();
    assert!(
        detail.contains("no release found in channel stable"),
        "{report}"
    );
    fixture.tags(&["v2.0.0"]);
    let args = ["--auto", "--maintenance-window", "03:00-03:00", "--json"];
    assert_eq!(success(&fixture.update(&args))["outcome"], "applied");
    assert_eq!(fixture.version(), "2.0.0");
}
