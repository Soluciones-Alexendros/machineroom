//! The catalog index takes its version from `package.json`, never a literal.
use machineroom_runtime::catalog;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

fn package_version(root: &Path) -> String {
    let data: Value =
        serde_json::from_slice(&fs::read(root.join("package.json")).unwrap()).unwrap();
    data["version"].as_str().unwrap().to_owned()
}

fn fixture(version: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    if let Some(version) = version {
        fs::write(
            dir.path().join("package.json"),
            format!("{{\"name\": \"fixture\", \"version\": \"{version}\"}}"),
        )
        .unwrap();
    }
    let skill = dir.path().join("skills/demo");
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: demo\ndescription: Demo skill. Use when testing. Not for production.\nmetadata:\n  domain: role\n  type: atomic\n  language: en\n  version: \"1.0.0\"\n---\n# Demo\n",
    )
    .unwrap();
    dir
}

#[test]
fn index_version_matches_package_json() {
    let root = repo_root();
    let index = catalog::index(&root).unwrap();
    assert_eq!(index["version"], package_version(&root));
    semver::Version::parse(index["version"].as_str().unwrap()).unwrap();
}

#[test]
fn index_reads_the_fixture_version() {
    let root = fixture(Some("12.3.4"));
    let index = catalog::index(root.path()).unwrap();
    assert_eq!(index["version"], "12.3.4");
}

#[test]
fn missing_package_json_is_a_clear_error() {
    let root = fixture(None);
    let error = catalog::index(root.path()).unwrap_err().to_string();
    assert!(error.contains("package.json"), "{error}");
    assert!(error.contains("version"), "{error}");
}

#[test]
fn non_semver_version_is_a_clear_error() {
    let root = fixture(Some("v1"));
    let error = catalog::index(root.path()).unwrap_err().to_string();
    assert!(error.contains("package.json"), "{error}");
    assert!(error.contains("SemVer"), "{error}");
}

#[test]
fn catalog_source_has_no_literal_index_version() {
    let source = fs::read_to_string(repo_root().join("runtime/src/catalog.rs")).unwrap();
    assert!(
        !source.contains("\"version\": \""),
        "catalog.rs must read the index version from package.json"
    );
}

#[test]
fn index_json_is_the_pretty_index_plus_newline() {
    let root = repo_root();
    let text = catalog::index_json(&root).unwrap();
    assert!(text.ends_with("}\n"));
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed, catalog::index(&root).unwrap());
}
