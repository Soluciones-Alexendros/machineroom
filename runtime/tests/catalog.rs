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

/// Fixture with both documented tables and a registry in sync.
fn synced() -> tempfile::TempDir {
    let root = fixture(Some("1.2.3"));
    let path = root.path();
    fs::create_dir(path.join("docs")).unwrap();
    let doc = "# Doc\n<!-- SKILL-INDEX:START -->\n<!-- SKILL-INDEX:END -->\nafter\n";
    fs::write(path.join("README.md"), doc).unwrap();
    fs::write(path.join("docs/TAXONOMY.md"), doc).unwrap();
    fs::write(path.join("skills/demo/run.sh"), "#!/bin/sh\n").unwrap();
    let digest = |name: &str| {
        let bytes = fs::read(path.join("skills/demo").join(name)).unwrap();
        format!(
            "{:x}",
            sha2::Digest::finalize(<sha2::Sha256 as sha2::Digest>::new_with_prefix(bytes))
        )
    };
    let registry = serde_json::json!({"schema_version": 1, "skills": [{
        "name": "demo", "version": "1.0.0",
        "description": "Demo skill. Use when testing. Not for production.",
        "domain": "role", "type": "atomic", "compatibility": "cursor, pi", "keywords": [],
        "entry": "skills/demo/SKILL.md",
        "files": [
            {"path": "SKILL.md", "sha256": digest("SKILL.md"), "mode": "100644"},
            {"path": "run.sh", "sha256": digest("run.sh"), "mode": "100644"}
        ]
    }]});
    fs::write(path.join("skills/registry.yaml"), registry.to_string()).unwrap();
    let report = catalog::sync(path).unwrap();
    assert_eq!(report["outcome"], "pass", "{report}");
    root
}

fn errors(root: &Path) -> String {
    let report = catalog::validate(root, true).unwrap();
    assert_eq!(
        report["outcome"] == "pass",
        report["errors"].as_array().unwrap().is_empty()
    );
    report["errors"].to_string()
}

#[test]
fn sync_writes_the_tables_and_keeps_the_rest_of_the_document() {
    let root = synced();
    assert_eq!(errors(root.path()), "[]");
    let readme = fs::read_to_string(root.path().join("README.md")).unwrap();
    assert!(readme.starts_with("# Doc\n") && readme.ends_with("\nafter\n"));
    assert!(readme.contains("| `demo` | role | Demo skill."), "{readme}");
    // Run-time residue is not part of the skill.
    let cache = root.path().join("skills/demo/__pycache__");
    fs::create_dir(&cache).unwrap();
    fs::write(cache.join("x.pyc"), "x").unwrap();
    fs::write(root.path().join("skills/demo/run.log"), "x").unwrap();
    assert_eq!(errors(root.path()), "[]");
}

#[test]
fn check_names_each_kind_of_drift() {
    let root = synced();
    let path = root.path();
    let registry = path.join("skills/registry.yaml");
    let original: Value = serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
    for (pointer, value, expected) in [
        (
            "/schema_version",
            Value::from(2),
            "schema_version esperado 1, encontrado 2",
        ),
        (
            "/skills/0/name",
            Value::from("otra"),
            "faltan: [demo]; sobran: [otra]",
        ),
        (
            "/skills/0/domain",
            Value::from("web"),
            "demo: domain distinto",
        ),
        (
            "/skills/0/files/1/mode",
            Value::from("100755"),
            "fichero run.sh ausente",
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        fs::write(&registry, changed.to_string()).unwrap();
        assert!(errors(path).contains(expected), "{}", errors(path));
    }
    let mut extra = original.clone();
    let file = serde_json::json!({"path": "zz", "sha256": "0", "mode": "100644"});
    extra["skills"][0]["files"]
        .as_array_mut()
        .unwrap()
        .push(file);
    fs::write(&registry, extra.to_string()).unwrap();
    assert!(errors(path).contains("zz registrado y no derivado"));
    let mut swapped = original.clone();
    swapped["skills"][0]["files"]
        .as_array_mut()
        .unwrap()
        .reverse();
    fs::write(&registry, swapped.to_string()).unwrap();
    assert!(errors(path).contains("files distinto"));
    fs::write(&registry, "a: [").unwrap();
    assert!(errors(path).contains("ilegible"));
    fs::remove_file(&registry).unwrap();
    assert!(errors(path).contains("falta skills/registry.yaml"));
    fs::write(&registry, original.to_string()).unwrap();

    fs::write(path.join("README.md"), "sin marcas\n").unwrap();
    assert!(errors(path).contains("README.md sin"));
    assert!(catalog::write_docs(path).is_err());
    fs::remove_file(path.join("docs/TAXONOMY.md")).unwrap();
    assert!(errors(path).contains("falta docs/TAXONOMY.md"));
    fs::write(path.join("skill-index.json"), "{}").unwrap();
    assert!(errors(path).contains("skill-index.json distinto"));
    fs::remove_file(path.join("skill-index.json")).unwrap();
    assert!(errors(path).contains("falta skill-index.json"));
    assert!(
        !path.join("skill-index.json").exists(),
        "a check never writes"
    );
}

#[test]
fn frontmatter_problems_name_the_skill() {
    let root = fixture(Some("1.2.3"));
    let skill = root.path().join("skills/demo/SKILL.md");
    for (text, expected) in [
        ("# Demo\n", "missing YAML frontmatter"),
        (
            "---\nname: other\ndescription: x\n---\n",
            "invalid name or description",
        ),
        (
            "---\nname: demo\ndescription: ' '\n---\n",
            "invalid name or description",
        ),
    ] {
        fs::write(&skill, text).unwrap();
        let error = catalog::index(root.path()).unwrap_err().to_string();
        assert!(error.contains("skills/demo/SKILL.md"), "{error}");
        assert!(error.contains(expected), "{error}");
    }
    fs::remove_dir_all(root.path().join("skills/demo")).unwrap();
    let error = catalog::index(root.path()).unwrap_err().to_string();
    assert!(error.contains("missing or empty"), "{error}");
}

#[test]
fn index_joins_keywords_and_intent_triggers() {
    let root = fixture(Some("1.2.3"));
    let skill = root.path().join("skills/demo/SKILL.md");
    let text = fs::read_to_string(&skill).unwrap();
    fs::write(
        &skill,
        text.replace("  type: atomic", "  type: atomic\n  keywords: uno, , dos"),
    )
    .unwrap();
    let router = root.path().join("tools/skill-router");
    fs::create_dir_all(&router).unwrap();
    fs::write(
        router.join("intent-map.yaml"),
        "intents:\n  a: {patterns: [b, a], skills: [demo]}\n  c: {patterns: [a], skills: [demo, x]}\n",
    )
    .unwrap();
    let index = catalog::index(root.path()).unwrap();
    assert_eq!(
        index["skills"][0]["keywords"],
        serde_json::json!(["uno", "dos"])
    );
    assert_eq!(
        index["skills"][0]["triggers"],
        serde_json::json!(["a", "b"])
    );
}
