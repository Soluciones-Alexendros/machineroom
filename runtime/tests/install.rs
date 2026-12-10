use flate2::{Compression, write::GzEncoder};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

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
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"python3 .cursor/hooks/start.py\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/hooks/start.py",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "skills/example/SKILL.md",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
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

#[test]
fn installed_run_uses_the_bound_bundle_and_rejects_modified_executor_bytes() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    fixture(&source, "1.0.0");
    fs::create_dir(source.join("bin")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mr"), source.join("bin/mr")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mr-mcp"), source.join("bin/mr-mcp")).unwrap();
    file(
        &source.join("tools/operator_cli.py"),
        "# synthetic bundle sentinel",
    );
    file(
        &source.join("machineroom"),
        "#!/bin/sh\n[ \"$1\" = run ] && [ \"$2\" = - ] && /usr/bin/cmp - \"$EXPECTED_PLAN\"\n",
    );
    fs::set_permissions(source.join("machineroom"), Permissions::from_mode(0o755)).unwrap();
    write_inventory(&source);
    let installed = json_success(
        mr(home)
            .args(["install", "--source"])
            .arg(&source)
            .output()
            .unwrap(),
    );
    let bundle = home
        .join(".local/share/machineroom/.operator-releases")
        .join(installed["operator_bundle"].as_str().unwrap());
    let plan = home.join("reviewed.json");
    file(
        &plan,
        &json!({
            "version": 1, "repo": home, "routine": "preparar",
            "intention": "prepara un cambio con pruebas", "harness": "grok-build"
        })
        .to_string(),
    );
    let run = || {
        Command::new(home.join(".machineroom/bin/mr"))
            .env_clear()
            .env("HOME", home)
            .env("EXPECTED_PLAN", &plan)
            .env("MR_CORE", "py")
            .arg("run")
            .arg(&plan)
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    file(&bundle.join("machineroom"), "#!/bin/sh\nexit 0\n");
    let rejected = run();
    assert_eq!(rejected.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("machineroom.lock differs"));
}

fn mr(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mr"));
    cmd.env_clear().env("HOME", home);
    cmd
}

fn json_success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn install_dry_run_repeat_upgrade_rollback_and_reject_drift_without_python() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let old = home.join("old");
    let new = home.join("new");
    let data = home.join("xdg");
    let current = data.join("machineroom/current");
    fixture(&old, "1.0.0");
    fixture(&new, "2.0.0");
    let install = |source: &Path, dry| {
        let mut cmd = mr(home);
        cmd.env("XDG_DATA_HOME", &data)
            .args(["install", "--source"])
            .arg(source);
        if dry {
            cmd.arg("--dry-run");
        }
        cmd.output().unwrap()
    };
    assert_eq!(json_success(install(&old, true))["status"], "simulated");
    assert!(!data.exists());
    assert_eq!(json_success(install(&old, false))["version"], "1.0.0");
    let inode = current.metadata().unwrap().ino();
    assert_eq!(json_success(install(&old, false))["version"], "1.0.0");
    assert_eq!(current.metadata().unwrap().ino(), inode);
    assert_eq!(json_success(install(&new, false))["version"], "2.0.0");
    let alias = home.join(".machineroom");
    assert_eq!(alias.canonicalize().unwrap(), current);
    assert!(
        fs::read_to_string(current.join(".cursor/hooks.json"))
            .unwrap()
            .contains(&format!("{}/.cursor/hooks/start.py", current.display()))
    );
    let result = mr(home)
        .env("XDG_DATA_HOME", &data)
        .arg("rollback")
        .output()
        .unwrap();
    assert_eq!(json_success(result)["version"], "1.0.0");
    file(&new.join("skills/example/SKILL.md"), "modified");
    assert_eq!(install(&new, false).status.code(), Some(1));
    assert_eq!(
        fs::read_to_string(alias.join("skills/example/SKILL.md")).unwrap(),
        "1.0.0"
    );
}

#[test]
fn remote_install_requires_checksum_and_attestation_before_publication() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let source = root.join("source");
    fixture(&source, "1.0.0");
    let archive_name = "machineroom-1.0.0.tar.gz";
    let archive = root.join(archive_name);
    let mut tar = tar::Builder::new(GzEncoder::new(
        File::create(&archive).unwrap(),
        Compression::fast(),
    ));
    tar.append_dir_all("machineroom-1.0.0", &source).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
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
    /usr/bin/touch "$FIXTURE/attestation-checked"
    [ "$APPROVED" = true ]
    ;;
  *) exit 3 ;;
