//! M10 contract: deterministic skill artifacts, canonical digests and `mr package`.
use flate2::read::GzDecoder;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::tempdir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn executable(path: &Path) {
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

fn fixture(root: &Path) {
    file(
        &root.join("skills/demo/SKILL.md"),
        "---\nname: demo\nmetadata:\n  version: \"1.2.3\"\n---\n# Demo\n",
    );
    file(&root.join("skills/demo/references/guide.md"), "# Guide\n");
    file(
        &root.join("skills/demo/scripts/run.sh"),
        "#!/bin/sh\necho ok\n",
    );
    executable(&root.join("skills/demo/scripts/run.sh"));
    file(
        &root.join("skills/demo/evals/evals.json"),
        "{\"cases\": []}\n",
    );
    // Residue and non-packaged siblings must never reach the archive.
    file(
        &root.join("skills/demo/scripts/__pycache__/run.pyc"),
        "stale",
    );
    file(
        &root.join("skills/demo/scripts/clean-routine-20260101-000000.json"),
        "{}",
    );
    file(&root.join("skills/demo/scripts/run.log"), "noise\n");
    file(
        &root.join("skills/demo/references/.archivado/old.md"),
        "archived\n",
    );
    file(&root.join("skills/demo/vendor/execution.py"), "vendored");
    file(&root.join("skills/README.md"), "not a skill\n");
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(base).unwrap().to_str().unwrap().into(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
}

fn mr(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(args)
        .output()
        .unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid JSON ({error}): stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn two_runs_produce_identical_bytes() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    let first = temp.path().join("out1");
    let second = temp.path().join("out2");

    let manifest = machineroom_runtime::packages::write(&root, &first).unwrap();
    machineroom_runtime::packages::write(&root, &second).unwrap();

    assert_eq!(read_tree(&first), read_tree(&second));
    assert!(first.join("skills/demo-1.2.3.tar.gz").is_file());
    assert_eq!(manifest["skills"][0]["archive"], "skills/demo-1.2.3.tar.gz");
    assert_eq!(manifest["schema_version"], 1);
    // Generated outside a git checkout: the informational commit stays empty.
    assert_eq!(manifest["generated_from"], "");
    let paths: Vec<&str> = manifest["skills"][0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        vec![
            "SKILL.md",
            "evals/evals.json",
            "references/guide.md",
            "scripts/run.sh"
        ]
    );
}

#[test]
fn digest_changes_when_a_skill_byte_changes() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    let before = machineroom_runtime::packages::build(&root, "demo").unwrap();
    let digest = machineroom_runtime::packages::digest(&before);
    let archive = machineroom_runtime::packages::archive(&root, &before).unwrap();

    let entry = root.join("skills/demo/SKILL.md");
    let mut text = fs::read(&entry).unwrap();
    text.push(b'!');
    fs::write(&entry, text).unwrap();

    let after = machineroom_runtime::packages::build(&root, "demo").unwrap();
    assert_ne!(digest, machineroom_runtime::packages::digest(&after));
    assert_ne!(
        archive,
        machineroom_runtime::packages::archive(&root, &after).unwrap()
    );
}

#[test]
fn archive_preserves_modes_and_has_no_symlink_entry() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    let out = temp.path().join("out");
    machineroom_runtime::packages::write(&root, &out).unwrap();

    let bytes = fs::read(out.join("skills/demo-1.2.3.tar.gz")).unwrap();
    let mut archive = tar::Archive::new(GzDecoder::new(bytes.as_slice()));
    let mut modes = BTreeMap::new();
    for entry in archive.entries().unwrap() {
        let entry = entry.unwrap();
        let path = entry.path().unwrap().to_str().unwrap().to_owned();
        let kind = entry.header().entry_type();
        assert!(kind.is_file(), "unexpected archive entry kind: {path}");
        modes.insert(path, entry.header().mode().unwrap() & 0o777);
    }
    assert_eq!(modes.get("demo/scripts/run.sh"), Some(&0o755));
    assert_eq!(modes.get("demo/SKILL.md"), Some(&0o644));
    assert_eq!(modes.len(), 4, "archive entries: {modes:?}");
}

#[test]
fn symlink_inside_a_skill_is_rejected() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    file(&temp.path().join("outside.md"), "outside\n");
    symlink(
        temp.path().join("outside.md"),
        root.join("skills/demo/references/linked.md"),
    )
    .unwrap();

    let error = machineroom_runtime::packages::build(&root, "demo").unwrap_err();
    assert!(
        error.to_string().contains("symlink"),
        "unexpected error: {error}"
    );
    let out = temp.path().join("out");
    assert!(
        machineroom_runtime::packages::write(&root, &out).is_err(),
        "write must fail closed on a symlink"
    );
    assert!(!out.join("skills").exists());
}

#[test]
fn check_detects_drift_and_never_writes() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    let out = temp.path().join("out");
    let root_arg = root.to_str().unwrap();
    let out_arg = out.to_str().unwrap();

    let missing = mr(&[
        "package", "--root", root_arg, "--out", out_arg, "--check", "--json",
    ]);
    assert_eq!(missing.status.code(), Some(1));
    let report = json(&missing);
    assert_eq!(report["outcome"], "fail");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["skills"], 1);
    assert!(!out.exists(), "--check must not create the output tree");

    let written = mr(&["package", "--root", root_arg, "--out", out_arg, "--json"]);
    assert!(written.status.success());
    let manifest = json(&written);
    assert_eq!(manifest["outcome"], "pass");
    assert_eq!(manifest["skills"], 1);
    assert_eq!(manifest["packages"][0]["name"], "demo");
    let archive = out.join("skills/demo-1.2.3.tar.gz");
    let before = fs::read(&archive).unwrap();
    let manifest_before = fs::read(out.join("skills-packages.json")).unwrap();

    let clean = mr(&[
        "package", "--root", root_arg, "--out", out_arg, "--check", "--json",
    ]);
    assert_eq!(clean.status.code(), Some(0));
    assert_eq!(json(&clean)["outcome"], "pass");

    let entry = root.join("skills/demo/SKILL.md");
    let mut text = fs::read(&entry).unwrap();
    text.extend_from_slice(b"\ndrift\n");
    fs::write(&entry, text).unwrap();

    let drifted = mr(&[
        "package", "--root", root_arg, "--out", out_arg, "--check", "--json",
    ]);
    assert_eq!(drifted.status.code(), Some(1));
    let report = json(&drifted);
    assert_eq!(report["outcome"], "fail");
    let errors = report["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| error.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(errors.contains("archive differs"), "{errors}");
    assert_eq!(fs::read(&archive).unwrap(), before);
    assert_eq!(
        fs::read(out.join("skills-packages.json")).unwrap(),
        manifest_before
    );
}

#[test]
fn package_requires_a_known_skill() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    fixture(&root);
    let error = machineroom_runtime::packages::build(&root, "../demo").unwrap_err();
    assert!(error.to_string().contains("invalid skill name"), "{error}");
    let missing = machineroom_runtime::packages::build(&root, "absent").unwrap_err();
    assert!(
        missing.to_string().contains("missing skill entry"),
        "{missing}"
    );
    let _: PathBuf = root;
}
