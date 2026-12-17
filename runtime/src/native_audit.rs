//! Native `diagnosticar` and `auditar` routines without Python or an agent.
use crate::{Result, catalog, doctor_fast, router};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const OPERATIONS: &[(&str, &str)] = &[("self_audit", "diagnosticar"), ("repo_scan", "auditar")];

fn operation(id: &str) -> Option<&'static str> {
    OPERATIONS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, operation)| *operation)
}

fn routine(text: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let id = router::routine(text)?;
    Some((id, router::routine_skill(id)?, operation(id)?))
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn generate(
    intention: &str,
    harness: Option<&str>,
    repo: &Path,
    out: Option<&Path>,
) -> Result<u8> {
    let Some((key, skill, operation)) = routine(intention) else {
        eprintln!("blocked: mr plan requiere una intención de diagnosticar o auditar");
        return Ok(3);
    };
    let repo = repo.canonicalize()?;
    let plan = json!({
        "version": 1,
        "repo": repo,
        "intention": intention,
        "routine": operation,
        "harness": harness.unwrap_or("grok-build"),
        "skill": skill,
        "operation": key,
        "execution": "native",
        "approval_required": false,
        "acceptance": match operation {
            "auditar" => "Inventario y comprobación estructural P1 sin modificar el proyecto.",
            _ => "Diagnóstico del runtime instalado y de su catálogo.",
        }
    });
    let content = serde_json::to_string_pretty(&plan)?;
    if let Some(out) = out {
        let parent = out
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        writeln!(file, "{content}")?;
        file.as_file().sync_all()?;
        file.persist_noclobber(out)?;
        File::open(parent)?.sync_all()?;
    }
    println!("{content}");
    Ok(0)
}

fn git_files(repo: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z"])
        .output()?;
    if !output.status.success() {
        return Err("auditar requires a Git repository".into());
    }
    let text = String::from_utf8(output.stdout)?;
    Ok(text
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

fn any_file(repo: &Path, candidates: &[&str]) -> bool {
    candidates
        .iter()
        .any(|relative| repo.join(relative).is_file())
}

fn profile(files: &[String]) -> &'static str {
    if files.iter().any(|path| path == "Cargo.toml") {
        "rust"
    } else if files.iter().any(|path| path == "package.json") {
        "node"
    } else if files.iter().any(|path| path == "pyproject.toml") {
        "python"
    } else if files.iter().any(|path| path == "go.mod") {
        "go"
    } else if files
        .iter()
        .any(|path| path == "pom.xml" || path.starts_with("build.gradle"))
    {
        "java"
    } else if files.iter().any(|path| path.ends_with(".html")) {
        "static"
    } else {
        "unknown"
    }
}

fn check(id: &str, pass: bool, detail: String) -> Value {
    json!({"id": id, "outcome": if pass { "pass" } else { "fail" }, "detail": detail, "required": true})
}

fn audit_checks(repo: &Path, files: &[String]) -> Vec<Value> {
    let readme = any_file(repo, &["README.md", "README.rst", "README.txt"]);
    let agents = any_file(repo, &["AGENTS.md"]);
    let changelog = any_file(repo, &["CHANGELOG.md"]);
    let license = any_file(repo, &["LICENSE", "LICENSE.md", "COPYING"]);
    let architecture = [
        "ARCHITECTURE.md",
        "docs/ARCHITECTURE.md",
        "docs/architecture",
    ]
    .iter()
    .any(|relative| repo.join(relative).exists());
    let ci = files.iter().any(|path| {
        path.starts_with(".github/workflows/")
            && (path.ends_with(".yml") || path.ends_with(".yaml"))
    });
    let security = any_file(repo, &[".github/workflows/security.yml"]);
    let tests = files.iter().any(|path| {
        path.starts_with("tests/") || path.contains("/tests/") || path.contains("_test.")
    });
    let detected = profile(files);
    vec![
        check("readme", readme, "README present".into()),
        check("agents", agents, "AGENTS.md present".into()),
        check("changelog", changelog, "CHANGELOG.md present".into()),
        check("license", license, "license present".into()),
        check(
            "architecture",
            architecture,
            "architecture doc present".into(),
        ),
        check("ci", ci, "CI workflow present".into()),
        check("security", security, "security workflow present".into()),
        check("tests", tests, "test suite present".into()),
        check(
            "profile",
            detected != "unknown",
            format!("profile={detected}"),
        ),
    ]
}

fn state_dir(repo: &Path) -> Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|value| value.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"));
    let name = &digest(repo.to_string_lossy().as_bytes())[..16];
    let directory = base.join("machineroom/audit").join(name);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    fs::set_permissions(&directory, Permissions::from_mode(0o700))?;
    Ok(directory)
}

/// Host findings are private: owner-only, created without following a symlink.
fn private_file(path: &Path, body: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.set_permissions(Permissions::from_mode(0o600))?;
    file.write_all(body)?;
    file.sync_all()?;
    Ok(())
}

fn audit(repo: &Path) -> Result<u8> {
    let repo = repo.canonicalize()?;
    let files = git_files(&repo)?;
    let checks = audit_checks(&repo, &files);
    let pass = checks.iter().all(|check| check["outcome"] == "pass");
    let directory = state_dir(&repo)?;
    let report = json!({
        "schema_version": 1, "repo": repo, "profile": profile(&files),
        "files": files.len(), "checks": checks, "outcome": if pass { "pass" } else { "fail" }
    });
    let json_path = directory.join("scan.json");
    private_file(
        &json_path,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    let mut markdown = format!(
        "# Audit scan\n\nRepo: `{}`\n\nProfile: **{}**\n\n| Check | Outcome | Detail |\n| --- | --- | --- |\n",
        repo.display(),
        report["profile"].as_str().unwrap_or("unknown")
    );
    for check in report["checks"].as_array().into_iter().flatten() {
        markdown.push_str(&format!(
            "| {} | {} | {} |\n",
            check["id"].as_str().unwrap_or_default(),
            check["outcome"].as_str().unwrap_or_default(),
            check["detail"].as_str().unwrap_or_default()
        ));
    }
    let md_path = directory.join("scan.md");
    private_file(&md_path, markdown.as_bytes())?;
    println!(
        "{}",
        json!({"outcome": report["outcome"], "scan_json": json_path, "scan_md": md_path, "checks": report["checks"]})
    );
    Ok(u8::from(!pass))
}

fn diagnose() -> Result<u8> {
    let executable = std::env::current_exe()?.canonicalize()?;
    let runtime = executable
        .parent()
        .and_then(Path::parent)
        .ok_or("cannot locate the installed runtime")?
        .to_path_buf();
    let digest_report = doctor_fast(&runtime);
    let catalog_report = catalog::validate(&runtime, true);
    let digest_pass = digest_report.is_ok();
    let catalog_pass = catalog_report
        .as_ref()
        .is_ok_and(|report| report["outcome"] == "pass");
    let pass = digest_pass && catalog_pass;
    println!(
        "{}",
        json!({
            "outcome": if pass { "pass" } else { "fail" },
            "runtime": runtime,
            "digest": digest_report.map(|report| report["digest"].clone()).unwrap_or(Value::Null),
            "catalog": catalog_report.unwrap_or_else(|error| json!({"outcome": "fail", "detail": error.to_string()})),
        })
    );
    Ok(u8::from(!pass))
}

pub(crate) fn execute(plan: &Value) -> Result<u8> {
    if !verify_plan(plan) {
        return Err("plan routine no longer matches its intention".into());
    }
    let repo = Path::new(plan["repo"].as_str().ok_or("plan has no repo")?);
    match plan["routine"].as_str() {
        Some("auditar") => audit(repo),
        Some("diagnosticar") => diagnose(),
        _ => Err("unsupported native routine".into()),
    }
}

pub(crate) fn verify_plan(plan: &Value) -> bool {
    let Some(intention) = plan["intention"].as_str() else {
        return false;
    };
    let Some((_, _, expected)) = routine(intention) else {
        return false;
    };
    plan["routine"] == expected && plan["execution"] == "native" && plan["version"] == 1
}
