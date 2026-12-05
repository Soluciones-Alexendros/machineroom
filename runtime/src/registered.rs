use crate::{Result, sandbox};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const REGISTRY: &str = include_str!("../../tools/execution/registry.yaml");
const PROJECT: &str = include_str!("../../templates/harness/project.yaml");
const STATUS: &str = include_str!("../../templates/harness/status.yaml");
const GUEST: &str = "/work";

fn init_supported() -> Result<()> {
    let registry: Value = yaml_serde::from_str(REGISTRY)?;
    if registry["schema_version"] != 2 {
        return Err("native init requires execution registry v2".into());
    }
    let tools = registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?;
    let declared = tools
        .iter()
        .filter_map(|tool| tool["operations"].as_array())
        .flatten()
        .any(|op| {
            op["id"] == "init"
                && op["effect"] == "write-workspace"
                && op["approval_required"] == false
                && op["snapshot_required"] != true
                && op["sandbox"] == json!({
                    "profile": "workspace-init", "worktree_access": "write", "network": false, "env": [],
                    "tasks_max": 32, "memory_mib": 64, "cpu_percent": 10, "timeout_seconds": 20
                })
        });
    if declared {
        Ok(())
    } else {
        Err("the registry does not permit the native init operation".into())
    }
}

pub fn run_init(repo: &Path) -> Result<Value> {
    init_supported()?;
    let repo = repo.canonicalize()?;
    if !repo.is_dir() || repo.parent().is_none() {
        return Err("init requires a project directory below the filesystem root".into());
    }
    let info = repo.metadata()?;
    let identity = format!("{}:{}", info.dev(), info.ino());
    let mr = std::env::current_exe()?.with_file_name("mr");
    let started = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    eprintln!("machineroom: operation=init run={started} event=request profile=workspace-init");
    let output = Command::new("/usr/bin/timeout")
        .args(["--kill-after=1s", "20s", "/usr/bin/systemd-run"])
        .args(["--user", "--scope", "--quiet", "--expand-environment=no"])
        .args(sandbox::SCOPE_LIMITS)
        .arg("--")
        .arg(&mr)
        .arg("__registered-init-scope")
        .arg(&repo)
        .arg(identity)
        .output();
    let outcome = match output {
        Ok(output) if output.status.success() => json!({
            "outcome": "succeeded", "operation_id": "init", "repo": repo,
        }),
        Ok(output) => json!({
            "outcome": "blocked", "operation_id": "init",
            "detail": String::from_utf8_lossy(&output.stderr).trim(),
            "returncode": output.status.code(),
        }),
        Err(error) => json!({
            "outcome": "blocked", "operation_id": "init", "detail": error.to_string(),
        }),
    };
    eprintln!(
        "machineroom: operation=init run={started} event=result outcome={}",
        outcome["outcome"]
    );
    Ok(outcome)
}

fn inheritable(file: &File) -> io::Result<i32> {
    let fd = file.as_raw_fd();
    // Both descriptors are owned by this single-threaded helper until overlay setup.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

pub fn init_in_scope(repo: &Path, identity: &str) -> Result<()> {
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
        .args([
            "--unshare-user",
            "--unshare-net",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
        ])
        .args([
            "--die-with-parent",
            "--new-session",
            "--disable-userns",
            "--cap-drop",
            "ALL",
            "--clearenv",
        ])
        .args([
            "--bind-fd",
            &worktree_fd,
            GUEST,
            "--ro-bind-fd",
            &executable_fd,
            "/mr",
        ])
        .args(["--chdir", GUEST, "--", "/mr", "__registered-init-guest"])
        .status()?;
    if !status.success() {
        return Err(format!("isolated init exited {status}").into());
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

pub fn init_in_guest() -> Result<()> {
    if std::env::current_dir()? != Path::new(GUEST) {
        return Err("isolated init requires /work as its working directory".into());
    }
    sandbox::restrict_workspace(Path::new(GUEST))?;
    let state = Path::new(GUEST).join(".machineroom");
    real_directory(&state)?;
    real_directory(&state.join("schemas"))?;
    write_if_missing(&state, "project.yaml", PROJECT)?;
    write_if_missing(&state, "status.yaml", STATUS)?;
    File::open(state)?.sync_all()?;
    File::open(GUEST)?.sync_all()?;
    Ok(())
}
