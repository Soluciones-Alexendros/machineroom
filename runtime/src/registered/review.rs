use crate::{
    Result,
    plan_worker::{
        evidence::{artifact_records_digest, validate_completion},
        receipts::uuid,
    },
    read_bounded,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Seek, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};

const MAX_CONTROL: u64 = 4 * 1024 * 1024;
const MAX_PATCH: u64 = 8 * 1024 * 1024;
const OPERATIONS: [&str; 4] = ["integrate", "implement_api", "implement_ui", "refactor"];

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or invalid {name}").into())
}

fn sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hex(value: &Value, size: usize) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() == size
            && text
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn relative(value: &str) -> bool {
    !value.contains('\\')
        && !value.chars().any(char::is_control)
        && value
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".." | ".git"))
}

fn scoped_name(value: &str) -> bool {
    relative(value)
        && !value.contains(['*', '?', '[', ']', '"'])
        && value.split('/').all(|part| {
            !matches!(
                part,
                ".machineroom"
                    | ".autoworkspace"
                    | ".agents"
                    | ".codex"
                    | ".config"
                    | ".aws"
                    | ".ssh"
                    | ".gnupg"
                    | ".kube"
                    | "auth.json"
                    | "mcp-auth.json"
                    | "mcp.json"
                    | "settings.json"
                    | "extensions"
            )
        })
}

fn open_beneath(root: &File, path: &str, flags: i32) -> Result<File> {
    if !relative(path) {
        return Err("invalid confined review path".into());
    }
    let path = CString::new(path)?;
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK | flags) as u64;
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV | libc::RESOLVE_NO_SYMLINKS;
    let descriptor = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            root.as_raw_fd(),
            path.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if descriptor < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(descriptor as i32) })
}

fn read(root: &File, path: &str, max: u64) -> Result<Vec<u8>> {
    read_bounded(open_beneath(root, path, 0)?, max)
}

fn plan_document(bytes: Vec<u8>) -> Result<Value> {
    let source = String::from_utf8(bytes)?;
    let mut lines = source.lines();
    let mut plan = None;
    while let Some(line) = lines.next() {
        if line.trim_end_matches([' ', '\t']) != "```yaml aw-plan" {
            continue;
        }
        if plan.is_some() {
            return Err("expected exactly one aw-plan block".into());
        }
        let mut block = String::new();
        loop {
            let line = lines.next().ok_or("unterminated aw-plan block")?;
            if line.trim_end_matches([' ', '\t']) == "```" {
                break;
            }
            block.push_str(line);
            block.push('\n');
        }
        plan = Some(serde_json::to_value(yaml_serde::from_str::<
            yaml_serde::Value,
        >(&block)?)?);
    }
    plan.ok_or_else(|| "missing aw-plan block".into())
}

