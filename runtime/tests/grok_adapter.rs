use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};

const PRINT_ARGUMENTS: &str =
    "#!/bin/sh\nprintf '%s\\n' \"$@\"\nprintf '%s\\n' 'fixture diagnostics' >&2\nexit 17\n";

fn fixture(directory: &Path, script: &str) -> std::path::PathBuf {
    let path = directory.join("grok");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

#[test]
fn grok_exec_preserves_both_streams_and_exit_code_with_fixed_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let worktree = temp.path();
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .current_dir(worktree)
        .arg("__grok-adapter")
        .arg(fixture(worktree, PRINT_ARGUMENTS))
        .arg(worktree)
        .args(["plan", "review the task", "fixture-model"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(17));
    assert_eq!(output.stderr, b"fixture diagnostics\n");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!(
            "-p\nreview the task\n--cwd\n{}\n--permission-mode\nplan\n-m\nfixture-model\n--sandbox\nenabled\n",
            worktree.display()
        )
    );
}

#[test]
fn grok_exec_rejects_an_invalid_permission_before_opening_the_executable() {
    let temp = tempfile::tempdir().unwrap();
    let worktree = temp.path();
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .current_dir(worktree)
        .arg("__grok-adapter")
        .arg(fixture(worktree, PRINT_ARGUMENTS))
        .arg(worktree)
        .args(["unknown", "review the task"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid Grok adapter permission"));
}

#[test]
fn grok_exec_remains_cancellable_in_the_supervised_process_group() {
    let temp = tempfile::tempdir().unwrap();
    let worktree = temp.path();
    let binary = fixture(
        worktree,
        "#!/bin/sh\nprintf '%s\\n' \"$$\"\nexec /usr/bin/sleep 30\n",
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_mr"))
        .current_dir(worktree)
        .arg("__grok-adapter")
        .arg(binary)
        .arg(worktree)
        .args(["acceptEdits", "review the task"])
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pid = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut pid)
        .unwrap();
    let expected = child.id();
    // This group was created for the temporary fixture above.
    let signal_result = unsafe { libc::kill(-i32::try_from(expected).unwrap(), libc::SIGKILL) };
    let status = child.wait().unwrap();
    assert_eq!(pid.trim().parse::<u32>().unwrap(), expected);
    assert_eq!(signal_result, 0);
    assert_eq!(status.signal(), Some(libc::SIGKILL));
}
