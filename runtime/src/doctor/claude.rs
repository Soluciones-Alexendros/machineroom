//! Claude Code diagnostics on a native `mr install --harness claude-code` tree.
//!
//! Level A checks that the recorded MCP and hook merges left foreign settings
//! intact. Level B asks the `claude` binary to load the project (`--init-only`)
//! and reads the project skill count from its debug log. Level C runs the
//! installed `shell-gate` hook. A missing `claude` binary is `not_run`.

use super::{Skills, check};
use crate::{read_json, surface};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn checks(repo: &Path, names: &Skills, native: bool, home: &Path) -> Vec<Value> {
    let mut checks = vec![settings_check(repo)];
    if native {
        checks.push(native_discovery(repo, names, home));
    }
    checks.push(policy_check(repo));
    checks
}

fn manifest(repo: &Path) -> Option<Value> {
    let path = repo.join(".claude").join(crate::harness::install::MANIFEST);
    path.is_file().then(|| read_json(&path).ok()).flatten()
}

fn settings_check(repo: &Path) -> Value {
    let report = |outcome, detail: String| check("claude-code-settings", "A", outcome, detail);
    let Some(manifest) = manifest(repo) else {
        return report(
            "not_applicable",
            "no native claude-code install manifest".into(),
        );
    };
    let records = manifest["settings"].as_array().cloned().unwrap_or_default();
    if records.is_empty() {
        return report("fail", "claude settings merge missing from manifest".into());
    }
    let mut verified = 0usize;
    for record in &records {
        let Some(path) = record["path"].as_str().map(PathBuf::from) else {
            return report("fail", "settings path missing".into());
        };
        let owned = record["owned"].as_str().unwrap_or("");
        let Ok(text) = fs::read_to_string(&path) else {
            return report("fail", format!("missing settings file: {}", path.display()));
        };
        if !surface::claude_owned_present(&text, owned) {
            return report(
                "fail",
                format!("owned settings key missing in {}", path.display()),
            );
        }
        // `~/.claude.json` is Claude Code's live state file (projects, counters,
        // other MCP servers): it changes on every session, so its foreign keys
        // cannot be pinned by digest. Only the owned key is checked there.
        if path.file_name().is_some_and(|name| name == ".claude.json") {
            verified += 1;
            continue;
        }
        match surface::foreign_digest(&text, owned) {
            Ok(digest) if digest == record["foreign_sha256"].as_str().unwrap_or("") => {
                verified += 1;
            }
            Ok(_) => {
                return report(
                    "fail",
                    format!(
                        "foreign settings overwritten or drifted: {}",
                        path.display()
                    ),
                );
            }
            Err(error) => return report("fail", error.to_string()),
        }
    }
    report(
        "pass",
        format!("{verified} settings merges keep foreign keys"),
    )
}

fn binary(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter_map(|dir| {
            let file = dir.join(name);
            let info = file.metadata().ok()?;
            (info.is_file() && info.permissions().mode() & 0o111 != 0).then_some(file)
        })
        .next()
}

fn native_discovery(repo: &Path, names: &Skills, home: &Path) -> Value {
    let report =
        |outcome, detail: String| check("claude-code-native-discovery", "B", outcome, detail);
    let Some(binary) = binary("claude") else {
        return report("not_run", "claude binary not on PATH".into());
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let log = home.join(format!("mr-claude-discovery-{stamp}.log"));
    let output = Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", "60s"])
        .arg(&binary)
        .args(["--init-only", "--debug-file"])
        .arg(&log)
        .current_dir(repo)
        .env("HOME", home)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            let _ = fs::remove_file(&log);
            return report("not_run", error.to_string());
        }
    };
    let text = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_file(&log);
    if !output.status.success() {
        return report(
            "blocked",
            format!(
                "claude --init-only exited {}: {}",
                output.status.code().unwrap_or(1),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        );
    }
    let expected = repo.join(".claude/skills");
    let same = |path: &str| {
        let path = path.trim();
        Path::new(path)
            .canonicalize()
            .ok()
            .zip(expected.canonicalize().ok())
            .is_some_and(|(loaded, wanted)| loaded == wanted)
            || path == expected.to_string_lossy()
    };
    // A user install (`--user`, repo = HOME) is loaded as `user=`, not as a
    // project directory: Claude reports `project=[]` when started from HOME.
    let user_dir = text.lines().find_map(|line| {
        let start = line.find("user=")? + "user=".len();
        let rest = &line[start..];
        let end = rest.find(", project=").unwrap_or(rest.len());
        Some(rest[..end].to_owned())
    });
    let scope = if user_dir.as_deref().is_some_and(same) {
        "user"
    } else {
        "project"
    };
    if scope == "project" {
        let loaded_from = text.lines().find_map(|line| {
            let start = line.find("project=[")? + "project=[".len();
            let end = line[start..].find(']')? + start;
            Some(line[start..end].to_owned())
        });
        let Some(project) = loaded_from else {
            return report(
                "blocked",
                "claude discovery log did not report the project skills directory".into(),
            );
        };
        if !project.split(',').any(same) {
            return report(
                "fail",
                format!(
                    "claude loaded project skills from {project}, expected {}",
                    expected.to_string_lossy()
                ),
            );
        }
    }
    let Some(count) = text.lines().find_map(|line| skill_count(line, scope)) else {
        return report(
            "blocked",
            format!("claude discovery log did not report the {scope} skill count"),
        );
    };
    if count < names.len() {
        return report(
            "fail",
            format!(
                "claude discovered {count} {scope} skills, catalog has {}",
                names.len()
            ),
        );
    }
    report(
        "pass",
        format!("{count} {scope} skills discovered by claude --init-only"),
    )
}

