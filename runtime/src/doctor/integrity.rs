//! Runtime manifest digest verification for the unified doctor.
use super::check;
use serde_json::{Value, json};
use std::path::Path;

/// Verify the installed runtime digest when the source or the home runtime is a release.
pub(super) fn digest(source: &Path, home: &Path) -> (Value, Value) {
    let home_runtime = home.join(".machineroom");
    let (root, scope) = if source.join(".runtime-manifest.json").is_file() {
        (source.to_owned(), "runtime")
    } else if home_runtime.join(".runtime-manifest.json").is_file() {
        (home_runtime, "home-runtime")
    } else {
        return (
            json!({
                "verified": false, "scope": "checkout", "value": null,
                "expected": null, "version": null
            }),
            check(
                "runtime-digest",
                "contract",
                "not_applicable",
                "checkout has no runtime manifest",
            ),
        );
    };
    verify(&root, scope)
}

fn verify(root: &Path, scope: &str) -> (Value, Value) {
    let manifest = match crate::read_json(&root.join(".runtime-manifest.json")) {
        Ok(manifest) => manifest,
        Err(error) => {
            return (
                json!({
                    "verified": false, "scope": scope, "value": null,
                    "expected": null, "version": null
                }),
                check(
                    "runtime-digest",
                    "contract",
                    "fail",
                    format!("cannot read runtime manifest: {error}"),
                ),
            );
        }
    };
    let version = manifest["version"].as_str().map(str::to_owned);
    let expected = manifest["digest"].as_str().map(str::to_owned);
    if manifest["schema_version"].as_u64() != Some(1) {
        return failure(scope, version, expected, "unsupported runtime manifest");
    }
    let observed = match crate::runtime_digest(root) {
        Ok(digest) => digest,
        Err(error) => {
            return failure(
                scope,
                version,
                expected,
                &format!("cannot hash runtime: {error}"),
            );
        }
    };
    let Some(expected) = expected else {
        return failure(
            scope,
            version,
            None,
            "runtime manifest is missing its digest",
        );
    };
    let verified = observed == expected;
    let detail = format!(
        "digest={observed} expected={expected} version={}",
        version.as_deref().unwrap_or("missing")
    );
    (
        json!({
            "verified": verified, "scope": scope, "value": observed,
            "expected": expected, "version": version
        }),
        check(
            "runtime-digest",
            "contract",
            if verified { "pass" } else { "fail" },
            detail,
        ),
    )
}

fn failure(
    scope: &str,
    version: Option<String>,
    expected: Option<String>,
    detail: &str,
) -> (Value, Value) {
    (
        json!({
            "verified": false, "scope": scope, "value": null,
            "expected": expected, "version": version
        }),
        check("runtime-digest", "contract", "fail", detail),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn verified_digest_passes_and_tampering_fails() {
        let root = std::env::temp_dir().join(format!("mr-doctor-digest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("skills/demo")).unwrap();
        fs::write(root.join("skills/demo/SKILL.md"), "---\nname: demo\n---\n").unwrap();
        fs::write(root.join("package.json"), "{\"version\":\"1.2.3\"}").unwrap();
        let observed = crate::runtime_digest(&root).unwrap();
        fs::write(
            root.join(".runtime-manifest.json"),
            serde_json::to_vec(&json!({
                "schema_version": 1, "version": "1.2.3",
                "digest": observed, "origin": "test"
            }))
            .unwrap(),
        )
        .unwrap();
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let (report, check) = digest(&root, &home);
        assert_eq!(report["verified"], true);
        assert_eq!(report["scope"], "runtime");
        assert_eq!(check["outcome"], "pass");
        assert!(check["detail"].as_str().unwrap().contains("digest="));

        fs::write(root.join("package.json"), "{\"version\":\"1.2.4\"}").unwrap();
        let (report, check) = digest(&root, &home);
        assert_eq!(report["verified"], false);
        assert_eq!(check["outcome"], "fail");
        fs::remove_dir_all(root).unwrap();
    }
}
