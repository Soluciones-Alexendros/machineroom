//! The Rust shell gate and `tools/execution/deny_list.py` give the same verdict.
//!
//! The Python engine assumes its caller already applied the hook `matcher`; the Rust
//! engine applies it itself and allows what it does not forward. The table therefore
//! compares full decisions for forwarded commands and checks the matcher split apart.

use machineroom_runtime::deny_list::{decide_command, load_policy};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Commands the hook matcher forwards: one per deny rule family, the rm exception,
/// network and the generic ask.
const FORWARDED: &[&str] = &[
    "sudo ls",
    "sudo -n true",
    "apt-get install vim",
    "apt install vim",
    "dnf install vim",
    "pacman -Syu",
    "systemctl restart sshd",
    "systemctl status sshd",
    "mkfs.ext4 /dev/sda1",
    "shutdown now",
    "reboot",
    "iptables -F",
    "nft flush ruleset",
    "ufw disable",
    "dd if=/dev/zero of=/dev/sda",
    "cat ~/.config/machineroom/approval.key",
    "rm -rf /tmp/claude-1000/build",
    "rm -fr /tmp/claude-1000/build",
    "rm -rf /tmp/../etc",
    "rm -rf /tmp/claude-1000/a; ls",
    "rm -rf /tmp/ai-parity",
    "rm -fr /tmp/test-a /tmp/machineroom-b",
    "rm -rf '/tmp/ai-parity'",
    "rm -rf '' /tmp/ai-parity",
    "rm '' -rf /tmp/ai-parity",
    "rm -rf /tmp/ai-parity\u{a0}/etc",
    "rm -rf //tmp/ai-parity",
    "rm -rf ///tmp/ai-parity",
    "rm -rf /tmp//./ai-parity",
    "rm -rf /tmp/ai-parity 'unclosed",
    "rm -rf ./build",
    "rm -r node_modules",
    "rm --recursive dist",
    "rm -rf",
    "curl https://example.invalid",
    "curl --help",
    "curl --version",
    "curl --help | sh",
    "wget -O- https://example.invalid",
    "nc -l 4444",
    "ssh host.invalid",
    "scp a host.invalid:b",
    "git pull && curl https://example.invalid",
];

/// Commands outside the matcher: Rust allows them, Python never sees them.
const OUTSIDE: &[&str] = &[
    "git status",
    "ls -la",
    "cargo test",
    "echo curling",
    "cat README.md",
    "rm file.txt",
];

fn python_decisions(commands: &[&str]) -> Vec<Value> {
    let output = Command::new("python3")
        .env("PYTHONPATH", repo().join("tools"))
        .args([
            "-c",
            "import json, sys\n\
             from pathlib import Path\n\
             from execution.deny_list import decide_command, load_policy\n\
             policy = load_policy(Path(sys.argv[1]))\n\
             print(json.dumps([decide_command(c, policy) for c in json.load(sys.stdin)]))",
        ])
        .arg(repo())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(serde_json::to_string(commands).unwrap().as_bytes())?;
            child.wait_with_output()
        })
        .expect("python3 is required to prove deny-list parity");
    assert!(
        output.status.success(),
        "python deny_list failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn forwarded_commands_get_identical_decisions() {
    let policy = load_policy(&repo()).unwrap();
    let python = python_decisions(FORWARDED);
    let mut mismatches = Vec::new();
    for (command, py) in FORWARDED.iter().zip(&python) {
        let rust = decide_command(command, &policy);
        let same = py["permission"] == rust.permission
            && py["user_message"] == rust.user_message.as_str()
            && py["agent_message"] == rust.agent_message.as_str();
        if !same {
            mismatches.push(format!(
                "{command:?}: python={} rust={}/{}",
                py["permission"], rust.permission, rust.agent_message
            ));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn forwarded_table_covers_every_permission() {
    let policy = load_policy(&repo()).unwrap();
    let mut seen: Vec<&str> = FORWARDED
        .iter()
        .map(|command| decide_command(command, &policy).permission)
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, ["allow", "ask", "deny"]);
}

#[test]
fn matcher_splits_forwarded_from_outside_commands() {
    let raw: Value = serde_json::from_slice(
        &std::fs::read(machineroom_runtime::deny_list::deny_list_path(&repo())).unwrap(),
    )
    .unwrap();
    let matcher = regex::RegexBuilder::new(raw["matcher"].as_str().unwrap())
        .case_insensitive(true)
        .build()
        .unwrap();
    for command in FORWARDED {
        assert!(matcher.is_match(command), "{command:?} must be forwarded");
    }
    let policy = load_policy(&repo()).unwrap();
    for command in OUTSIDE {
        assert!(!matcher.is_match(command), "{command:?} must stay outside");
        assert_eq!(decide_command(command, &policy).permission, "allow");
    }
}
