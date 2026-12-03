use crate::Result;
use serde_json::{Value, json};
use std::fs;
use std::path::{Component, Path};
use std::process::Command;

const LANDLOCK_CREATE_RULESET_VERSION: libc::c_uint = 1;
const TASKS: &str = "32";
const MEMORY: &str = "67108864";

fn landlock() -> Value {
    // The version-query form takes a null attribute pointer and size zero.
    let abi = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    if abi >= 3 {
        json!({"outcome": "pass", "abi": abi})
    } else if abi >= 0 {
        json!({"outcome": "blocked", "abi": abi, "detail": "Landlock ABI 3 or later is required"})
    } else {
        json!({"outcome": "blocked", "detail": std::io::Error::last_os_error().to_string()})
    }
}

fn probe(command: &str, args: &[&str]) -> Value {
    match Command::new("/usr/bin/timeout")
        .args(["--kill-after=1s", "5s", command])
        .args(args)
        .output()
    {
        Ok(output) if output.status.success() => json!({"outcome": "pass"}),
        Ok(output) => json!({
            "outcome": "blocked", "exit_code": output.status.code(),
            "detail": String::from_utf8_lossy(&output.stderr).trim(),
        }),
        Err(error) => json!({"outcome": "not_run", "detail": error.to_string()}),
    }
}

pub fn preflight() -> Result<Value> {
    let kernel = landlock();
    let namespaces = probe(
        "/usr/bin/bwrap",
        &[
            "--unshare-user",
            "--unshare-net",
            "--die-with-parent",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib",
            "/lib64",
            "--",
            "/usr/bin/true",
        ],
    );
    let executable = std::env::current_exe()?;
    let executable = executable
        .to_str()
        .ok_or("executable path must use UTF-8")?;
    let scope = probe(
        "/usr/bin/systemd-run",
        &[
            "--user",
            "--scope",
            "--quiet",
            "--expand-environment=no",
            "--property=TasksMax=32",
            "--property=MemoryMax=64M",
            "--property=CPUQuota=10%",
            "--",
            executable,
            "__check-sandbox-scope",
        ],
    );
    let checks = [
        ("landlock", kernel),
        ("namespaces", namespaces),
        ("cgroup", scope),
    ];
    let pass = checks.iter().all(|(_, value)| value["outcome"] == "pass");
    Ok(json!({
        "outcome": if pass { "pass" } else { "blocked" },
        "checks": checks.into_iter().map(|(name, result)| (name.to_string(), result))
            .collect::<serde_json::Map<String, Value>>()
    }))
}

fn quota_matches(text: &str) -> bool {
    let parts: Vec<_> = text.split_whitespace().collect();
    match parts.as_slice() {
        [quota, period] => match (quota.parse::<u64>(), period.parse::<u64>()) {
            (Ok(quota), Ok(period)) => quota > 0 && quota.checked_mul(10) == Some(period),
            _ => false,
        },
        _ => false,
    }
}

pub fn check_effective_scope() -> Result<()> {
    let entries = fs::read_to_string("/proc/self/cgroup")?;
    let group = entries
        .lines()
        .find_map(|line| line.strip_prefix("0::/"))
        .ok_or("cgroup v2 is unavailable")?;
    let path = Path::new(group);
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("invalid current cgroup path".into());
    }
    let root = Path::new("/sys/fs/cgroup").join(path);
    if fs::read_to_string(root.join("pids.max"))?.trim() != TASKS
        || fs::read_to_string(root.join("memory.max"))?.trim() != MEMORY
        || !quota_matches(&fs::read_to_string(root.join("cpu.max"))?)
    {
        return Err("the scope did not apply the requested task, memory and CPU limits".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::quota_matches;

    #[test]
    fn requires_a_finite_matching_cpu_quota() {
        assert!(quota_matches("10000 100000\n"));
        assert!(!quota_matches("max 100000"));
        assert!(!quota_matches("50000 100000"));
    }
}
