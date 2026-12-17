//! Process supervision for a single reviewed Grok task.

use crate::{Result, plan_run, registered::REGISTRY};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_STREAM: usize = 4 * 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);

// Keep the Grok subprocess on the same inherited environment contract as
// tools/harness/policy.py. Native saved plans opt into no credential variables.
const CHILD_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TMPDIR",
    "TMP",
    "TEMP",
    "TERM",
    "COLORTERM",
    "NO_COLOR",
    "CI",
    "PWD",
    "XDG_RUNTIME_DIR",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "UV_CACHE_DIR",
    "VIRTUAL_ENV",
    "PYTHONPATH",
    "PYTHONNOUSERSITE",
    "PYTHONUTF8",
    "PYTHONIOENCODING",
    "PYTHONDONTWRITEBYTECODE",
];

pub(crate) struct AdapterResult {
    pub(crate) outcome: &'static str,
    pub(crate) detail: String,
    pub(crate) returncode: i32,
    pub(crate) duration_ms: u64,
    pub(crate) plan_digest: String,
    pub(crate) effect: String,
}

pub(crate) fn resolve() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_else(|| OsString::from("/bin:/usr/bin"));
    std::env::split_paths(&path).find_map(|dir| {
        let candidate = std::path::absolute(dir.join("grok")).ok()?;
        if !candidate.is_file() {
            return None;
        }
        let c_path = CString::new(candidate.as_os_str().as_bytes()).ok()?;
        // Check the real user's execute permission, as shutil.which does.
        (unsafe { libc::access(c_path.as_ptr(), libc::X_OK) } == 0).then_some(candidate)
    })
}

fn operation(task: &Value) -> Result<(String, String)> {
    let registry: Value = yaml_serde::from_str(REGISTRY)?;
    let (tool, spec) = registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?
        .iter()
        .filter_map(|tool| Some((tool, tool["operations"].as_array()?)))
        .flat_map(|(tool, operations)| operations.iter().map(move |spec| (tool, spec)))
        .find(|(_, spec)| spec["id"] == task["operation"])
        .ok_or("unknown operation in reviewed task")?;
    let skill = tool["skill"].as_str().ok_or("operation skill missing")?;
    let effect = spec["effect"].as_str().ok_or("operation effect missing")?;
    if spec["approval_required"] != false
        || spec["snapshot_required"] == true
        || !matches!(effect, "read" | "write-workspace")
    {
        return Err("operation cannot execute in a native saved plan".into());
    }
    Ok((skill.into(), effect.into()))
}

