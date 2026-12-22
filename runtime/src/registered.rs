use crate::{Result, sandbox};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const REGISTRY: &str = include_str!("../../tools/execution/registry.yaml");
const PROJECT: &str = include_str!("../../templates/harness/project.yaml");
const STATUS: &str = include_str!("../../templates/harness/status.yaml");
const GUEST: &str = "/work";

mod artifacts;
mod operator;
mod review;
mod toolchain;

#[cfg(test)]
mod tests;

const TOOLCHAIN_LIMITS: sandbox::Limits = sandbox::Limits {
    tasks: 64,
    memory_mib: 512,
    cpu_percent: 100,
    timeout_seconds: 120,
};

pub enum Profile {
    Init,
    Artifact,
    Toolchain,
    Operator,
    OperatorRead,
    Blocked(&'static str),
}

fn expected_profile(name: &str) -> Value {
    json!({
        "profile": name, "worktree_access": "write", "network": false, "env": [],
        "tasks_max": 32, "memory_mib": 64, "cpu_percent": 10, "timeout_seconds": 20
    })
}

fn specification(operation: &str) -> Result<Option<Value>> {
    let registry: Value = yaml_serde::from_str(REGISTRY)?;
    if registry["schema_version"] != 2 {
        return Err("native execution requires registry v2".into());
    }
    Ok(registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?
        .iter()
        .filter_map(|tool| tool["operations"].as_array())
        .flatten()
        .find(|entry| entry["id"] == operation)
        .cloned())
}

pub fn operator_preflight(operation: &str) -> Result<Value> {
    let spec = specification(operation)?.ok_or("unknown registered operation")?;
    let profile = spec["sandbox"]["profile"]
        .as_str()
        .ok_or("operation has no operator profile")?;
    operator::preflight(operation, profile, &spec)
}

pub fn verify_review(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    let spec = specification(operation)?.ok_or("unknown registered operation")?;
    if spec["sandbox"]["profile"] != "workspace-review" {
        return Err("operation does not use a workspace review profile".into());
    }
    review::verify(operation, repo, params)
}

pub fn verify_operator(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    operator::verify(operation, repo, params)
}

pub fn profile(operation: &str) -> Result<Option<Profile>> {
    let Some(spec) = specification(operation)? else {
        return Ok(None);
    };
    let sandbox = &spec["sandbox"];
    let profile = sandbox["profile"].as_str().unwrap_or_default();
    let mut expected = expected_profile(profile);
    let destination = artifacts::destination(operation);
    if let Some((directory, extension)) = destination {
        expected["output"] = json!({
            "directory": format!(".machineroom/{directory}"), "extension": extension
        });
    }
    let workspace_permitted = spec["effect"] == "write-workspace"
        && spec["approval_required"] == false
        && spec["snapshot_required"] != true;
    let executable = workspace_permitted && *sandbox == expected;
    let effect = spec["effect"].as_str().unwrap_or_default();
    Ok(Some(match profile {
        "workspace-init" if executable && operation == "init" => Profile::Init,
        "workspace-artifact" if executable && destination.is_some() => Profile::Artifact,
        "workspace-toolchain"
            if workspace_permitted && toolchain::policy(operation).as_ref() == Some(sandbox) =>
        {
            Profile::Toolchain
        }
        "operator-host"
            if spec["approval_required"] == true
                && matches!(effect, "write-workspace" | "mutate-host") =>
        {
            Profile::Operator
        }
        "operator-external"
            if spec["approval_required"] == true && effect == "communicate-external" =>
        {
            Profile::Operator
        }
        _ if effect == "read" && operation == "validate_snapshot" => Profile::OperatorRead,
        "operator-host" => Profile::Blocked("operation requires explicit operator approval"),
        "operator-external" => {
            Profile::Blocked("operation requires an approved external publisher")
        }
        "workspace-toolchain" => {
            Profile::Blocked("operation requires a sandboxed toolchain executor")
        }
        "workspace-review" => Profile::Blocked("operation requires a reviewed change executor"),
        _ => Profile::Blocked("no native sandbox profile for this invocation"),
    }))
}

pub fn artifact_operations() -> Result<Vec<&'static str>> {
    artifacts::DESTINATIONS
        .iter()
        .map(|&(operation, _, _)| match profile(operation)? {
            Some(Profile::Artifact) => Ok(operation),
            _ => Err(format!("invalid registry profile for {operation}").into()),
        })
        .collect()
}

