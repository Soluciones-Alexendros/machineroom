//! Fail-closed release verification (M3 / #162).
//!
//! `gh` is injected through `MR_GH_BIN` pointing at a shell fixture: no network and no
//! real GitHub CLI are involved. The fixture copies the local release artifacts on
//! `gh release download` and records every attestation call, so tests can prove that an
//! invalid checksum or `SHA256SUMS` aborts before the attestation runs and that a rejected
//! attestation aborts before any activation state exists.
mod common;
use common::ClearEnv;
use flate2::{Compression, write::GzEncoder};
use machineroom_runtime::doctor_fast;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const VERSION: &str = "1.0.0";
const ARCHIVE: &str = "machineroom-1.0.0.tar.gz";

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn fixture(root: &Path, version: &str) {
    file(
        &root.join("package.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "skills/example/SKILL.md",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
    ] {
        file(&root.join(name), version);
    }
    write_inventory(root);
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

fn archive(root: &Path, source: &Path) -> PathBuf {
    let path = root.join(ARCHIVE);
    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&path).unwrap(),
        Compression::fast(),
    ));
    tar.append_dir_all("machineroom-1.0.0", source).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    path
}

fn sums(root: &Path, text: &str) -> PathBuf {
    let path = root.join("SHA256SUMS");
    file(&path, text);
    path
}

fn archive_digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn gh_fixture(root: &Path) -> PathBuf {
    let bin = root.join("bin/gh");
    file(
        &bin,
        r#"#!/bin/sh
case "$1" in
  release)
    if [ "$2" = list ]; then printf 'v1.0.0\n'; exit 0; fi
    while [ "$1" != --dir ]; do shift; done
    /usr/bin/cp "$FIXTURE/machineroom-1.0.0.tar.gz" "$FIXTURE/SHA256SUMS" "$2"
    ;;
  attestation)
    [ "$2" = verify ] || exit 3
    printf '%s\n' "$@" > "$FIXTURE/attestation-called"
    [ "$APPROVED" = true ]
    ;;
  *) exit 3 ;;
esac
"#,
    );
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();
    bin
}

struct Release {
    root: TempDir,
    home: PathBuf,
    data: PathBuf,
    source: PathBuf,
    archive: PathBuf,
}

impl Release {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let data = root.path().join("data");
        let source = root.path().join("machineroom-1.0.0");
        fixture(&source, VERSION);
        let archive = archive(root.path(), &source);
        gh_fixture(root.path());
        fs::create_dir_all(&home).unwrap();
        Self {
            root,
            home,
            data,
            source,
            archive,
        }
    }

    fn install(&self, approved: bool) -> Output {
        self.mr()
            .env("FIXTURE", self.root.path())
            .env("APPROVED", if approved { "true" } else { "false" })
            .args(["install", "--version", VERSION])
            .output()
            .unwrap()
    }

    fn mr(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mr"));
        cmd.env_clear_keep_coverage()
            .env("HOME", &self.home)
            .env("XDG_DATA_HOME", &self.data)
            .env("MR_GH_BIN", self.root.path().join("bin/gh"))
            .env("MR_BOOTSTRAP_REPOSITORY", "fixture/machineroom");
        cmd
    }

    fn current(&self) -> PathBuf {
        self.data.join("machineroom/current")
    }

    fn manifest(&self) -> Value {
        serde_json::from_slice(&fs::read(self.current().join(".runtime-manifest.json")).unwrap())
            .unwrap()
    }

    fn assert_no_state(&self) {
        assert!(
            !self.current().exists(),
            "activation left a current runtime at {}",
            self.current().display()
        );
        assert!(
            !self.home.join(".machineroom").exists(),
            "activation left the home alias"
        );
        let store = self.data.join("machineroom");
        if store.exists() {
            let leftovers: Vec<_> = fs::read_dir(&store)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .filter(|name| name.to_string_lossy().starts_with(".activation-"))
                .collect();
            assert!(
                leftovers.is_empty(),
                "activation left orphan slots: {leftovers:?}"
            );
        }
    }
}

fn failure(output: &Output) -> Value {
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["outcome"], "fail", "{report}");
    report
}

#[test]
fn tampered_digest_aborts_before_attestation_or_activation() {
    let release = Release::new();
    sums(
        release.root.path(),
        &format!("{}  {ARCHIVE}\n", "0".repeat(64)),
    );
    let report = failure(&release.install(true));
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("checksum mismatch"),
        "{report}"
    );
    assert!(
        !release.root.path().join("attestation-called").exists(),
        "attestation ran after a checksum mismatch"
    );
    release.assert_no_state();
}

