use crate::Result;
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Component, Path};
use std::process::Command;

const LANDLOCK_CREATE_RULESET_VERSION: libc::c_uint = 1;
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) tasks: u64,
    pub(crate) memory_mib: u64,
    pub(crate) cpu_percent: u64,
    pub(crate) timeout_seconds: u64,
}

pub(crate) const WORKSPACE_LIMITS: Limits = Limits {
    tasks: 32,
    memory_mib: 64,
    cpu_percent: 10,
    timeout_seconds: 20,
};

impl Limits {
    pub(crate) fn properties(self) -> [String; 3] {
        [
            format!("--property=TasksMax={}", self.tasks),
            format!("--property=MemoryMax={}M", self.memory_mib),
            format!("--property=CPUQuota={}%", self.cpu_percent),
        ]
    }
}
pub(crate) const BWRAP_ISOLATION: [&str; 11] = [
    "--unshare-user",
    "--unshare-net",
    "--unshare-pid",
    "--unshare-ipc",
    "--unshare-uts",
    "--die-with-parent",
    "--new-session",
    "--disable-userns",
    "--cap-drop",
    "ALL",
    "--clearenv",
];

pub fn restrict_workspace(directory: &Path) -> Result<()> {
    let parent = fs::File::open(directory)?;
    let handled: u64 = (1 << 15) - 1; // Filesystem rights through TRUNCATE (Landlock ABI 3).
    // The ABI 1-3 ruleset starts with a single u64 of handled filesystem rights.
    let raw = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &handled,
            size_of::<u64>(),
            0u32,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error().into());
    }
    // Successful landlock_create_ruleset returns an owned descriptor.
    let ruleset = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    #[repr(C, packed)]
    struct PathRule {
        allowed_access: u64,
        parent_fd: i32,
    }
    // WRITE_FILE, READ_FILE, READ_DIR, REMOVE_FILE, MAKE_DIR, MAKE_REG, REFER and TRUNCATE.
    let rule = PathRule {
        allowed_access: (1 << 1)
            | (1 << 2)
            | (1 << 3)
            | (1 << 5)
            | (1 << 7)
            | (1 << 8)
            | (1 << 13)
            | (1 << 14),
        parent_fd: parent.as_raw_fd(),
    };
    // Apply the path rule, set no_new_privs and restrict the current execution context.
    unsafe {
        if libc::syscall(
            libc::SYS_landlock_add_rule,
            ruleset.as_raw_fd(),
            1u32,
            &rule,
            0u32,
        ) < 0
            || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) < 0
            || libc::syscall(libc::SYS_landlock_restrict_self, ruleset.as_raw_fd(), 0u32) < 0
        {
            return Err(io::Error::last_os_error().into());
        }
    }
    Ok(())
}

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