pub fn toolchain_operations() -> Result<Vec<&'static str>> {
    ["local_gates", "red_green", "sbom_generate", "package"]
        .into_iter()
        .filter_map(|operation| match profile(operation) {
            Ok(Some(Profile::Toolchain)) => Some(Ok(operation)),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        })
        .collect()
}

pub fn read_request(input: impl std::io::Read) -> Result<Value> {
    use std::io::Read as _;
    const MAX_REQUEST: u64 = 512 * 1024;
    let mut body = Vec::new();
    input.take(MAX_REQUEST + 1).read_to_end(&mut body)?;
    if body.len() as u64 > MAX_REQUEST {
        return Err("registered request exceeds the input limit".into());
    }
    Ok(serde_json::from_slice(&body)?)
}

pub fn run_init(repo: &Path) -> Result<Value> {
    run("init", repo, &json!({}))
}

pub fn run(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    let Some(profile) = profile(operation)? else {
        return Ok(json!({"outcome": "blocked", "detail": "unknown registered operation"}));
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    eprintln!("machineroom: operation={operation} run={now} event=request");
    let result = run_profile(profile, operation, repo, params).unwrap_or_else(|error| {
        json!({"outcome": "blocked", "operation_id": operation, "detail": error.to_string()})
    });
    eprintln!(
        "machineroom: operation={operation} run={now} event=result outcome={}",
        result["outcome"]
    );
    Ok(result)
}

fn run_profile(profile: Profile, operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    if matches!(profile, Profile::Operator | Profile::OperatorRead) {
        return operator::run(operation, repo, params);
    }
    let limits = match profile {
        Profile::Toolchain => TOOLCHAIN_LIMITS,
        _ => sandbox::WORKSPACE_LIMITS,
    };
    let output_path = match profile {
        Profile::Init | Profile::Toolchain
            if params.as_object().is_some_and(|args| args.is_empty()) =>
        {
            None
        }
        Profile::Init | Profile::Toolchain => {
            return Err("this operation takes no parameters".into());
        }
        Profile::Artifact => Some(artifacts::Request::validate(operation, params)?.relative_path()),
        Profile::Operator | Profile::OperatorRead => {
            return Err("operator execution does not use the workspace sandbox".into());
        }
        Profile::Blocked(detail) => return Err(detail.into()),
    };
    let repo = repo.canonicalize()?;
    if !repo.is_dir() || repo.parent().is_none() {
        return Err(
            "registered execution requires a project directory below the filesystem root".into(),
        );
    }
    let info = repo.metadata()?;
    let identity = format!("{}:{}", info.dev(), info.ino());
    let mr = std::env::current_exe()?.with_file_name("mr");
    let is_toolchain = matches!(profile, Profile::Toolchain);
    let payload = serde_json::to_vec(params)?;
    let mut child = Command::new("/usr/bin/timeout")
        .arg("--kill-after=1s")
        .arg(format!("{}s", limits.timeout_seconds))
        .arg("/usr/bin/systemd-run")
        .args(["--user", "--scope", "--quiet", "--expand-environment=no"])
        .args(limits.properties())
        .arg("--")
        .arg(&mr)
        .arg("__registered-scope")
        .arg(&repo)
        .arg(identity)
        .arg(operation)
        .stdin(if is_toolchain {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .map(|mut input| input.write_all(&payload))
        .transpose();
    let output = child.wait_with_output()?;
    if output.status.success() {
        written?;
    }
    scope_result(operation, &repo, output_path, &output)
}

/// Translate the finished scope into the operation result. A failed scope is `blocked`; a
/// successful export must describe its artifact or the whole operation is an error.
fn scope_result(
    operation: &str,
    repo: &Path,
    artifact: Option<PathBuf>,
    output: &Output,
) -> Result<Value> {
    if !output.status.success() {
        return Ok(json!({
            "outcome": "blocked", "operation_id": operation,
            "detail": String::from_utf8_lossy(&output.stderr).trim(),
            "returncode": output.status.code(),
        }));
    }
    let mut result = json!({"outcome": "succeeded", "operation_id": operation, "repo": repo});
    if let Some(path) = artifact {
        result["artifact"] = json!(path);
    }
    if matches!(operation, "sbom_generate" | "package") {
        let export: Value = serde_json::from_slice(&output.stdout)?;
        for field in ["artifact", "sha256", "bytes"] {
            result[field] = export
                .get(field)
                .ok_or("missing toolchain export field")?
                .clone();
        }
    }
    Ok(result)
}

fn inheritable(file: &File) -> io::Result<i32> {
    let fd = file.as_raw_fd();
    // Both descriptors are owned by this single-threaded helper until overlay setup.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

pub fn run_in_scope(repo: &Path, identity: &str, operation: &str) -> Result<()> {
    let registered = profile(operation)?;
    let limits = match registered {
        Some(Profile::Init | Profile::Artifact) => sandbox::WORKSPACE_LIMITS,
        Some(Profile::Toolchain) => TOOLCHAIN_LIMITS,
        _ => return Err("operation has no executable workspace profile".into()),
    };
    sandbox::check_scope(limits)?;
    let worktree = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(repo)?;
    let info = worktree.metadata()?;
    if identity != format!("{}:{}", info.dev(), info.ino()) {
        return Err("project directory changed before entering the sandbox".into());
    }
    if matches!(registered, Some(Profile::Toolchain)) {
        return toolchain::run_in_scope(&worktree, repo, operation);
    }
    let executable = File::open("/proc/self/exe")?;
    let worktree_fd = inheritable(&worktree)?.to_string();
    let executable_fd = inheritable(&executable)?.to_string();
    let status = Command::new("/usr/bin/bwrap")
        .args(sandbox::BWRAP_ISOLATION)
        .args([
            "--bind-fd",
            &worktree_fd,
            GUEST,
            "--ro-bind-fd",
            &executable_fd,
            "/mr",
        ])
        .args([
            "--chdir",
            GUEST,
            "--",
            "/mr",
            "__registered-guest",
            operation,
        ])
        .status()?;
    if !status.success() {
        return Err(format!("isolated operation exited {status}").into());
    }
    Ok(())
}

fn real_directory(path: &Path) -> Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !path.symlink_metadata()?.is_dir() {
                return Err(format!("expected a real directory: {}", path.display()).into());
            }
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

fn write_if_missing(dir: &Path, name: &str, body: &str) -> Result<()> {
    let dest = dir.join(name);
    match dest.symlink_metadata() {
        Ok(info) if info.is_file() => return Ok(()),
        Ok(_) => return Err(format!("expected a regular file: {}", dest.display()).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let tmp = dir.join(format!(".init-{name}-{timestamp}"));
    let mut file = File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        match fs::hard_link(&tmp, &dest) {
            Ok(()) => Ok(()),
            Err(error)
                if error.kind() == io::ErrorKind::AlreadyExists
                    && dest.symlink_metadata()?.is_file() =>
            {
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    })();
    let cleanup = fs::remove_file(tmp);
    result?;
    Ok(cleanup?)
}

pub fn run_in_guest(operation: &str) -> Result<()> {
    if std::env::current_dir()? != Path::new(GUEST) {
        return Err("isolated execution requires /work as its working directory".into());
    }
    let profile = profile(operation)?;
    if matches!(profile, Some(Profile::Toolchain)) {
        return toolchain::run_in_guest(operation);
    }
    let params = read_request(io::stdin().lock())?;
    sandbox::restrict_workspace(Path::new(GUEST))?;
    match profile {
        Some(Profile::Init) if params.as_object().is_some_and(|args| args.is_empty()) => init(),
        Some(Profile::Artifact) => artifacts::Request::validate(operation, &params)?.publish(),
        _ => Err("operation or parameters are not supported in the workspace sandbox".into()),
    }
}

pub fn publish_toolchain_artifact(operation: &str) -> Result<()> {
    if !matches!(profile(operation)?, Some(Profile::Toolchain)) {
        return Err("operation has no executable toolchain profile".into());
    }
    toolchain::publish_in_guest(operation)
}

fn init() -> Result<()> {
    let state = Path::new(GUEST).join(".machineroom");
    real_directory(&state)?;
    real_directory(&state.join("schemas"))?;
    write_if_missing(&state, "project.yaml", PROJECT)?;
    write_if_missing(&state, "status.yaml", STATUS)?;
    File::open(state)?.sync_all()?;
    File::open(GUEST)?.sync_all()?;
    Ok(())
}