fn git(worktree: &Path) -> Command {
    let mut command = Command::new("/usr/bin/timeout");
    command
        .args([
            "--kill-after=1s",
            "10s",
            "/usr/bin/git",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .current_dir(worktree);
    command
}

fn verify_git_base(repo: &Path, revision: &str) -> Result<()> {
    let root = git(repo).args(["rev-parse", "--show-toplevel"]).output()?;
    if !root.status.success() || Path::new(String::from_utf8(root.stdout)?.trim_end()) != repo {
        return Err("review target must be the Git worktree root".into());
    }
    let head = git(repo).args(["rev-parse", "--verify", "HEAD"]).output()?;
    if !head.status.success() || String::from_utf8(head.stdout)?.trim_end() != revision {
        return Err("review base revision differs from Git HEAD".into());
    }
    Ok(())
}

fn patch_headers(patch: &[u8]) -> Result<BTreeSet<&str>> {
    let mut files = BTreeSet::new();
    let mut current = None;
    let mut in_body = false;
    for line in std::str::from_utf8(patch)?.split_terminator('\n') {
        if let Some(header) = line.strip_prefix("diff --git a/") {
            let (left, right) = header.split_once(" b/").ok_or("ambiguous patch header")?;
            if left != right || !scoped_name(left) || !files.insert(left) {
                return Err("patch requires distinct, non-renamed worktree paths".into());
            }
            current = Some(left);
            in_body = false;
            continue;
        }
        let path = current.ok_or("patch must start with an unquoted Git file header")?;
        if in_body || line.starts_with("@@ ") || line == "GIT binary patch" {
            in_body = true;
            continue;
        }
        if line.starts_with("rename ")
            || line.starts_with("copy ")
            || line.starts_with("similarity index ")
            || line.starts_with("dissimilarity index ")
        {
            return Err("review does not support rename or copy records".into());
        }
        if let Some(value) = line
            .strip_prefix("--- ")
            .or_else(|| line.strip_prefix("+++ "))
        {
            let value = value.strip_suffix('\t').unwrap_or(value);
            let prefix = if line.starts_with("--- ") { "a/" } else { "b/" };
            if value != "/dev/null" && value.strip_prefix(prefix) != Some(path) {
                return Err("patch hunk path differs from the declared file header".into());
            }
        }
        let mode = [
            "new file mode ",
            "deleted file mode ",
            "old mode ",
            "new mode ",
        ]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
        .or_else(|| {
            line.strip_prefix("index ")?
                .split_once(' ')
                .map(|(_, mode)| mode)
        });
        if mode.is_some_and(|mode| !matches!(mode, "100644" | "100755")) {
            return Err("review only supports regular-file patches".into());
        }
    }
    if files.is_empty() {
        return Err("empty reviewed patch".into());
    }
    Ok(files)
}

fn verify_patch_paths(patch: &[u8], files: &BTreeSet<&str>) -> Result<()> {
    if patch_headers(patch)? != *files {
        return Err("patch file list differs from the recorded manifest".into());
    }
    // Git parses the same sealed bytes in a disposable directory. Numstat does not apply the patch.
    let scratch = tempfile::tempdir()?;
    let mut input = tempfile::tempfile_in(scratch.path())?;
    input.write_all(patch)?;
    input.rewind()?;
    let output = git(scratch.path())
        .env(
            "GIT_CEILING_DIRECTORIES",
            scratch.path().parent().ok_or("missing scratch parent")?,
        )
        .args(["apply", "--numstat", "-z", "-"])
        .stdin(Stdio::from(input))
        .output()?;
    if !output.status.success() {
        return Err("Git rejected the recorded patch format".into());
    }
    let output = std::str::from_utf8(&output.stdout)?;
    let parsed = output
        .split_terminator('\0')
        .map(|record| {
            record
                .splitn(3, '\t')
                .nth(2)
                .ok_or("invalid Git patch path")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if parsed.len() != files.len() || parsed.into_iter().collect::<BTreeSet<_>>() != *files {
        return Err("Git patch paths differ from the recorded manifest".into());
    }
    Ok(())
}

struct PatchEvidence {
    patch: Vec<u8>,
    manifest: Value,
    patch_path: String,
}

fn load_artifacts(root: &File, evidence: &Value, task_id: &str) -> Result<PatchEvidence> {
    let artifacts = evidence["artifacts"]
        .as_array()
        .ok_or("missing evidence artifacts")?;
    if !matches!(artifacts.len(), 3 | 4) {
        return Err("expected a receipt-bound patch, manifest and policy".into());
    }
    let mut records = Vec::new();
    let mut snapshot = BTreeMap::new();
    let mut run_dir = None;
    for entry in artifacts {
        let path = field(entry, "path")?;
        let parts: Vec<_> = path.split('/').collect();
        let [".machineroom", "runs", run, name] = parts.as_slice() else {
            return Err("invalid receipt-bound evidence artifact".into());
        };
        if !uuid(run)
            || run_dir
                .replace(*run)
                .is_some_and(|previous| previous != *run)
        {
            return Err("receipt-bound artifacts must belong to one run".into());
        }
        let name = *name;
        let patch = name == format!("{task_id}.patch");
        if !patch
            && name != format!("{task_id}.manifest.json")
            && name != format!("{task_id}.policy.json")
            && name != "integrated.manifest.json"
        {
            return Err("unexpected receipt-bound evidence artifact".into());
        }
        let bytes = read(root, path, if patch { MAX_PATCH } else { MAX_CONTROL })?;
        let digest = sha256(&bytes);
        let observed = json!({"path": path, "sha256": digest, "size": bytes.len(), "type": "file"});
        if *entry != observed {
            return Err(format!("artifact content mismatch: {path}").into());
        }
        if snapshot.insert(name, (path, bytes)).is_some() {
            return Err("duplicate receipt-bound evidence artifact".into());
        }
        records.push(observed);
    }
    if artifact_records_digest(&json!(records))? != field(evidence, "output_digest")? {
        return Err("receipt-bound artifact digest mismatch".into());
    }
    let (patch_path, patch) = snapshot
        .remove(format!("{task_id}.patch").as_str())
        .ok_or("missing receipt-bound patch")?;
    let (_, manifest) = snapshot
        .remove(format!("{task_id}.manifest.json").as_str())
        .ok_or("missing receipt-bound manifest")?;
    let (_, policy) = snapshot
        .remove(format!("{task_id}.policy.json").as_str())
        .ok_or("missing receipt-bound policy")?;
    let policy: Value = serde_json::from_slice(&policy)?;
    if policy["task_id"] != task_id || field(&policy, "harness").is_err() {
        return Err("receipt-bound policy does not match the reviewed task".into());
    }
    Ok(PatchEvidence {
        patch_path: patch_path.to_owned(),
        patch,
        manifest: serde_json::from_slice(&manifest)?,
    })
}

fn write_scope(task: &Value) -> Result<Vec<&str>> {
    let scopes = task["write_scope"]
        .as_array()
        .ok_or("missing task write scope")?;
    if scopes.is_empty() {
        return Err("reviewed change requires a nonempty write scope".into());
    }
    scopes
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|scope| scoped_name(scope.strip_suffix('/').unwrap_or(scope)))
                .ok_or_else(|| "review requires exact file scopes or directory prefixes".into())
        })
        .collect()
}

fn manifest_paths<'a>(manifest: &'a Value, task: &Value) -> Result<BTreeSet<&'a str>> {
    let scopes = write_scope(task)?;
    let declared = manifest["files"]
        .as_array()
        .ok_or("missing patch manifest files")?;
    let hashes = manifest["sha256"]
        .as_object()
        .ok_or("missing patch manifest file digests")?;
    let mut files = BTreeSet::new();
    for item in declared {
        let name = item
            .as_str()
            .filter(|name| scoped_name(name))
            .ok_or("invalid patch path")?;
        let allowed = scopes
            .iter()
            .any(|scope| *scope == name || scope.ends_with('/') && name.starts_with(scope));
        if !allowed || !files.insert(name) {
            return Err(format!("patch path is unapproved or duplicated: {name}").into());
        }
        if !hashes
            .get(name)
            .is_some_and(|value| *value == "deleted" || hex(value, 64))
        {
            return Err(format!("invalid patch manifest digest: {name}").into());
        }
    }
    if files.is_empty() || files.len() != hashes.len() {
        return Err("patch manifest files and digest mapping differ".into());
    }
    Ok(files)
}