#[test]
fn sums_missing_or_duplicate_aborts_without_state() {
    let release = Release::new();
    sums(
        release.root.path(),
        &format!("{}  other-artifact.tar.gz\n", "a".repeat(64)),
    );
    let report = failure(&release.install(true));
    assert!(
        report["detail"].as_str().unwrap().contains("missing"),
        "{report}"
    );
    release.assert_no_state();

    let digest = archive_digest(&release.archive);
    sums(
        release.root.path(),
        &format!("{digest}  {ARCHIVE}\n{digest}  {ARCHIVE}\n"),
    );
    let report = failure(&release.install(true));
    assert!(
        report["detail"].as_str().unwrap().contains("duplicate"),
        "{report}"
    );
    release.assert_no_state();
}

#[test]
fn rejected_attestation_aborts_without_state() {
    let release = Release::new();
    let digest = archive_digest(&release.archive);
    sums(release.root.path(), &format!("{digest}  {ARCHIVE}\n"));
    let report = failure(&release.install(false));
    assert!(
        report["detail"].as_str().unwrap().contains("attestation"),
        "{report}"
    );
    let call = fs::read_to_string(release.root.path().join("attestation-called")).unwrap();
    // N18: the provenance must come from the release workflow, not any workflow of the repo.
    assert!(
        call.contains("--signer-workflow\nfixture/machineroom/.github/workflows/release.yml\n"),
        "{call}"
    );
    release.assert_no_state();
}

#[test]
fn verified_install_records_manifest_and_doctor_revalidates_inventory() {
    let release = Release::new();
    let digest = archive_digest(&release.archive);
    sums(release.root.path(), &format!("{digest}  {ARCHIVE}\n"));
    let output = release.install(true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let verified = &report["verified"];
    assert_eq!(verified["source"], "release");
    assert_eq!(verified["archive_sha256"], digest);
    assert_eq!(verified["attestation"], "gh-attestation-verify");
    assert!(verified["at"].as_str().unwrap().ends_with('Z'));
    assert!(verified["inventory_sha256"].as_str().unwrap().len() == 64);

    let manifest = release.manifest();
    assert_eq!(manifest["verified"], *verified);
    assert!(release.current().join("machineroom.lock").is_file());
    assert_eq!(doctor_fast(&release.current()).unwrap()["outcome"], "pass");

    file(
        &release.current().join("skills/example/SKILL.md"),
        "tampered",
    );
    let rejected = doctor_fast(&release.current()).unwrap_err().to_string();
    assert!(rejected.contains("digest mismatch"), "{rejected}");
}

#[test]
fn validate_release_uses_the_shared_attestation_path() {
    let release = Release::new();
    let digest = archive_digest(&release.archive);
    sums(release.root.path(), &format!("{digest}  {ARCHIVE}\n"));
    let validate = || {
        release
            .mr()
            .env("FIXTURE", release.root.path())
            .env("APPROVED", "true")
            .args(["validate", "--release"])
            .arg(&release.source)
            .output()
            .unwrap()
    };
    let output = validate();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["source"], "release");
    assert_eq!(report["archive_sha256"], digest);

    // A modified artifact must fail even though the unpacked payload is untouched.
    let mut bytes = fs::read(&release.archive).unwrap();
    bytes.extend_from_slice(b"tampered");
    fs::write(&release.archive, bytes).unwrap();
    let output = validate();
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("checksum mismatch"),
        "{report}"
    );
}

