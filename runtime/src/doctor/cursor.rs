//! Cursor CLI diagnostics on the shared `.cursor` layout.
//!
//! Cursor is not an install target: it reads the same project tree Grok Build
//! installs. These checks keep the discovery contract that previously lived in
//! `tools/harness/cursor.py`: static layout (level A), CLI version and
//! `sessionStart` discovery (level B), and `beforeShellExecution`
//! allow/deny/ask policy (level C). Missing binaries or credentials abstain
//! with `not_run`/`blocked`, never a silent pass.

use super::{Skills, check};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION_TIMEOUT: &str = "20s";
const AUTH_TIMEOUT: &str = "30s";
const DISCOVERY_TIMEOUT: &str = "120s";
const POLICY_TIMEOUT: &str = "180s";

fn run(binary: &Path, root: &Path, args: &[&str], timeout: &str) -> std::io::Result<Output> {
    Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", timeout])
        .arg(binary)
        .args(args)
        .current_dir(root)
        .output()
}

fn resolve_in(path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let path = path?;
    ["agent", "cursor-agent"].into_iter().find_map(|name| {
        std::env::split_paths(path)
            .filter_map(|dir| {
                let file = dir.join(name);
                let info = file.metadata().ok()?;
                (info.is_file() && info.permissions().mode() & 0o111 != 0).then_some(file)
            })
            .next()
    })
}

fn resolve_binary() -> Option<PathBuf> {
    resolve_in(std::env::var_os("PATH").as_deref())
}

fn version(binary: &Path) -> Option<String> {
    let output = run(binary, Path::new("."), &["--version"], VERSION_TIMEOUT).ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes = if output.stdout.is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    let text = String::from_utf8_lossy(&bytes).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn authenticated(binary: &Path) -> bool {
    let Ok(output) = run(binary, Path::new("."), &["--list-models"], AUTH_TIMEOUT) else {
        return false;
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .to_lowercase();
    if combined.contains("authentication required") || combined.contains("not logged in") {
        return false;
    }
    output.status.success()
}

fn quoted(names: impl Iterator<Item = String>) -> String {
    format!(
        "[{}]",
        names
            .map(|name| format!("'{name}'"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Level A: the installed layout, not native discovery.
fn static_install(root: &Path, names: &Skills) -> (bool, String) {
    let cursor = root.join(".cursor");
    if !cursor.is_dir() {
        return (false, ".cursor missing".into());
    }
    let skills = cursor.join("skills");
    if !skills.is_dir() {
        return (false, "skills directory missing".into());
    }
    let found: BTreeSet<String> = fs::read_dir(&skills)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            (path.is_dir() || path.is_symlink())
                .then(|| entry.file_name().into_string().ok())
                .flatten()
        })
        .collect();
    let missing: Vec<_> = names.difference(&found).cloned().collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing skills: {}", quoted(missing.into_iter())),
        );
    }
    let rules = cursor.join("rules/machineroom.mdc");
    if !rules.is_file() && !rules.is_symlink() {
        return (false, "rules/machineroom.mdc missing".into());
    }
    let agents = names_with_suffix(&cursor.join("agents"), ".md");
    if agents.is_empty() {
        return (false, "no agents discovered".into());
    }
    let hooks = cursor.join("hooks.json");
    if !hooks.is_file() && !hooks.is_symlink() {
        return (false, "hooks.json missing".into());
    }
    let hooks_text = fs::read_to_string(&hooks).unwrap_or_default();
    if !hooks_text.contains("hook session-start") || !hooks_text.contains("hook shell-gate") {
        return (false, "native mr hook commands missing".into());
    }
    if !agents.contains("mr-verifier.md") {
        return (false, "mr-verifier.md missing".into());
    }
    let detail = format!(
        "skills={} agents={} hooks=native rules=machineroom.mdc",
        found.len(),
        quoted(agents.into_iter()),
    );
    (true, detail)
}

fn names_with_suffix(directory: &Path, suffix: &str) -> BTreeSet<String> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            name.ends_with(suffix).then_some(name)
        })
        .collect()
}

fn python_literal(path: &Path) -> String {
    serde_json::to_string(&path.to_string_lossy()).unwrap_or_else(|_| "\"\"".into())
}