// A valid completion receipt binds the reviewed bytes. Only a separate trusted
// approval provider can authorize applying those bytes.
pub(super) fn verify(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    if !OPERATIONS.contains(&operation) {
        return Err("operation does not use a workspace review profile".into());
    }
    if params.as_object().is_none_or(|args| args.len() != 2) {
        return Err("expected task_id and run_id for review".into());
    }
    let task_id = field(params, "task_id")?;
    let run_id = field(params, "run_id")?;
    if task_id.len() > 96
        || !task_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        || !uuid(run_id)
    {
        return Err("invalid review task or run identity".into());
    }
    let repo = repo.canonicalize()?;
    let root = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&repo)?;
    let status_bytes = read(&root, ".machineroom/status.yaml", MAX_CONTROL)?;
    let status: Value = yaml_serde::from_slice(&status_bytes)?;
    let active = &status["active_plan"];
    let revision = field(active, "base_revision")?;
    let plan_path = field(active, "path")?;
    if !hex(&active["base_revision"], 40) {
        return Err("invalid active plan Git revision".into());
    }
    let mut plan = plan_document(read(&root, plan_path, MAX_CONTROL)?)?;
    plan.sort_all_objects();
    let plan_digest = sha256(serde_json::to_vec(&plan)?);
    let plan_id = field(&plan, "plan_id")?;
    if plan["schema_version"] != 1
        || active["digest"] != plan_digest
        || status["plan_digest"] != plan_digest
        || active["plan_id"] != plan_id
        || plan["base_revision"] != revision
    {
        return Err("active plan identity or digest changed".into());
    }
    let tasks = plan["tasks"]
        .as_array()
        .ok_or("invalid active plan tasks")?;
    let mut matching = tasks.iter().filter(|task| task["id"] == task_id);
    let task = matching
        .next()
        .ok_or("task is absent from the active plan")?;
    if task["operation"] != operation || matching.next().is_some() {
        return Err("operation does not match the active plan task".into());
    }
    let state_task = &status["tasks"][task_id];
    let receipt = &status["task_receipts"][format!("{task_id}:{run_id}")];
    let evidence: Value = serde_json::from_slice(&read(
        &root,
        &format!(".machineroom/evidence/{run_id}.json"),
        MAX_CONTROL,
    )?)?;
    if state_task["state"] != "succeeded"
        || state_task["run_id"] != run_id
        || evidence["schema_version"] != 1
        || evidence["outcome"] != "succeeded"
        || evidence["returncode"] != 0
        || evidence["target"] != json!(repo)
        || evidence["phase"] != task["phase"]
        || evidence["operation_id"] != operation
        || evidence["run_id"] != run_id
        || evidence["task_id"] != task_id
        || evidence["plan_id"] != plan_id
        || receipt["plan_id"] != plan_id
        || receipt["plan_digest"] != plan_digest
        || !hex(&evidence["output_digest"], 64)
        || !hex(&evidence["input_digest"], 64)
        || !hex(&evidence["plan_digest"], 64)
        || receipt["output_digest"] != evidence["output_digest"]
        || state_task["output_digest"] != evidence["output_digest"]
    {
        return Err("task does not have a consistent completion receipt".into());
    }
    validate_completion(&evidence)?;
    let artifacts = load_artifacts(&root, &evidence, task_id)?;
    let patch_digest = sha256(&artifacts.patch);
    if artifacts.manifest["task_id"] != task_id
        || artifacts.manifest["base_revision"] != revision
        || artifacts.manifest["patch_sha256"] != patch_digest
    {
        return Err("receipt-bound patch manifest mismatch".into());
    }
    let files = manifest_paths(&artifacts.manifest, task)?;
    verify_patch_paths(&artifacts.patch, &files)?;
    verify_git_base(&repo, revision)?;
    let original = root.metadata()?;
    let current = repo.symlink_metadata()?;
    if (original.dev(), original.ino()) != (current.dev(), current.ino())
        || read(&root, ".machineroom/status.yaml", MAX_CONTROL)? != status_bytes
    {
        return Err("project status changed during review verification".into());
    }
    Ok(json!({
        "outcome": "verified",
        "authorized": false,
        "operation_id": operation,
        "repo": repo,
        "plan_id": plan_id,
        "plan_digest": plan_digest,
        "base_revision": revision,
        "task_id": task_id,
        "run_id": run_id,
        "output_digest": evidence["output_digest"],
        "patch_sha256": patch_digest,
        "patch": artifacts.patch_path,
        "files": files,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const RUN: &str = "12345678-9abc-4def-8123-456789abcdef";
    const WORKSPACE: &str = "87654321-cba9-4fed-8321-fedcba987654";
    const FILE: &str = "src/component.txt";
    const PLAN: &str = "tasks/review.md";

    fn run_git(repo: &Path, args: &[&str]) -> Vec<u8> {
        let output = git(repo).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn json_file(root: &Path, path: &str, data: &Value) -> Vec<u8> {
        let body = serde_json::to_vec(data).unwrap();
        fs::write(root.join(path), &body).unwrap();
        body
    }

    fn fixture() -> (tempfile::TempDir, Value, String) {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path();
        let work = format!(".machineroom/runs/{WORKSPACE}");
        for name in ["src", "tasks", ".machineroom/evidence", &work] {
            fs::create_dir_all(repo.join(name)).unwrap();
        }
        run_git(repo, &["init", "-q"]);
        fs::write(repo.join(FILE), b"base\n").unwrap();
        run_git(repo, &["add", "--", FILE]);
        run_git(
            repo,
            &[
                "-c",
                "user.name=Review Fixture",
                "-c",
                "user.email=review@example.invalid",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "review base",
            ],
        );
        let revision = String::from_utf8(run_git(repo, &["rev-parse", "HEAD"]))
            .unwrap()
            .trim()
            .to_owned();
        fs::write(repo.join(FILE), b"reviewed\n").unwrap();
        let patch = run_git(
            repo,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--binary",
                "HEAD",
                "--",
                FILE,
            ],
        );
        fs::write(repo.join(FILE), b"base\n").unwrap();
        let patch_path = format!("{work}/edit.patch");
        fs::write(repo.join(&patch_path), &patch).unwrap();
        let manifest_path = format!("{work}/edit.manifest.json");
        let manifest = json_file(
            repo,
            &manifest_path,
            &json!({
                "task_id": "edit", "base_revision": revision, "files": [FILE],
                "patch_sha256": sha256(&patch), "sha256": {FILE: sha256(b"reviewed\n")}
            }),
        );
        let policy_path = format!("{work}/edit.policy.json");
        let policy = json_file(
            repo,
            &policy_path,
            &json!({"task_id": "edit", "harness": "fixture"}),
        );
        let mut plan = json!({
            "schema_version": 1, "plan_id": "review-demo", "base_revision": revision,
            "tasks": [{
                "id": "edit", "phase": "IMPLEMENT", "operation": "implement_api",
                "roles": ["role-back"], "depends_on": [], "read_scope": [FILE],
                "write_scope": ["src/"], "artifacts": [FILE],
                "acceptance": ["Update the fixture component"], "verification": ["staged-paths"],
                "on_failure": "stop"
            }]
        });
        plan.sort_all_objects();
        let serialized = serde_json::to_string(&plan).unwrap();
        fs::write(
            repo.join(PLAN),
            format!("# Review\n\n```yaml aw-plan\n{serialized}\n```\n"),
        )
        .unwrap();
        let plan_digest = sha256(serialized);
        let artifacts = json!([
            {"path": patch_path, "size": patch.len(), "sha256": sha256(&patch), "type": "file"},
            {"path": manifest_path, "size": manifest.len(), "sha256": sha256(&manifest), "type": "file"},
            {"path": policy_path, "size": policy.len(), "sha256": sha256(&policy), "type": "file"}
        ]);
        let output = artifact_records_digest(&artifacts).unwrap();
        json_file(
            repo,
            &format!(".machineroom/evidence/{RUN}.json"),
            &json!({
                "schema_version": 1, "outcome": "succeeded", "returncode": 0, "plan_id": "review-demo",
                "task_id": "edit", "run_id": RUN, "operation_id": "implement_api",
                "target": repo.canonicalize().unwrap(), "phase": "IMPLEMENT", "skill": "role-back",
                "input_digest": sha256(b"fixture input"), "output_digest": output,
                "plan_digest": sha256(b"fixture operation"),
                "verifications": [{"kind": "implementation_deliverable", "ok": true}],
                "artifacts": artifacts
            }),
        );
        json_file(
            repo,
            ".machineroom/status.yaml",
            &json!({
                "schema_version": 2, "plan_digest": plan_digest,
                "active_plan": {
                    "path": PLAN, "plan_id": "review-demo", "base_revision": revision, "digest": plan_digest
                },
                "tasks": {"edit": {"state": "succeeded", "run_id": RUN, "output_digest": output}},
                "task_receipts": {(format!("edit:{RUN}")): {
                    "plan_id": "review-demo", "plan_digest": plan_digest, "output_digest": output
                }}
            }),
        );
        (temp, json!({"task_id": "edit", "run_id": RUN}), patch_path)
    }

    #[test]
    fn verifies_stored_review_bytes_without_applying_or_authorizing_the_patch() {
        let (temp, params, patch_path) = fixture();
        let report = verify("implement_api", temp.path(), &params).unwrap();
        assert_eq!(report["outcome"], "verified");
        assert_eq!(report["authorized"], false);
        assert_eq!(report["patch"], patch_path);
        assert_eq!(report["files"], json!([FILE]));
        assert_eq!(fs::read(temp.path().join(FILE)).unwrap(), b"base\n");
    }

    #[test]
    fn rejects_receipt_drift_from_the_patch_or_active_plan() {
        let (temp, params, patch_path) = fixture();
        let repo = temp.path();
        let original = fs::read(repo.join(&patch_path)).unwrap();
        fs::write(repo.join(&patch_path), b"changed").unwrap();
        assert!(
            verify("implement_api", repo, &params)
                .unwrap_err()
                .to_string()
                .contains("artifact content mismatch")
        );
        fs::write(repo.join(&patch_path), original).unwrap();
        let active = fs::read_to_string(repo.join(PLAN)).unwrap();
        fs::write(repo.join(PLAN), active.replace("src/", "other/")).unwrap();
        assert!(
            verify("implement_api", repo, &params)
                .unwrap_err()
                .to_string()
                .contains("active plan identity or digest changed")
        );
    }

    #[test]
    fn refuses_a_review_after_git_head_moves() {
        let (temp, params, _) = fixture();
        let repo = temp.path();
        run_git(
            repo,
            &[
                "-c",
                "user.name=Review Fixture",
                "-c",
                "user.email=review@example.invalid",
                "commit",
                "--allow-empty",
                "--no-gpg-sign",
                "-qm",
                "new base",
            ],
        );
        assert!(
            verify("implement_api", repo, &params)
                .unwrap_err()
                .to_string()
                .contains("review base revision differs from Git HEAD")
        );
    }

    #[test]
    fn rejects_changes_to_paths_outside_scope_and_nonregular_git_changes() {
        let writes = json!({"write_scope": ["src/"]});
        let manifest = json!({"files": ["src-old/component.txt"], "sha256": {
            "src-old/component.txt": sha256(b"changed")
        }});
        assert!(manifest_paths(&manifest, &writes).is_err());
        assert!(!scoped_name("src/mcp.json"));
        assert!(!scoped_name("src/../other"));
        let renamed = b"diff --git a/outside b/inside\nsimilarity index 100%\nrename from outside\nrename to inside\n";
        assert!(patch_headers(renamed).is_err());
        let link = b"diff --git a/linked b/linked\nnew file mode 120000\n";
        assert!(patch_headers(link).is_err());
    }
}