esac
"#,
    );
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();
    let install = |approved| {
        mr(root)
            .env("PATH", root.join("bin"))
            .env("FIXTURE", root)
            .env("APPROVED", approved)
            .args(["install", "--version", "1.0.0"])
            .output()
            .unwrap()
    };
    let sums = root.join("SHA256SUMS");
    file(&sums, &format!("{}  {archive_name}\n", "0".repeat(64)));
    assert_eq!(install("true").status.code(), Some(1));
    assert!(!root.join("attestation-checked").exists());
    let bytes = fs::read(&archive).unwrap();
    file(
        &sums,
        &format!("{:x}  {archive_name}\n", Sha256::digest(bytes)),
    );
    assert_eq!(install("false").status.code(), Some(1));
    assert!(root.join("attestation-checked").exists());
    assert!(!root.join(".machineroom").exists());
    assert_eq!(json_success(install("true"))["version"], "1.0.0");
    let newer = root.join("newer");
    fixture(&newer, "2.0.0");
    assert_eq!(
        json_success(
            mr(root)
                .args(["install", "--source"])
                .arg(newer)
                .output()
                .unwrap()
        )["version"],
        "2.0.0"
    );
    let sync = |allow_downgrade| {
        let mut cmd = mr(root);
        cmd.env("PATH", root.join("bin"))
            .env("FIXTURE", root)
            .env("APPROVED", "true")
            .args(["runtime-sync", "--latest"]);
        if allow_downgrade {
            cmd.arg("--allow-downgrade");
        }
        cmd.output().unwrap()
    };
    let denied = sync(false);
    assert_eq!(denied.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&denied.stdout).contains("newer than latest"));
    assert_eq!(json_success(sync(true))["version"], "1.0.0");
}

/// Registry matching one fixture skill (`skills/<name>/SKILL.md` only).
fn registry_fixture(skill_md: &str, name: &str, version: &str, description: &str) -> String {
    let digest = Sha256::digest(skill_md.as_bytes());
    format!(
        "schema_version: 1\nskills:\n  - name: {name}\n    version: {version}\n    description: {description}\n    domain: role\n    type: atomic\n    compatibility: cursor, pi\n    keywords: []\n    entry: skills/{name}/SKILL.md\n    files:\n      - path: SKILL.md\n        sha256: {digest:x}\n        mode: '100644'\n"
    )
}

fn catalog_markers() -> &'static str {
    "<!-- SKILL-INDEX:START -->\n| Skill | Domain | Description |\n| --- | --- | --- |\n| `example` | role | Fixture skill |\n<!-- SKILL-INDEX:END -->\n"
}

fn validate_catalog(root: &Path, check: bool) -> Output {
    let mut cmd = mr(root);
    cmd.args(["validate", "--json", "--root"]).arg(root);
    if check {
        cmd.arg("--check-index");
    }
    cmd.output().unwrap()
}

#[test]
fn validate_catalog_reports_drift_without_rewriting_in_check_mode() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let skill = "---\nname: example\ndescription: Fixture skill\nmetadata:\n  domain: role\n---\n# Example\n";
    file(&root.join("skills/example/SKILL.md"), skill);
    file(
        &root.join("skills/registry.yaml"),
        &registry_fixture(skill, "example", "''", "Fixture skill"),
    );
    file(&root.join("README.md"), catalog_markers());
    file(&root.join("docs/TAXONOMY.md"), catalog_markers());
    let index = root.join("skill-index.json");
    assert_eq!(validate_catalog(root, true).status.code(), Some(1));
    assert!(!index.exists());
    assert_eq!(json_success(validate_catalog(root, false))["skills"], 1);
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));
    file(&index, "stale");
    assert_eq!(validate_catalog(root, true).status.code(), Some(1));
    assert_eq!(fs::read_to_string(index).unwrap(), "stale");
}

#[test]
fn validate_catalog_reports_registry_drift_without_rewriting_it() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let skill = "---\nname: example\ndescription: Fixture skill\nmetadata:\n  version: 0.1.0\n  domain: role\n---\n# Example\n";
    file(&root.join("skills/example/SKILL.md"), skill);
    let registry = registry_fixture(skill, "example", "0.1.0", "Fixture skill");
    file(&root.join("skills/registry.yaml"), &registry);
    file(&root.join("README.md"), catalog_markers());
    file(&root.join("docs/TAXONOMY.md"), catalog_markers());
    assert_eq!(json_success(validate_catalog(root, false))["skills"], 1);
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));

    // Frontmatter bumped without regenerating the registry.
    file(
        &root.join("skills/example/SKILL.md"),
        &skill.replace("0.1.0", "0.2.0"),
    );
    let output = validate_catalog(root, true);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[catalog] registry desincronizado"), "{stdout}");
    assert!(stdout.contains("example: version"), "{stdout}");
    assert_eq!(
        fs::read_to_string(root.join("skills/registry.yaml")).unwrap(),
        registry
    );

    // Restored registry passes again; a new file in the tree is drift.
    file(
        &root.join("skills/example/SKILL.md"),
        skill,
    );
    assert_eq!(validate_catalog(root, true).status.code(), Some(0));
    file(
        &root.join("skills/example/references/notes.md"),
        "extra\n",
    );
    let output = validate_catalog(root, true);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("registry desincronizado"), "{stdout}");
    assert!(stdout.contains("references/notes.md"), "{stdout}");
}