/// Count from `Loaded N unique skills (..., user: N, project: N, ...)`.
fn skill_count(line: &str, scope: &str) -> Option<usize> {
    if !line.contains("unique skills") {
        return None;
    }
    let marker = format!("{scope}: ");
    let start = line.find(&marker)? + marker.len();
    let digits: String = line[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn policy_check(repo: &Path) -> Value {
    let report = |outcome, detail: String| check("claude-code-shell-gate", "C", outcome, detail);
    let Some(manifest) = manifest(repo) else {
        return report(
            "not_applicable",
            "no native claude-code install manifest".into(),
        );
    };
    if manifest["components"].as_str() != Some("full") {
        return report(
            "not_applicable",
            "shell gate is installed only with --components full".into(),
        );
    }
    let settings = repo.join(".claude/settings.json");
    let Ok(text) = fs::read_to_string(&settings) else {
        return report("fail", "missing .claude/settings.json".into());
    };
    let Ok(document) = serde_json::from_str::<Value>(&text) else {
        return report("fail", "settings.json is not JSON".into());
    };
    let Some(handler) = shell_gate_handler(&document) else {
        return report("fail", "installed shell-gate handler missing".into());
    };
    let command = handler["command"].as_str().unwrap_or("");
    let args: Vec<String> = handler["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|arg| arg.as_str().map(str::to_owned))
        .collect();
    if command.is_empty() || args.is_empty() {
        return report("fail", "installed shell-gate handler is incomplete".into());
    }
    for (label, shell, expect, code) in [
        ("allow", "git status", "allow", 0),
        ("deny", "apt-get upgrade", "deny", 2),
        ("ask", "curl https://example.com", "ask", 0),
    ] {
        match run_gate(repo, command, &args, shell) {
            Ok((exit, decision)) if decision == expect && exit == code => {}
            Ok((exit, decision)) => {
                return report(
                    "fail",
                    format!("{label}: decision={decision} exit={exit}, expected {expect}/{code}"),
                );
            }
            Err(error) => return report("fail", format!("{label}: {error}")),
        }
    }
    report(
        "pass",
        "installed shell-gate allow/deny/ask matches the claude protocol".into(),
    )
}

fn shell_gate_handler(document: &Value) -> Option<Value> {
    document["hooks"]["PreToolUse"]
        .as_array()?
        .iter()
        .flat_map(|group| group["hooks"].as_array().into_iter().flatten())
        .find(|handler| {
            handler["args"] == serde_json::json!(["hook", "shell-gate", "--protocol", "claude"])
        })
        .cloned()
}

fn run_gate(
    repo: &Path,
    command: &str,
    args: &[String],
    shell: &str,
) -> std::result::Result<(i32, String), String> {
    let payload = format!(
        r#"{{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":{}}}}}"#,
        serde_json::to_string(shell).unwrap_or_else(|_| "\"\"".into())
    );
    let mut child = Command::new(command)
        .args(args)
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    child
        .stdin
        .take()
        .ok_or("shell-gate stdin missing")?
        .write_all(payload.as_bytes())
        .map_err(|error| error.to_string())?;
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    let decision = parsed["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    Ok((output.status.code().unwrap_or(-1), decision))
}