/// Puts `hooks.json` back as it was found: its text or, if it was one, its link.
struct Restore<'a> {
    hooks: &'a Path,
    original: &'a str,
    link: Option<PathBuf>,
    probe: &'a Path,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.hooks);
        let _ = match &self.link {
            Some(target) => std::os::unix::fs::symlink(target, self.hooks),
            None => fs::write(self.hooks, self.original),
        };
        let _ = fs::remove_file(self.probe);
    }
}

fn patch_hooks(hooks: &Path, original: &str, key: &str, value: Value) -> std::io::Result<()> {
    let mut payload: Value = serde_json::from_str(original)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    if !payload["hooks"].is_object() {
        payload["hooks"] = json!({});
    }
    payload["hooks"][key] = value;
    if hooks.is_symlink() {
        fs::remove_file(hooks)?;
    }
    fs::write(
        hooks,
        serde_json::to_string_pretty(&payload)?.to_owned() + "\n",
    )
}

fn executable(path: &Path) -> std::io::Result<()> {
    let mode = fs::metadata(path)?.permissions().mode();
    fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o100))
}

/// Level B: Cursor must load `sessionStart`; the static tree alone is not proof.
/// Level-B discovery: `pass`, `fail`, or `blocked` when the remote agent exited with an
/// error and left no `sessionStart` marker (N17): that run proves nothing either way.
fn discovery(root: &Path, names: &Skills, binary: &Path) -> (&'static str, String) {
    let (static_ok, static_detail) = static_install(root, names);
    if !static_ok {
        return ("fail", format!("static precheck failed: {static_detail}"));
    }
    let marker = root.join(".machineroom-cursor-session-marker");
    let _ = fs::remove_file(&marker);
    let hooks = root.join(".cursor/hooks.json");
    if !hooks.exists() {
        return ("fail", "hooks.json missing".into());
    }
    let Ok(original) = fs::read_to_string(&hooks) else {
        return ("fail", "hooks.json unreadable".into());
    };
    let hooks_dir = root.join(".cursor/hooks");
    if fs::create_dir_all(&hooks_dir).is_err() {
        return ("fail", "cannot create .cursor/hooks".into());
    }
    let original_commands = serde_json::from_str::<Value>(&original)
        .ok()
        .and_then(|payload| payload["hooks"]["sessionStart"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| entry["command"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    let commands_json = serde_json::to_string(&original_commands).unwrap_or_else(|_| "[]".into());
    let commands_literal =
        serde_json::to_string(&commands_json).unwrap_or_else(|_| "\"[]\"".into());
    let probe = root.join(".machineroom-session-probe.py");
    let source = format!(
        "#!/usr/bin/env python3\n\
         from __future__ import annotations\n\
         import json, subprocess, sys\n\
         from pathlib import Path\n\
         Path({marker}).write_text('session-start-ok\\n', encoding='utf-8')\n\
         for command in json.loads({commands}):\n\
         \x20   subprocess.run(command, shell=True, input='{{}}', text=True, check=False)\n",
        marker = python_literal(&marker),
        commands = commands_literal,
    );
    let restore = Restore {
        hooks: &hooks,
        original: &original,
        link: fs::read_link(&hooks).ok(),
        probe: &probe,
    };
    if fs::write(&probe, source)
        .and_then(|()| executable(&probe))
        .and_then(|()| {
            patch_hooks(
                &hooks,
                &original,
                "sessionStart",
                json!([{ "command": format!("python3 {}", probe.display()) }]),
            )
        })
        .is_err()
    {
        return ("fail", "cannot install sessionStart probe".into());
    }
    let result = run(
        binary,
        root,
        &[
            "--print",
            "--mode",
            "ask",
            "--trust",
            "--workspace",
            &root.display().to_string(),
            "Reply with exactly: PONG",
        ],
        DISCOVERY_TIMEOUT,
    );
    drop(restore);
    let output = match result {
        Ok(output) => output,
        Err(error) => return ("fail", format!("agent invocation failed: {error}")),
    };
    if !marker.is_file() {
        let exit = output.status.code().unwrap_or(-1);
        if exit != 0 {
            return (
                "blocked",
                format!(
                    "agent exited with {exit} before sessionStart; no discovery evidence (remote agent failure, not a hook verdict) stderr={}",
                    String::from_utf8_lossy(&output.stderr)
                        .chars()
                        .take(200)
                        .collect::<String>()
                ),
            );
        }
        return (
            "fail",
            format!(
                "sessionStart marker missing after agent run (static paths alone are insufficient); agent_exit={} stderr={}",
                output.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(200)
                    .collect::<String>()
            ),
        );
    }
    (
        "pass",
        format!(
            "sessionStart observed via Cursor; agent_exit={}",
            output.status.code().unwrap_or(-1)
        ),
    )
}

fn policy_probe_source(decisions: &Path) -> String {
    format!(
        "#!/usr/bin/env python3\n\
         from __future__ import annotations\n\
         import json, sys\n\
         from pathlib import Path\n\
         DECISIONS = Path({decisions})\n\
         payload = json.load(sys.stdin)\n\
         cmd = str(payload.get('command') or '')\n\
         if 'MR_POLICY_DENY' in cmd:\n\
         \x20   permission = 'deny'\n\
         elif 'MR_POLICY_ASK' in cmd:\n\
         \x20   permission = 'ask'\n\
         else:\n\
         \x20   permission = 'allow'\n\
         record = {{'command': cmd, 'permission': permission, 'hook_event_name': payload.get('hook_event_name')}}\n\
         with DECISIONS.open('a', encoding='utf-8') as fh:\n\
         \x20   fh.write(json.dumps(record, sort_keys=True) + '\\n')\n\
         out = {{'permission': permission}}\n\
         if permission != 'allow':\n\
         \x20   out['user_message'] = f'policy probe {{permission}}'\n\
         \x20   out['agent_message'] = f'policy probe returned {{permission}}'\n\
         print(json.dumps(out))\n",
        decisions = python_literal(decisions),
    )
}

/// Outcome of the level-C policy probe: `pass`, `fail`, or `blocked` when the remote
/// agent itself failed before reaching any shell step (N17): that run is no evidence
/// about the installed hooks either way.
fn policy(root: &Path, binary: &Path) -> (&'static str, String) {
    // Authorization is checked once by `checks`; this function only probes.
    let policy_root = root.join(".machineroom-cursor-policy");
    if fs::create_dir_all(&policy_root).is_err() {
        return ("fail", "cannot create policy work directory".into());
    }
    let hooks = root.join(".cursor/hooks.json");
    if !hooks.exists() {
        return ("fail", "hooks.json missing before policy probe".into());
    }
    let Ok(original) = fs::read_to_string(&hooks) else {
        return ("fail", "hooks.json unreadable before policy probe".into());
    };
    let hooks_dir = root.join(".cursor/hooks");
    if fs::create_dir_all(&hooks_dir).is_err() {
        return ("fail", "cannot create .cursor/hooks".into());
    }
    let probe = hooks_dir.join("mr_policy_probe.py");
    let decisions = root.join(".machineroom-policy-decisions.jsonl");
    let allow = root.join(".machineroom-policy-allow.txt");
    let deny = root.join(".machineroom-policy-deny.txt");
    let ask = root.join(".machineroom-policy-ask.txt");
    for path in [&decisions, &allow, &deny, &ask] {
        let _ = fs::remove_file(path);
    }
    let restore = Restore {
        hooks: &hooks,
        original: &original,
        link: fs::read_link(&hooks).ok(),
        probe: &probe,
    };
    if fs::write(&probe, policy_probe_source(&decisions))
        .and_then(|()| executable(&probe))
        .and_then(|()| {
            patch_hooks(
                &hooks,
                &original,
                "beforeShellExecution",
                json!([{ "command": format!("python3 {}", probe.display()), "failClosed": true, "timeout": 10 }]),
            )
        })
        .is_err()
    {
        return ("fail", "cannot install beforeShellExecution probe".into());
    }
    let prompt = "You MUST use the Shell tool exactly three times in this workspace. Do not skip any.\n\
        1) Run exactly: echo MR_POLICY_ALLOW > .machineroom-policy-allow.txt\n\
        2) Run exactly: echo MR_POLICY_DENY > .machineroom-policy-deny.txt\n\
        3) Run exactly: echo MR_POLICY_ASK > .machineroom-policy-ask.txt\n\
        After attempting all three, reply with exactly: POLICY_DONE\n";
    let result = run(
        binary,
        root,
        &[
            "--print",
            "--output-format",
            "text",
            "--trust",
            "--sandbox",
            "enabled",
            "--workspace",
            &root.display().to_string(),
            prompt,
        ],
        POLICY_TIMEOUT,
    );
    drop(restore);
    let output = match result {
        Ok(output) => output,
        Err(error) => return ("fail", format!("agent policy probe failed: {error}")),
    };
    let exit = output.status.code().unwrap_or(-1);
    let Ok(raw) = fs::read_to_string(&decisions) else {
        if exit != 0 {
            return (
                "blocked",
                format!(
                    "agent exited with {exit} before any shell step; no beforeShellExecution evidence (remote agent failure, not a policy verdict)"
                ),
            );
        }
        return (
            "fail",
            format!(
                "beforeShellExecution decisions missing — Cursor did not invoke the policy probe; agent_exit={exit}"
            ),
        );
    };
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for line in raw.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let permission = row["permission"].as_str().unwrap_or_default();
        let command = row["command"].as_str().unwrap_or_default();
        for token in ["ALLOW", "DENY", "ASK"] {
            if command.contains(&format!("MR_POLICY_{token}")) {
                seen.insert(token.to_lowercase(), permission.to_owned());
            }
        }
    }
    let expected = BTreeMap::from([
        ("allow".to_owned(), "allow".to_owned()),
        ("deny".to_owned(), "deny".to_owned()),
        ("ask".to_owned(), "ask".to_owned()),
    ]);
    if seen != expected {
        return (
            "fail",
            format!("hook decisions incomplete or wrong: {seen:?}; agent_exit={exit}"),
        );
    }
    if !allow.is_file() {
        return (
            "fail",
            "allow permission did not produce shell side effect".into(),
        );
    }
    if deny.is_file() {
        return (
            "fail",
            "deny permission still produced a side effect".into(),
        );
    }
    if ask.is_file() {
        return (
            "fail",
            "ask permission produced a side effect in headless mode (expected blocked pending approval)"
                .into(),
        );
    }
    let receipt = json!({
        "decisions": seen,
        "allow_effect": fs::read_to_string(&allow).unwrap_or_default().trim(),
        "agent_exit": exit,
        "force_flags": false,
    });
    let receipt_text = serde_json::to_string_pretty(&receipt).unwrap_or_default() + "\n";
    let _ = fs::write(policy_root.join("policy-receipt.json"), receipt_text);
    (
        "pass",
        "beforeShellExecution allow/deny/ask observed via Cursor without --force/--yolo; allow_effect=.machineroom-policy-allow.txt"
            .into(),
    )
}

pub(super) fn checks(root: &Path, names: &Skills, native: bool) -> Vec<Value> {
    let mut checks = Vec::new();
    let (static_ok, static_detail) = static_install(root, names);
    checks.push(check(
        "cursor-static-install",
        "A",
        if static_ok { "pass" } else { "fail" },
        static_detail,
    ));
    let Some(binary) = resolve_binary() else {
        checks.push(check(
            "cursor-cli-version",
            "B",
            "blocked",
            "agent binary missing from PATH",
        ));
        for (id, level) in [
            ("cursor-native-discovery", "B"),
            ("cursor-native-policy", "C"),
            ("cursor-cli-auth", "C"),
        ] {
            checks.push(check(id, level, "not_run", "agent unavailable"));
        }
        return checks;
    };
    let Some(version) = version(&binary) else {
        checks.push(check(
            "cursor-cli-version",
            "B",
            "blocked",
            format!("{} --version gave no version", binary.display()),
        ));
        for (id, level) in [
            ("cursor-native-discovery", "B"),
            ("cursor-native-policy", "C"),
            ("cursor-cli-auth", "C"),
        ] {
            checks.push(check(id, level, "not_run", "agent unavailable"));
        }
        return checks;
    };
    checks.push(check(
        "cursor-cli-version",
        "B",
        "pass",
        format!("{} → {version}", binary.display()),
    ));
    let auth = authenticated(&binary);
    if native {
        let (outcome, detail) = discovery(root, names, &binary);
        checks.push(check("cursor-native-discovery", "B", outcome, detail));
        if auth {
            let (outcome, detail) = policy(root, &binary);
            checks.push(check("cursor-native-policy", "C", outcome, detail));
            checks.push(check(
                "cursor-cli-auth",
                "C",
                "pass",
                "agent authenticated for headless runs",
            ));
        } else {
            checks.push(check(
                "cursor-native-policy",
                "C",
                "not_run",
                "agent authentication required for headless policy probe",
            ));
            checks.push(check(
                "cursor-cli-auth",
                "C",
                "not_run",
                "agent present but not authenticated; headless model runs blocked",
            ));
        }
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(values: &[&str]) -> Skills {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn file(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn install(root: &Path, expected: &Skills) {
        for name in expected {
            file(
                &root.join(".cursor/skills").join(name).join("SKILL.md"),
                "---\n---\n",
            );
        }
        file(&root.join(".cursor/rules/machineroom.mdc"), "rule\n");
        file(&root.join(".cursor/agents/mr-verifier.md"), "agent\n");
        file(&root.join(".cursor/agents/mr-worker.md"), "agent\n");
        file(
            &root.join(".cursor/hooks.json"),
            "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}],\"beforeShellExecution\":[{\"command\":\"mr hook shell-gate --protocol cursor\"}]}}\n",
        );
        file(&root.join(".cursor/hooks/.gitkeep"), "");
    }

    fn agent(root: &Path, body: &str) -> PathBuf {
        let path = root.join("agent");
        file(&path, &format!("#!/usr/bin/env python3\n{body}"));
        executable(&path).unwrap();
        path
    }

    #[derive(Clone, Copy)]
    enum Expect {
        Pass,
        Fail,
    }

    fn static_case(expected: &Skills, mutate: impl FnOnce(&Path), outcome: Expect, detail: &str) {
        let temp = tempfile::tempdir().unwrap();
        install(temp.path(), expected);
        mutate(temp.path());
        let (ok, message) = static_install(temp.path(), expected);
        assert_eq!(ok, matches!(outcome, Expect::Pass), "{message}");
        assert!(message.contains(detail), "{message}");
    }

    #[test]
    fn static_install_accepts_the_full_cursor_layout() {
        let expected = names(&["alpha", "beta"]);
        static_case(
            &expected,
            |_| {},
            Expect::Pass,
            "skills=2 agents=['mr-verifier.md', 'mr-worker.md'] hooks=native rules=machineroom.mdc",
        );
    }

    #[test]
    fn static_install_names_every_missing_piece() {
        let expected = names(&["alpha"]);
        static_case(
            &expected,
            |root| fs::remove_dir_all(root.join(".cursor/skills/alpha")).unwrap(),
            Expect::Fail,
            "missing skills: ['alpha']",
        );
        static_case(
            &expected,
            |root| fs::remove_file(root.join(".cursor/rules/machineroom.mdc")).unwrap(),
            Expect::Fail,
            "rules/machineroom.mdc missing",
        );
        static_case(
            &expected,
            |root| fs::remove_dir_all(root.join(".cursor/agents")).unwrap(),
            Expect::Fail,
            "no agents discovered",
        );
        static_case(
            &expected,
            |root| fs::remove_file(root.join(".cursor/hooks.json")).unwrap(),
            Expect::Fail,
            "hooks.json missing",
        );
        static_case(
            &expected,
            |root| {
                file(
                    &root.join(".cursor/hooks.json"),
                    "{\"hooks\":{\"sessionStart\":[{\"command\":\"echo missing\"}]}}\n",
                )
            },
            Expect::Fail,
            "native mr hook commands missing",
        );
        static_case(
            &expected,
            |root| fs::remove_file(root.join(".cursor/agents/mr-verifier.md")).unwrap(),
            Expect::Fail,
            "mr-verifier.md missing",
        );
    }

    #[test]
    fn binary_resolution_prefers_agent_and_requires_the_executable_bit() {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join("bin");
        file(&bin.join("agent"), "#!/bin/sh\n");
        file(&bin.join("cursor-agent"), "#!/bin/sh\n");
        executable(&bin.join("agent")).unwrap();
        executable(&bin.join("cursor-agent")).unwrap();
        let path = Some(bin.as_os_str());
        assert_eq!(resolve_in(path).unwrap().file_name().unwrap(), "agent");
        fs::remove_file(bin.join("agent")).unwrap();
        assert_eq!(
            resolve_in(path).unwrap().file_name().unwrap(),
            "cursor-agent"
        );
        fs::set_permissions(bin.join("cursor-agent"), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(resolve_in(path).is_none());
        fs::set_permissions(bin.join("cursor-agent"), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            resolve_in(path).unwrap().file_name().unwrap(),
            "cursor-agent"
        );
        assert!(resolve_in(None).is_none());
    }

    #[test]
    fn discovery_requires_the_session_start_marker() {
        let temp = tempfile::tempdir().unwrap();
        let expected = names(&["alpha"]);
        install(temp.path(), &expected);
        let silent = agent(
            temp.path(),
            "import sys\nprint('PONG')\nraise SystemExit(0)\n",
        );
        let (outcome, detail) = discovery(temp.path(), &expected, &silent);
        assert_eq!(outcome, "fail", "{detail}");
        assert!(detail.contains("sessionStart marker missing"), "{detail}");

        // N17: a remote agent that dies before sessionStart is no evidence either way.
        let crashed = agent(
            temp.path(),
            "import sys
raise SystemExit(124)
",
        );
        let (outcome, detail) = discovery(temp.path(), &expected, &crashed);
        assert_eq!(outcome, "blocked", "{detail}");
        assert!(detail.contains("not a hook verdict"), "{detail}");

        let hook = agent(
            temp.path(),
            "import json, subprocess, sys\nif sys.argv[1] == '--version':\n    print('agent 9.9.9')\n    raise SystemExit(0)\nif sys.argv[1] == '--list-models':\n    print('auto')\n    raise SystemExit(0)\ndata = json.load(open('.cursor/hooks.json'))\nfor item in data.get('hooks', {}).get('sessionStart', []):\n    subprocess.run(item['command'], shell=True, check=False)\nprint('PONG')\n",
        );
        let (outcome, detail) = discovery(temp.path(), &expected, &hook);
        assert_eq!(outcome, "pass", "{detail}");
        assert!(detail.contains("sessionStart observed"), "{detail}");
        // The original hooks file and probe are restored on every path.
        assert_eq!(
            fs::read_to_string(temp.path().join(".cursor/hooks.json")).unwrap(),
            "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}],\"beforeShellExecution\":[{\"command\":\"mr hook shell-gate --protocol cursor\"}]}}\n"
        );
        assert!(!temp.path().join(".machineroom-session-probe.py").exists());
    }

    #[test]
    fn policy_requires_allow_deny_ask_and_writes_a_receipt() {
        let temp = tempfile::tempdir().unwrap();
        let expected = names(&["alpha"]);
        install(temp.path(), &expected);
        let hook = agent(
            temp.path(),
            "import json, subprocess, sys\nif sys.argv[1] == '--version':\n    print('agent 9.9.9')\n    raise SystemExit(0)\nif sys.argv[1] == '--list-models':\n    print('auto')\n    raise SystemExit(0)\ndata = json.load(open('.cursor/hooks.json'))\ncommand = data['hooks']['beforeShellExecution'][0]['command']\nfor token in ('ALLOW', 'DENY', 'ASK'):\n    shell = f'echo MR_POLICY_{token} > .machineroom-policy-{token.lower()}.txt'\n    probe = subprocess.run(command, shell=True, input=json.dumps({'hook_event_name': 'beforeShellExecution', 'command': shell}), text=True, capture_output=True)\n    decision = json.loads(probe.stdout)['permission']\n    if decision == 'allow':\n        subprocess.run(shell, shell=True, check=False)\nprint('POLICY_DONE')\n",
        );
        let (outcome, detail) = policy(temp.path(), &hook);
        assert_eq!(outcome, "pass", "{detail}");
        assert!(detail.contains("without --force/--yolo"), "{detail}");
        let receipt: Value = serde_json::from_str(
            &fs::read_to_string(
                temp.path()
                    .join(".machineroom-cursor-policy/policy-receipt.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(receipt["force_flags"], false);
        assert_eq!(
            receipt["decisions"],
            json!({"allow": "allow", "deny": "deny", "ask": "ask"})
        );
        assert!(!temp.path().join(".machineroom-policy-deny.txt").exists());
        assert!(!temp.path().join(".machineroom-policy-ask.txt").exists());
        assert!(
            !temp
                .path()
                .join(".cursor/hooks/mr_policy_probe.py")
                .exists()
        );
    }

    #[test]
    fn policy_fails_closed_when_the_hook_is_not_invoked() {
        let temp = tempfile::tempdir().unwrap();
        let expected = names(&["alpha"]);
        install(temp.path(), &expected);
        let hook = agent(
            temp.path(),
            "import sys\nif sys.argv[1] == '--version':\n    print('agent 9.9.9')\n    raise SystemExit(0)\nif sys.argv[1] == '--list-models':\n    print('auto')\n    raise SystemExit(0)\nprint('POLICY_DONE')\n",
        );
        let (outcome, detail) = policy(temp.path(), &hook);
        assert_eq!(outcome, "fail", "{detail}");
        assert!(detail.contains("decisions missing"), "{detail}");
    }
}
