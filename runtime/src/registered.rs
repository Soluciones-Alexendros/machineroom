use crate::{Result, sandbox};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const REGISTRY: &str = include_str!("../../tools/execution/registry.yaml");
const PROJECT: &str = include_str!("../../templates/harness/project.yaml");
const STATUS: &str = include_str!("../../templates/harness/status.yaml");
const GUEST: &str = "/work";

mod artifacts;

pub enum Profile {
    Init,
    Artifact,
    Blocked(&'static str),
}

fn expected_profile(name: &str) -> Value {
    json!({
        "profile": name, "worktree_access": "write", "network": false, "env": [],
        "tasks_max": 32, "memory_mib": 64, "cpu_percent": 10, "timeout_seconds": 20
    })
}

pub fn profile(operation: &str) -> Result<Option<Profile>> {
    let registry: Value = yaml_serde::from_str(REGISTRY)?;
    if registry["schema_version"] != 2 {
        return Err("native execution requires registry v2".into());
    }
    let spec = registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?
        .iter()
        .filter_map(|tool| tool["operations"].as_array())
        .flatten()
        .find(|entry| entry["id"] == operation);
    let Some(spec) = spec else {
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
    let executable = spec["effect"] == "write-workspace"
        && spec["approval_required"] == false
        && spec["snapshot_required"] != true
        && *sandbox == expected;
    Ok(Some(match profile {
        "workspace-init" if executable && operation == "init" => Profile::Init,
        "workspace-artifact" if executable && destination.is_some() => Profile::Artifact,
        "operator-host" => Profile::Blocked("operation requires an approved host-side executor"),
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
    let output_path = match profile {
        Profile::Init if params.as_object().is_some_and(|args| args.is_empty()) => None,
        Profile::Init => return Err("init takes no parameters".into()),
        Profile::Artifact => Some(artifacts::Request::validate(operation, params)?.relative_path()),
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
    let mut child = Command::new("/usr/bin/timeout")
        .args(["--kill-after=1s", "20s", "/usr/bin/systemd-run"])
        .args(["--user", "--scope", "--quiet", "--expand-environment=no"])
        .args(sandbox::SCOPE_LIMITS)
        .arg("--")
        .arg(&mr)
        .arg("__registered-scope")
        .arg(&repo)
        .arg(identity)
        .arg(operation)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .ok_or("missing sandbox stdin")?
        .write_all(&serde_json::to_vec(params)?);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Ok(json!({
            "outcome": "blocked", "operation_id": operation,
            "detail": String::from_utf8_lossy(&output.stderr).trim(),
            "returncode": output.status.code(),
        }));
    }
    written?;
    let mut result = json!({"outcome": "succeeded", "operation_id": operation, "repo": repo});
    if let Some(path) = output_path {
        result["artifact"] = json!(path);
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
    sandbox::check_effective_scope()?;
    let worktree = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(repo)?;
    let info = worktree.metadata()?;
    if identity != format!("{}:{}", info.dev(), info.ino()) {
        return Err("project directory changed before entering the sandbox".into());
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
    let params = read_request(io::stdin().lock())?;
    sandbox::restrict_workspace(Path::new(GUEST))?;
    match profile {
        Some(Profile::Init) if params.as_object().is_some_and(|args| args.is_empty()) => init(),
        Some(Profile::Artifact) => artifacts::Request::validate(operation, &params)?.publish(),
        _ => Err("operation or parameters are not supported in the workspace sandbox".into()),
    }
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