fn probe<'a>(command: &str, args: impl IntoIterator<Item = &'a str>) -> Value {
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
        BWRAP_ISOLATION.into_iter().chain([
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
        ]),
    );
    let executable = std::env::current_exe()?;
    let executable = executable
        .to_str()
        .ok_or("executable path must use UTF-8")?;
    let properties = WORKSPACE_LIMITS.properties();
    let scope = probe(
        "/usr/bin/systemd-run",
        ["--user", "--scope", "--quiet", "--expand-environment=no"]
            .into_iter()
            .chain(properties.iter().map(String::as_str))
            .chain(["--", executable, "__check-sandbox-scope"]),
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

fn quota_matches(text: &str, percent: u64) -> bool {
    let parts: Vec<_> = text.split_whitespace().collect();
    match parts.as_slice() {
        [quota, period] => match (quota.parse::<u64>(), period.parse::<u64>()) {
            (Ok(quota), Ok(period)) => {
                quota > 0
                    && period > 0
                    && u128::from(quota) * 100 == u128::from(period) * u128::from(percent)
            }
            _ => false,
        },
        _ => false,
    }
}

pub fn check_effective_scope() -> Result<()> {
    check_scope(WORKSPACE_LIMITS)
}

pub(crate) fn check_scope(limits: Limits) -> Result<()> {
    check_scope_at(
        &fs::read_to_string("/proc/self/cgroup")?,
        Path::new("/sys/fs/cgroup"),
        limits,
    )
}

fn check_scope_at(entries: &str, cgroup_root: &Path, limits: Limits) -> Result<()> {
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
    let root = cgroup_root.join(path);
    if fs::read_to_string(root.join("pids.max"))?
        .trim()
        .parse::<u64>()?
        != limits.tasks
        || fs::read_to_string(root.join("memory.max"))?
            .trim()
            .parse::<u64>()?
            != limits.memory_mib * 1024 * 1024
        || !quota_matches(
            &fs::read_to_string(root.join("cpu.max"))?,
            limits.cpu_percent,
        )
    {
        return Err("the scope did not apply the requested task, memory and CPU limits".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_a_finite_matching_cpu_quota() {
        assert!(quota_matches("10000 100000\n", 10));
        assert!(quota_matches("100000 100000\n", 100));
        assert!(!quota_matches("max 100000", 100));
        assert!(!quota_matches("50000 100000", 10));
        assert!(!quota_matches("0 0", 10));
    }

    fn cgroup(tasks: &str, memory: &str, cpu: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let group = dir.path().join("user.slice/run-1.scope");
        fs::create_dir_all(&group).unwrap();
        fs::write(group.join("pids.max"), tasks).unwrap();
        fs::write(group.join("memory.max"), memory).unwrap();
        fs::write(group.join("cpu.max"), cpu).unwrap();
        dir
    }

    fn scope(dir: &Path, entries: &str) -> std::result::Result<(), String> {
        check_scope_at(entries, dir, WORKSPACE_LIMITS).map_err(|error| error.to_string())
    }

    const ENTRY: &str = "0::/user.slice/run-1.scope\n";

    fn matching() -> tempfile::TempDir {
        let limits = WORKSPACE_LIMITS;
        let quota = 1000 * limits.cpu_percent;
        cgroup(
            &format!("{}\n", limits.tasks),
            &format!("{}\n", limits.memory_mib * 1024 * 1024),
            &format!("{quota} 100000\n"),
        )
    }

    #[test]
    fn scope_accepts_the_requested_limits() {
        let dir = matching();
        assert_eq!(scope(dir.path(), ENTRY), Ok(()));
    }

    #[test]
    fn scope_rejects_missing_or_unsafe_cgroup_entries() {
        let dir = matching();
        let missing = scope(dir.path(), "1:name=systemd:/x\n").unwrap_err();
        assert!(missing.contains("cgroup v2 is unavailable"), "{missing}");
        let escape = scope(dir.path(), "0::/../etc\n").unwrap_err();
        assert!(escape.contains("invalid current cgroup path"), "{escape}");
    }

    #[test]
    fn scope_rejects_each_mismatched_limit() {
        let limits = WORKSPACE_LIMITS;
        let tasks = format!("{}", limits.tasks);
        let memory = format!("{}", limits.memory_mib * 1024 * 1024);
        let cpu = format!("{} 100000", 1000 * limits.cpu_percent);
        for (t, m, c) in [
            ("max", memory.as_str(), cpu.as_str()),
            (tasks.as_str(), "1", cpu.as_str()),
            (tasks.as_str(), memory.as_str(), "max 100000"),
        ] {
            let dir = cgroup(t, m, c);
            let error = scope(dir.path(), ENTRY).unwrap_err();
            let bad_number = error.contains("invalid digit");
            assert!(
                bad_number || error.contains("did not apply the requested"),
                "{t} {m} {c}: {error}"
            );
        }
    }

    #[test]
    fn limits_become_scope_properties() {
        assert_eq!(
            WORKSPACE_LIMITS.properties(),
            [
                "--property=TasksMax=32",
                "--property=MemoryMax=64M",
                "--property=CPUQuota=10%"
            ]
        );
    }

    #[test]
    fn probes_report_the_exit_code_and_the_reason() {
        assert_eq!(probe("/usr/bin/true", []), json!({"outcome": "pass"}));
        assert_eq!(
            probe("/bin/sh", ["-c", "echo denied >&2; exit 3"]),
            json!({"outcome": "blocked", "exit_code": 3, "detail": "denied"})
        );
        // timeout(1) uses 127 for a command that does not exist.
        assert_eq!(probe("/nonexistent/tool", [])["exit_code"], 127);
    }

    #[test]
    fn preflight_passes_only_when_every_check_passes() {
        let report = preflight().unwrap();
        let checks = report["checks"].as_object().unwrap();
        assert_eq!(checks.len(), 3);
        for name in ["landlock", "namespaces", "cgroup"] {
            assert!(checks[name]["outcome"].is_string(), "{report}");
        }
        let all = checks.values().all(|check| check["outcome"] == "pass");
        assert_eq!(report["outcome"] == "pass", all, "{report}");
    }

    // Landlock domains bind to the calling thread, so the rest of the suite is unaffected.
    #[test]
    fn a_restricted_workspace_cannot_reach_outside_or_execute() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let (inside, other) = (workspace.path().to_owned(), outside.path().to_owned());
        std::thread::spawn(move || {
            restrict_workspace(&inside).unwrap();
            fs::create_dir(inside.join("plans")).unwrap();
            fs::write(inside.join("plans/a.md"), b"ok").unwrap();
            assert_eq!(fs::read(inside.join("plans/a.md")).unwrap(), b"ok");
            let denied = |error: io::Error| assert_eq!(error.raw_os_error(), Some(libc::EACCES));
            denied(fs::write(other.join("escape"), b"x").unwrap_err());
            denied(fs::read("/etc/passwd").unwrap_err());
            denied(std::os::unix::fs::symlink("/etc", inside.join("link")).unwrap_err());
            denied(Command::new("/usr/bin/true").status().unwrap_err());
        })
        .join()
        .unwrap();
        assert!(fs::read("/etc/passwd").is_ok());
        assert_eq!(outside.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn a_missing_workspace_is_an_error() {
        assert!(restrict_workspace(Path::new("/nonexistent/workspace")).is_err());
    }
}