#[test]
fn local_source_install_records_local_verification_and_passes_doctor() {
    let release = Release::new();
    let output = release
        .mr()
        .args(["install", "--allow-unauthenticated", "--source"])
        .arg(&release.source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let manifest = release.manifest();
    assert_eq!(manifest["verified"]["source"], "local-unauthenticated");
    assert_eq!(manifest["origin"], "local-unauthenticated:1.0.0");
    assert!(manifest["verified"]["archive_sha256"].is_null());
    assert!(manifest["verified"]["inventory_sha256"].is_string());
    let doctor = doctor_fast(&release.current()).unwrap();
    assert_eq!(doctor["outcome"], "pass");
    assert!(
        doctor["warnings"][0]
            .as_str()
            .unwrap()
            .contains("unauthenticated"),
        "{doctor}"
    );
}

fn combined(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// N10: a `--source` tree without an authenticated artifact next to it is refused
/// unless the operator opts in, and nothing is activated.
#[test]
fn unauthenticated_source_is_refused_without_explicit_opt_in() {
    let release = Release::new();
    let output = release
        .mr()
        .args(["install", "--source"])
        .arg(&release.source)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{}", combined(&output));
    assert!(
        combined(&output).contains("not authenticated"),
        "{}",
        combined(&output)
    );
    release.assert_no_state();
}

/// N10: a local source cannot silently replace a newer active runtime.
#[test]
fn local_source_downgrade_is_refused_without_allow_downgrade() {
    let release = Release::new();
    let newer = release.root.path().join("newer/machineroom-2.0.0");
    fixture(&newer, "2.0.0");
    let install = |source: &Path, extra: &[&str]| {
        release
            .mr()
            .args(["install", "--allow-unauthenticated"])
            .args(extra)
            .arg("--source")
            .arg(source)
            .output()
            .unwrap()
    };
    let output = install(&newer, &[]);
    assert!(output.status.success(), "{}", combined(&output));
    let output = install(&release.source, &[]);
    assert!(!output.status.success(), "{}", combined(&output));
    assert!(
        combined(&output).contains("--allow-downgrade"),
        "{}",
        combined(&output)
    );
    assert_eq!(release.manifest()["version"], "2.0.0");
    let output = install(&release.source, &["--allow-downgrade"]);
    assert!(output.status.success(), "{}", combined(&output));
    assert_eq!(release.manifest()["version"], "1.0.0");
}

fn runtime_digest(root: &Path) -> String {
    fn walk(dir: &Path, root: &Path, names: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.is_symlink() {
                walk(&path, root, names);
            } else {
                names.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    let mut names = Vec::new();
    walk(root, root, &mut names);
    names.retain(|name| name != Path::new(".runtime-manifest.json"));
    names.sort();
    let mut digest = Sha256::new();
    for name in names {
        digest.update(name.to_str().unwrap());
        digest.update([0]);
        digest.update(fs::read(root.join(&name)).unwrap());
        digest.update([0]);
    }
    format!("{:x}", digest.finalize())
}

/// N11: rewriting the runtime manifest digest does not hide a tampered payload of a
/// local install, because the installed lock still binds every file.
#[test]
fn rewritten_manifest_cannot_hide_a_tampered_local_runtime() {
    let release = Release::new();
    let output = release
        .mr()
        .args(["install", "--allow-unauthenticated", "--source"])
        .arg(&release.source)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", combined(&output));
    let current = release.current();
    let tampered = current.join("tools/execution/deny_list.py");
    fs::write(&tampered, "tampered").unwrap();
    let mut manifest = release.manifest();
    manifest["digest"] = json!(runtime_digest(&current));
    fs::write(
        current.join(".runtime-manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let error = doctor_fast(&current).unwrap_err().to_string();
    assert!(error.contains("deny_list.py"), "{error}");
}

/// A tree next to an authentic archive is a release only if it is that archive's
/// payload: a tampered tree with a regenerated lock must not ride on the
/// authenticated artifact.
#[test]
fn source_tree_must_match_its_authenticated_sibling_archive() {
    let release = Release::new();
    let digest = archive_digest(&release.archive);
    sums(release.root.path(), &format!("{digest}  {ARCHIVE}\n"));
    let install = || {
        release
            .mr()
            .env("FIXTURE", release.root.path())
            .env("APPROVED", "true")
            .args(["install", "--source"])
            .arg(&release.source)
            .output()
            .unwrap()
    };
    let output = install();
    assert!(output.status.success(), "{}", combined(&output));
    assert_eq!(release.manifest()["verified"]["source"], "release");
    assert_eq!(release.manifest()["origin"], "release:1.0.0");

    file(&release.source.join("skills/example/SKILL.md"), "tampered");
    write_inventory(&release.source);
    let output = install();
    assert!(!output.status.success(), "{}", combined(&output));
    assert!(
        combined(&output).contains("does not match the authenticated archive"),
        "{}",
        combined(&output)
    );
    let installed = fs::read_to_string(release.current().join("skills/example/SKILL.md")).unwrap();
    assert_eq!(
        installed, VERSION,
        "the tampered tree reached the active runtime"
    );
}

fn validate(release: &Release, path: &Path) -> Output {
    release
        .mr()
        .env("FIXTURE", release.root.path())
        .env("APPROVED", "true")
        .args(["validate", "--release"])
        .arg(path)
        .output()
        .unwrap()
}

/// The archive itself can be validated, always against its published checksums.
#[test]
fn validate_release_accepts_an_archive_only_with_its_checksums() {
    let release = Release::new();
    let report = failure(&validate(&release, &release.archive));
    let detail = report["detail"].as_str().unwrap();
    assert!(detail.contains("requires a SHA256SUMS file"), "{report}");

    let digest = archive_digest(&release.archive);
    for (text, expected) in [
        (
            format!("{digest}  other.tar.gz\n"),
            "missing from SHA256SUMS",
        ),
        (format!("nothex  {ARCHIVE}\n"), "invalid SHA256SUMS digest"),
    ] {
        sums(release.root.path(), &text);
        let report = failure(&validate(&release, &release.archive));
        let detail = report["detail"].as_str().unwrap();
        assert!(detail.contains(expected), "{report}");
    }
    sums(
        release.root.path(),
        &format!("{}  *{ARCHIVE}\n", digest.to_uppercase()),
    );
    let output = validate(&release, &release.archive);
    assert!(output.status.success(), "{}", combined(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["archive_sha256"], digest);
    assert_eq!(report["source"], "release");

    let report = failure(&validate(&release, Path::new("/dev/null")));
    let detail = report["detail"].as_str().unwrap();
    assert!(detail.contains("must be a file or directory"), "{report}");
}

/// Checksums that name an artifact that is not there are a broken release, not a local tree.
#[test]
fn listed_artifact_that_is_missing_fails_validation() {
    let release = Release::new();
    sums(
        release.root.path(),
        &format!("{}  {ARCHIVE}\n", "0".repeat(64)),
    );
    fs::remove_file(&release.archive).unwrap();
    let report = failure(&validate(&release, &release.source));
    let detail = report["detail"].as_str().unwrap();
    assert!(detail.contains("release artifact is missing"), "{report}");
    sums(release.root.path(), "0  something-else\n");
    let output = validate(&release, &release.source);
    assert!(output.status.success(), "{}", combined(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["source"], "local");
}

/// Payloads that must be refused before any activation state exists.
#[test]
fn unusable_sources_are_refused_without_state() {
    type Break = fn(&Path);
    let cases: [(Break, &str); 6] = [
        (
            |root| fs::create_dir(root.join(".git")).unwrap(),
            "development checkout refused",
        ),
        (
            |root| file(&root.join("machineroom.lock"), r#"{"schema_version":2}"#),
            "unsupported machineroom.lock",
        ),
        (
            |root| fs::remove_file(root.join("package.json")).unwrap(),
            "No such file",
        ),
        (
            |root| file(&root.join("extra.txt"), "x"),
            "unlisted payload file: extra.txt",
        ),
        (
            |root| fs::remove_file(root.join("tools/structured_failure.py")).unwrap(),
            "lists missing files",
        ),
        (
            |root| {
                fs::remove_dir_all(root.join("rendered")).unwrap();
                write_inventory(root);
            },
            "payload directory missing: rendered",
        ),
    ];
    for (alter, expected) in cases {
        let release = Release::new();
        alter(&release.source);
        let output = release
            .mr()
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(&release.source)
            .output()
            .unwrap();
        let report = failure(&output);
        assert!(
            report["detail"].as_str().unwrap().contains(expected),
            "{expected}: {report}"
        );
        release.assert_no_state();
    }
}

#[test]
fn install_refuses_unsafe_destinations() {
    let release = Release::new();
    let install = |runtime: Option<&Path>| {
        let mut command = release.mr();
        command
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(&release.source);
        if let Some(runtime) = runtime {
            command.arg("--runtime").arg(runtime);
        }
        command.output().unwrap()
    };
    for runtime in [
        release.source.join("inside"),
        release.root.path().to_owned(),
        PathBuf::from("/etc"),
    ] {
        let report = failure(&install(Some(&runtime)));
        let detail = report["detail"].as_str().unwrap();
        assert!(detail.contains("overlaps the source"), "{report}");
    }
    let elsewhere = release.root.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, release.home.join(".machineroom")).unwrap();
    let report = failure(&install(None));
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("unmanaged home runtime alias")
    );
    assert!(fs::read_dir(&elsewhere).unwrap().next().is_none());
}

/// A runtime at the pre-XDG path is imported once; the alias then points to the new home.
#[test]
fn legacy_home_runtime_is_imported() {
    let release = Release::new();
    let alias = release.home.join(".machineroom");
    let install = |runtime: Option<&Path>| {
        let mut command = release.mr();
        command
            .args(["install", "--allow-unauthenticated", "--source"])
            .arg(&release.source);
        if let Some(runtime) = runtime {
            command.arg("--runtime").arg(runtime);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{}", combined(&output));
    };
    install(Some(&alias));
    assert!(alias.is_dir() && !alias.is_symlink());
    install(None);
    assert!(alias.is_symlink());
    assert_eq!(
        alias.canonicalize().unwrap(),
        release.current().canonicalize().unwrap()
    );
    assert_eq!(release.manifest()["version"], VERSION);
}