fn packet_json(value: &Value, out: &mut String) -> Result<()> {
    // The existing adapter hashes json.dumps(..., sort_keys=True), including
    // Python's default separators and all non-ASCII code points escaped.
    match value {
        Value::Array(values) => {
            out.push('[');
            for (index, item) in values.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                packet_json(item, out)?;
            }
            out.push(']');
        }
        Value::Object(values) => {
            out.push('{');
            for (index, (key, item)) in values.iter().collect::<BTreeMap<_, _>>().iter().enumerate()
            {
                if index > 0 {
                    out.push_str(", ");
                }
                packet_json(&Value::String((*key).to_owned()), out)?;
                out.push_str(": ");
                packet_json(item, out)?;
            }
            out.push('}');
        }
        value => {
            use std::fmt::Write as _;
            for ch in serde_json::to_string(value)?.chars() {
                if ch < '\u{7f}' {
                    out.push(ch);
                } else {
                    for unit in ch.encode_utf16(&mut [0; 2]) {
                        write!(out, "\\u{unit:04x}")?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn prompt(
    task: &Value,
    plan_id: &str,
    run_id: &str,
    skill: &str,
    effect: &str,
) -> Result<(String, &'static str, String)> {
    let mut packet = String::new();
    packet_json(
        &json!({"task": task, "plan_id": plan_id, "run_id": run_id}),
        &mut packet,
    )?;
    let digest = format!("{:x}", Sha256::digest(packet.as_bytes()));
    let mut prompt =
        format!("Use skill {skill}. Execute exactly this task packet and stop:\n{packet}\n");
    let paths = task["write_scope"]
        .as_array()
        .ok_or("missing task write scope")?;
    if paths.is_empty() {
        prompt.push_str("Read-only: do not create or modify files.\n");
        return Ok((prompt, "plan", digest));
    }
    if effect != "write-workspace" {
        return Err("read-only operation cannot include a write scope".into());
    }
    let paths = paths
        .iter()
        .map(|path| path.as_str().ok_or("invalid task write scope"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    prompt.push_str("Write only these files under the workspace: ");
    prompt.push_str(&paths.join(", "));
    prompt.push('\n');
    Ok((prompt, "acceptEdits", digest))
}

fn set_nonblocking(stream: &impl AsRawFd) -> io::Result<()> {
    let fd = stream.as_raw_fd();
    // The caller owns an open pipe descriptor throughout both calls.
    let result = unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1 {
            return Err(io::Error::last_os_error());
        }
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK)
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn drain(stream: &mut impl Read, captured: &mut Vec<u8>) -> io::Result<bool> {
    let mut buffer = [0; 8192];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(size) if captured.len() + size <= MAX_STREAM => {
                captured.extend_from_slice(&buffer[..size]);
            }
            Ok(_) => {
                return Err(io::Error::other(
                    "Grok output exceeded the per-stream limit",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

struct ProcessGroup(Child);

impl ProcessGroup {
    fn exited(&self) -> io::Result<bool> {
        // Keep the leader unreaped: its PID cannot be recycled before group cleanup.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                self.0.id(),
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if result == -1 {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::Interrupted {
                Ok(false)
            } else {
                Err(error)
            };
        }
        Ok(unsafe { info.si_pid() } != 0)
    }

    fn finish(&mut self) -> io::Result<ExitStatus> {
        // This is the group created below for the single reviewed task.
        let result = unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
        if result == -1 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) {
                return Err(error);
            }
        }
        self.0.wait()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Completion {
    Exited,
    Cancelled,
    TimedOut,
}

struct Run {
    status: ExitStatus,
    stdout: Vec<u8>,
    completion: Completion,
}

fn supervise(command: &mut Command, timeout: Duration, cancelled: &AtomicBool) -> Result<Run> {
    let deadline = Instant::now() + timeout;
    let mut child = ProcessGroup(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()?,
    );
    let capture: Result<_> = (|| {
        let mut stdout = child.0.stdout.take().ok_or("Grok stdout unavailable")?;
        let mut stderr = child.0.stderr.take().ok_or("Grok stderr unavailable")?;
        set_nonblocking(&stdout)?;
        set_nonblocking(&stderr)?;
        let mut output = Vec::new();
        let mut diagnostics = Vec::new();
        loop {
            if cancelled.load(Ordering::Relaxed) {
                break Ok((Completion::Cancelled, output));
            }
            if Instant::now() >= deadline {
                break Ok((Completion::TimedOut, output));
            }
            let stdout_closed = drain(&mut stdout, &mut output)?;
            let stderr_closed = drain(&mut stderr, &mut diagnostics)?;
            if stdout_closed && stderr_closed && child.exited()? {
                break Ok((Completion::Exited, output));
            }
            thread::sleep(POLL_INTERVAL);
        }
    })();
    // Also terminate the group if a stream goes over the cap or a pipe fails.
    let status = child.finish();
    let (completion, stdout) = capture?;
    Ok(Run {
        status: status?,
        stdout,
        completion,
    })
}

fn terminal_reason(stdout: &[u8]) -> Result<&'static str> {
    let mut reason = None;
    for line in std::str::from_utf8(stdout)?
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        if reason.is_some() {
            return Err("Grok emitted output after its terminal event".into());
        }
        let event: Value = serde_json::from_str(line)?;
        match event["type"].as_str() {
            Some("error") => return Err("Grok reported an error event".into()),
            Some("end") => {
                reason = Some(match event["stopReason"].as_str() {
                    Some("end_turn" | "EndTurn") => "end_turn",
                    Some("cancelled" | "Cancelled") => "cancelled",
                    Some(_) => return Err("Grok did not finish normally".into()),
                    None => return Err("Grok terminal event has no stop reason".into()),
                });
            }
            Some(_) => {}
            None => return Err("Grok emitted an event without a type".into()),
        }
    }
    reason.ok_or_else(|| "Grok did not emit a terminal event".into())
}

pub(crate) fn execute(
    binary: &Path,
    worktree: &Path,
    task: &Value,
    plan_id: &str,
    run_id: &str,
    cancelled: &AtomicBool,
) -> Result<AdapterResult> {
    let started = Instant::now();
    let (skill, effect) = operation(task)?;
    let (prompt, permission, plan_digest) = prompt(task, plan_id, run_id, &skill, &effect)?;
    let mut args = vec![
        binary.as_os_str().to_owned(),
        worktree.as_os_str().to_owned(),
        permission.into(),
        prompt.into(),
    ];
    if let Some(model) = std::env::var_os("MR_GROK_MODEL").filter(|model| !model.is_empty()) {
        args.push(model);
    }
    let mut command = plan_run::grok_command(&args, worktree)?;
    command
        .args(["--output-format", "streaming-json"])
        .env_clear();
    for &name in CHILD_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let (outcome, detail, returncode) = if cancelled.load(Ordering::Relaxed) {
        ("cancelled", "cancelled".into(), -libc::SIGKILL)
    } else {
        let run = supervise(&mut command, TIMEOUT, cancelled)?;
        let code = run
            .status
            .code()
            .unwrap_or_else(|| -run.status.signal().unwrap_or(1));
        match run {
            Run {
                completion: Completion::TimedOut,
                ..
            } => (
                "cancelled",
                "timeout; process group killed; reconciliation_required before retry".into(),
                124,
            ),
            Run {
                completion: Completion::Cancelled,
                ..
            } => ("cancelled", "cancelled".into(), code),
            run if !run.status.success() => {
                ("failed", format!("Grok exited with code {code}"), code)
            }
            run => match terminal_reason(&run.stdout) {
                Ok("end_turn") => ("succeeded", "Grok completed the task".into(), code),
                Ok(_) => ("cancelled", "Grok cancelled the turn".into(), code),
                Err(error) => ("failed", error.to_string(), 1),
            },
        }
    };
    Ok(AdapterResult {
        outcome,
        detail,
        returncode,
        duration_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        plan_digest,
        effect,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn task_packet_matches_python_json_and_hash() {
        let task = json!({
            "write_scope": ["doc.md"], "operation": "specify", "acceptance": ["ñ😀"]
        });
        let (prompt, permission, digest) = prompt(
            &task,
            "plan",
            "run",
            "plan-specification",
            "write-workspace",
        )
        .unwrap();
        assert_eq!(permission, "acceptEdits");
        assert_eq!(
            digest,
            "3fc64fb0778a05526420276bc800e10288bbc9ddfd50b9795418411ea7e0eda7"
        );
        assert!(prompt.ends_with("Write only these files under the workspace: doc.md\n"));
    }

    #[test]
    fn terminal_event_is_required_after_a_successful_exit() {
        let temp = tempfile::tempdir().unwrap();
        let grok = temp.path().join("grok");
        let task = json!({"operation":"specify","write_scope":["doc.md"]});
        let stop = AtomicBool::new(false);
        for (stream, expected) in [
            (r#"{"type":"text","data":"done"}"#, "failed"),
            (r#"{"type":"end","stopReason":"max_tokens"}"#, "failed"),
            (r#"{"type":"end","stopReason":"end_turn"}"#, "succeeded"),
        ] {
            let script = format!(
                "#!/bin/sh\nfor arg do last=$arg; done\n[ \"$last\" = streaming-json ] || exit 8\n[ -z \"$MR_FIXTURE_SECRET\" ] || exit 9\nprintf '%s\\n' '{stream}'\n"
            );
            fs::write(&grok, script).unwrap();
            fs::set_permissions(&grok, fs::Permissions::from_mode(0o700)).unwrap();
            let result = execute(&grok, temp.path(), &task, "plan", "run", &stop).unwrap();
            assert_ne!(result.returncode, 8, "wrong fixture arguments");
            assert_ne!(
                result.returncode, 9,
                "child inherited a disallowed variable"
            );
            assert_eq!(result.outcome, expected);
        }
    }

    #[test]
    fn supervision_bounds_output_and_terminates_a_timed_out_group() {
        let mut sleeper = Command::new("/bin/sh");
        sleeper.args(["-c", "exec /usr/bin/sleep 30"]);
        let result = supervise(
            &mut sleeper,
            Duration::from_millis(100),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(result.completion == Completion::TimedOut);
        assert_eq!(result.status.signal(), Some(libc::SIGKILL));

        let oversized = vec![b'x'; MAX_STREAM + 1];
        let error = drain(&mut oversized.as_slice(), &mut Vec::new()).unwrap_err();
        assert!(error.to_string().contains("per-stream limit"));
    }
}
