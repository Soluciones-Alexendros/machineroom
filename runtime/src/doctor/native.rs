use super::{Skills, check};
use crate::Result;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn binary(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter_map(|dir| {
            let file = dir.join(name);
            let info = file.metadata().ok()?;
            (info.is_file() && info.permissions().mode() & 0o111 != 0).then_some(file)
        })
        .next()
}

fn timed(binary: &Path, root: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", "60s"])
        .arg(binary)
        .args(args)
        .current_dir(root)
        .output()
}

fn codex(binary: &Path, root: &Path) -> Result<Value> {
    let mut process = Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", "15s"])
        .arg(binary)
        .arg("app-server")
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        let mut output = BufReader::new(process.stdout.take().ok_or("missing Codex stdout")?);
        let mut input = process.stdin.take().ok_or("missing Codex stdin")?;
        let mut response = |id: u64| -> Result<Value> {
            loop {
                let mut line = String::new();
                if output.read_line(&mut line)? == 0 {
                    return Err("Codex App Server closed stdout".into());
                }
                let message: Value = serde_json::from_str(&line)?;
                if message["id"] == id {
                    if !message["result"].is_object() {
                        return Err("Codex App Server rejected the discovery request".into());
                    }
                    return Ok(message["result"].clone());
                }
            }
        };
        writeln!(
            input,
            "{}",
            json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"machineroom_doctor","title":"Machineroom","version":"1"}}})
        )?;
        input.flush()?;
        response(1)?;
        writeln!(input, "{}", json!({"method":"initialized","params":{}}))?;
        writeln!(
            input,
            "{}",
            json!({"id":2,"method":"skills/list","params":{"cwds":[root],"forceReload":true}})
        )?;
        input.flush()?;
        response(2)
    })();
    let _ = process.wait();
    result
}

pub(super) fn native_discovery(harness: &str, root: &Path, names: &Skills) -> Value {
    let id = format!("{harness}-native-discovery");
    let report = |outcome, detail: String| check(&id, "B", outcome, detail);
    if harness == "opencode" && std::env::var("MR_OPENCODE_NATIVE_OPT_IN").as_deref() != Ok("1") {
        return report("not_run", "MR_OPENCODE_NATIVE_OPT_IN=1 required".into());
    }
    let name = if harness == "grok-build" {
        "grok"
    } else {
        harness
    };
    let Some(binary) = binary(name) else {
        return report(
            "not_run",
            if name == "grok" {
                "grok binary missing".into()
            } else {
                format!("{name} binary not on PATH")
            },
        );
    };
    if harness == "codex" {
        let data = match codex(&binary, root) {
            Ok(data) => data,
            Err(error) => {
                return report("blocked", format!("Codex discovery unavailable: {error}"));
            }
        };
        let Some(items) = data["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| {
                row["cwd"]
                    .as_str()
                    .is_some_and(|cwd| Path::new(cwd) == root)
            })
            .and_then(|row| row["skills"].as_array())
        else {
            return report(
                "blocked",
                "Codex did not report the requested project".into(),
            );
        };
        let mut counts = BTreeMap::new();
        for name in items
            .iter()
            .filter(|item| item["enabled"] != false)
            .filter_map(|item| item["name"].as_str())
        {
            *counts.entry(name).or_insert(0) += 1;
        }
        let missing: Vec<_> = names
            .iter()
            .filter(|name| !counts.contains_key(name.as_str()))
            .collect();
        let duplicates: Vec<_> = names
            .iter()
            .filter(|name| counts.get(name.as_str()).is_some_and(|count| *count > 1))
            .collect();
        if missing.is_empty() && duplicates.is_empty() {
            return report(
                "pass",
                format!("{} catalog skills discovered once", names.len()),
            );
        }
        return report(
            "fail",
            format!("missing={} duplicate={}", repr(&missing), repr(&duplicates)),
        );
    }
    let mut version = String::new();
    let location = format!("location[directory]={}", root.display());
    let server = std::env::var("MR_OPENCODE_NATIVE_SERVER").ok();
    let args = if harness == "opencode" {
        version = timed(&binary, root, &["--version"])
            .ok()
            .map_or_else(String::new, |result| {
                let bytes = if result.stdout.is_empty() {
                    result.stderr
                } else {
                    result.stdout
                };
                String::from_utf8_lossy(&bytes).trim().to_owned()
            });
        if !version.split_whitespace().any(|word| {
            word.trim_start_matches('v')
                .strip_prefix("2.")
                .is_some_and(|suffix| suffix.starts_with(|ch: char| ch.is_ascii_digit()))
        }) {
            return report(
                "blocked",
                format!(
                    "OpenCode V2 required (V1 config differs); version='{}'",
                    version.replace('\'', "\\'")
                ),
            );
        }
        let mut args = Vec::new();
        if let Some(server) = &server {
            args.extend(["--server", server]);
        }
        args.extend(["api", "get", "/api/skill", "--param", &location]);
        args
    } else {
        vec!["inspect", "--json"]
    };
    let output = match timed(&binary, root, &args) {
        Ok(output) => output,
        Err(error) => return report("not_run", error.to_string()),
    };
    if !output.status.success() {
        return if harness == "opencode" {
            report(
                "fail",
                format!(
                    "skill API failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            )
        } else {
            report(
                "not_run",
                format!("grok inspect exited {}", output.status.code().unwrap_or(1)),
            )
        };
    }
    let (array, key) = if harness == "opencode" {
        ("data", "id")
    } else {
        ("skills", "name")
    };
    let data: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let Some(items) = data[array].as_array() else {
        return report("fail", "invalid skill inventory".into());
    };
    let found: Skills = items
        .iter()
        .filter_map(|item| item[key].as_str().map(str::to_owned))
        .collect();
    let missing: Vec<_> = names.difference(&found).collect();
    if missing.is_empty() {
        return report(
            "pass",
            if harness == "opencode" {
                format!(
                    "OpenCode {version}: {} skills, {} catalog ids present",
                    found.len(),
                    names.len()
                )
            } else {
                format!("{} skills discovered", names.len())
            },
        );
    }
    if harness == "opencode" {
        return report(
            "fail",
            format!(
                "missing catalog ids: {}",
                missing
                    .iter()
                    .map(|name| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    if data["projectTrusted"] == false {
        report("blocked", "Grok Build does not trust this project".into())
    } else {
        report("fail", format!("missing skills: {}", repr(&missing)))
    }
}

fn repr(names: &[&String]) -> String {
    format!(
        "[{}]",
        names
            .iter()
            .map(|name| format!("'{name}'"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
