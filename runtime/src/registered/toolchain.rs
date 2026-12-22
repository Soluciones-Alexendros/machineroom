use crate::{Result, read_bounded, sandbox};
use flate2::bufread::GzDecoder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Cursor, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path};
use std::process::{Command, ExitStatus, Stdio};

const MAKE: &str = "/usr/bin/make";
const SCRATCH: &str = ".mr-toolchain";
const MAX_INDEX: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 20_000;
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_REPORT: u64 = 64 * 1024;
const MAX_ARTIFACT: u64 = 32 * 1024 * 1024;

const TOOLCHAIN_VERSION: &str = "workspace-toolchain";

fn recipe(operation: &str) -> Option<&'static [&'static str]> {
    match operation {
        "local_gates" => Some(&["validate"]),
        "red_green" => Some(&["test-red", "test-green"]),
        "sbom_generate" => Some(&["sbom"]),
        "package" => Some(&["package"]),
        _ => None,
    }
}

pub(super) fn policy(operation: &str) -> Option<Value> {
    let mut profile = json!({
        "profile": TOOLCHAIN_VERSION,
        "worktree_access": "snapshot",
        "network": false,
        "env": [],
        "tasks_max": super::TOOLCHAIN_LIMITS.tasks,
        "memory_mib": super::TOOLCHAIN_LIMITS.memory_mib,
        "cpu_percent": super::TOOLCHAIN_LIMITS.cpu_percent,
        "timeout_seconds": super::TOOLCHAIN_LIMITS.timeout_seconds,
        "recipe": recipe(operation)?
    });
    if let Some(output) = export(operation) {
        profile["output"] = json!(output.path);
    }
    Some(profile)
}

struct Export {
    path: &'static str,
    extension: &'static str,
    limit: u64,
}

fn export(operation: &str) -> Option<Export> {
    match operation {
        "sbom_generate" => Some(Export {
            path: "dist/sbom.cdx.json",
            extension: "json",
            limit: MAX_REPORT,
        }),
        "package" => Some(Export {
            path: "dist/package.tar.gz",
            extension: "tar.gz",
            limit: MAX_ARTIFACT,
        }),
        _ => None,
    }
}
fn fd_path(file: &File) -> String {
    format!("/proc/self/fd/{}", file.as_raw_fd())
}

fn tracked_index(repo: &File) -> Result<Vec<u8>> {
    let mut command = Command::new("/usr/bin/git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "ls-files",
            "--cached",
            "--stage",
            "-z",
        ])
        .current_dir(fd_path(repo))
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut entries = Vec::new();
    let mut output = command.stdout.take().ok_or("missing Git index output")?;
    let read = (&mut output).take(MAX_INDEX + 1).read_to_end(&mut entries);
    drop(output);
    if read.is_err() || entries.len() as u64 > MAX_INDEX {
        let _ = command.kill();
        let _ = command.wait();
        read?;
        return Err("Git index exceeds the toolchain input limit".into());
    }
    if !command.wait()?.success() {
        return Err("could not enumerate tracked source files".into());
    }
    Ok(entries)
}

fn confined_entry(root: &File, path: &Path, flags: i32) -> Result<File> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (flags | libc::O_CLOEXEC) as u64;
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV | libc::RESOLVE_NO_SYMLINKS;
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            root.as_raw_fd(),
            path.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(fd as i32) })
}

fn source_path(raw: &[u8]) -> Result<Option<&Path>> {
    let path = Path::new(std::ffi::OsStr::from_bytes(raw));
    if raw
        .split(|&byte| byte == b'/')
        .any(|part| matches!(part, b"" | b"." | b".."))
        || !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("invalid path in the Git index".into());
    }
    // Runtime state, build products and conventional credential paths never enter the copy.
    if path.components().any(|part| {
        let name = part.as_os_str().as_bytes();
        matches!(
            name,
            b".git"
                | b".machineroom"
                | b".autoworkspace"
                | b".ssh"
                | b".gnupg"
                | b".aws"
                | b".kube"
                | b".credentials"
                | b"auth.json"
                | b"mcp-auth.json"
                | b"mcp.json"
                | b"settings.json"
                | b".netrc"
                | b".npmrc"
                | b".pypirc"
                | b".gitconfig"
                | b".env"
                | b".venv"
                | b"node_modules"
        ) || (name.starts_with(b".env.") && name != b".env.example")
    }) || path.starts_with("dist")
        || path.starts_with(SCRATCH)
    {
        return Ok(None);
    }
    Ok(Some(path))
}

fn copy_tracked(source: &File, target: &Path, records: &[u8]) -> Result<()> {
    let mut remaining = MAX_BYTES;
    let mut count = 0;
    for record in records
        .split(|&byte| byte == 0)
        .filter(|record| !record.is_empty())
    {
        let tab = record
            .iter()
            .position(|&byte| byte == b'\t')
            .ok_or("invalid Git index record")?;
        let (header, raw_path) = record.split_at(tab);
        let Some(path) = source_path(&raw_path[1..])? else {
            continue;
        };
        let mut fields = header.split(|&byte| byte == b' ');
        let mode = fields.next().ok_or("missing Git file mode")?;
        let _object = fields.next().ok_or("missing Git object ID")?;
        if fields.next() != Some(b"0") || fields.next().is_some() {
            return Err("unmerged or invalid entry in the Git index".into());
        }
        let permissions = match mode {
            b"100644" => 0o600,
            b"100755" => 0o700,
            _ => {
                return Err(
                    format!("tracked path is not a regular file: {}", path.display()).into(),
                );
            }
        };
        count += 1;
        if count > MAX_FILES {
            return Err("tracked snapshot exceeds the file limit".into());
        }
        // Inspect the inode through O_PATH before opening a file for reading.
        let entry = confined_entry(source, path, libc::O_PATH)?;
        let metadata = entry.metadata()?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(format!(
                "tracked path is not a private regular file: {}",
                path.display()
            )
            .into());
        }
        let mut input = File::open(fd_path(&entry))?.take(remaining + 1);
        let destination = target.join(path);
        fs::create_dir_all(destination.parent().ok_or("missing snapshot parent")?)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)?;
        let count = io::copy(&mut input, &mut output)?;
        remaining = remaining
            .checked_sub(count)
            .ok_or("tracked snapshot exceeds the byte limit")?;
        output.set_permissions(Permissions::from_mode(permissions))?;
    }
    if !target.join("Makefile").is_file() {
        return Err("track a Makefile with the registered recipe in Git".into());
    }
    Ok(())
}

pub(super) fn run_in_scope(repo: &File, _repo_path: &Path, operation: &str) -> Result<()> {
    recipe(operation).ok_or("toolchain operation has no reviewed recipe")?;
    if !Path::new(MAKE).is_file() {
        return Err("GNU make is required for the native toolchain profile".into());
    }
    let source = tracked_index(repo)?;
    let temp = tempfile::Builder::new()
        .prefix("mr-toolchain-")
        .tempdir_in("/tmp")?;
    copy_tracked(repo, temp.path(), &source)?;
    for folder in ["home", "tmp"] {
        fs::create_dir_all(temp.path().join(SCRATCH).join(folder))?;
    }

    let workspace = File::open(temp.path())?;
    let executable = File::open("/proc/self/exe")?;
    let workspace_fd = super::inheritable(&workspace)?.to_string();
    let executable_fd = super::inheritable(&executable)?.to_string();
    let lib64 = if Path::new("/usr/lib64").is_dir() {
        "usr/lib64"
    } else {
        "usr/lib"
    };
    let status = Command::new("/usr/bin/bwrap")
        .args(sandbox::BWRAP_ISOLATION)
        .args(["--bind-fd", &workspace_fd, super::GUEST])
        .args(["--ro-bind-fd", &executable_fd, "/mr"])
        .args([
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            lib64,
            "/lib64",
            "--symlink",
            "/work/.mr-toolchain/tmp",
            "/tmp",
            "--dev",
            "/dev",
            "--chdir",
            super::GUEST,
            "--",
            "/mr",
            "__registered-guest",
            operation,
        ])
        .status()?;
    if !status.success() {
        return Err(format!("isolated toolchain exited {status}").into());
    }
    if let Some(export) = export(operation) {
        // The build sandbox is gone. Expose one read-only result to a new
        // sandbox that has write access to the project and runs only static mr.
        let artifact = confined_entry(
            &workspace,
            Path::new(export.path),
            libc::O_RDONLY | libc::O_NONBLOCK,
        )?;
        if !artifact.metadata()?.is_file() {
            return Err("toolchain result must be a regular file".into());
        }
        let project_fd = super::inheritable(repo)?.to_string();
        let artifact_fd = super::inheritable(&artifact)?.to_string();
        let status = Command::new("/usr/bin/bwrap")
            .args(sandbox::BWRAP_ISOLATION)
            .args(["--bind-fd", &project_fd, super::GUEST])
            .args(["--ro-bind-fd", &executable_fd, "/mr"])
            .args(["--ro-bind-fd", &artifact_fd, "/result"])
            .args([
                "--chdir",
                super::GUEST,
                "--",
                "/mr",
                "__registered-toolchain-publish",
                operation,
            ])
            .status()?;
        if !status.success() {
            return Err(format!("isolated toolchain publication exited {status}").into());
        }
    }
    Ok(())
}

fn make(target: &str) -> Result<ExitStatus> {
    let status = Command::new(MAKE)
        .args(["--file=Makefile", target])
        .env_clear()
        .env("PATH", "/usr/bin")
        .env("HOME", "/work/.mr-toolchain/home")
        .env("TMPDIR", "/work/.mr-toolchain/tmp")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(status)
}

fn report(root: &File, filename: &str, red: bool) -> Result<u64> {
    let file = confined_entry(root, Path::new(filename), libc::O_RDONLY | libc::O_NONBLOCK)?;
    let report: Value = serde_json::from_slice(&read_bounded(file, MAX_REPORT)?)?;
    let cases = report["cases"].as_u64().ok_or("invalid test case count")?;
    let failed = report["failures"].as_u64().ok_or("invalid failure count")?;
    if cases == 0 || failed > cases || (failed > 0) != red || report["errors"] != 0 {
        return Err(format!("test report did not prove the expected result: {filename}").into());
    }
    Ok(cases)
}

pub(super) fn run_in_guest(operation: &str) -> Result<()> {
    let targets = recipe(operation).ok_or("toolchain operation has no reviewed recipe")?;
    let root = File::open(super::GUEST)?;
    restrict_files(&root)?;
    deny_network()?;
    if let Some(output) = export(operation) {
        if !make(targets[0])?.success() {
            return Err(format!("make {} failed inside the offline workspace", targets[0]).into());
        }
        let file = confined_entry(
            &root,
            Path::new(output.path),
            libc::O_RDONLY | libc::O_NONBLOCK,
        )?;
        return validate_export(operation, &read_bounded(file, output.limit)?);
    }
    if targets.len() == 1 {
        if !make(targets[0])?.success() {
            return Err("make validate failed inside the offline workspace".into());
        }
        return Ok(());
    }

    // GNU Make returns 2 for a failed recipe. The report proves the failure came from tests.
    if make(targets[0])?.code() != Some(2) {
        return Err("make test-red must report failing test cases".into());
    }
    let red = report(&root, "dist/test-red.json", true)?;
    match fs::symlink_metadata("dist/test-green.json") {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        _ => return Err("test-green report must be created by the green recipe".into()),
    }
    if !make(targets[1])?.success() {
        return Err("make test-green failed inside the offline workspace".into());
    }
    if red != report(&root, "dist/test-green.json", false)? {
        return Err("red and green test reports must cover the same number of cases".into());
    }
    Ok(())
}

fn validate_export(operation: &str, bytes: &[u8]) -> Result<()> {
    match operation {
        "sbom_generate" => {
            let sbom: Value = serde_json::from_slice(bytes)?;
            let spec = sbom["specVersion"]
                .as_str()
                .and_then(|value| value.strip_prefix("1."));
            if sbom["bomFormat"] != "CycloneDX"
                || !spec.is_some_and(|version| {
                    !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit())
                })
                || !sbom["components"].as_array().is_some_and(|list| {
                    list.iter().all(|component| {
                        component["name"]
                            .as_str()
                            .is_some_and(|name| !name.trim().is_empty())
                            && component["type"]
                                .as_str()
                                .is_some_and(|kind| !kind.trim().is_empty())
                    })
                })
            {
                return Err(
                    "the SBOM is missing the CycloneDX envelope or component metadata".into(),
                );
            }
            Ok(())
        }
        "package" => validate_package(bytes),
        _ => Err("toolchain operation has no artifact verifier".into()),
    }
}

fn validate_package(bytes: &[u8]) -> Result<()> {
    let mut decoder = GzDecoder::new(Cursor::new(bytes)).take(MAX_BYTES + 1);
    let mut names = BTreeSet::new();
    let mut total = 0u64;
    let mut files = 0;
    let mut archive = tar::Archive::new(&mut decoder);
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;
        let clean = path.strip_prefix("./").unwrap_or(&path);
        if clean.as_os_str().is_empty()
            || !clean
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
            || names.len() >= MAX_FILES
            || !names.insert(clean.to_owned())
        {
            return Err(
                "package contains a duplicate, invalid or excessive number of paths".into(),
            );
        }
        let kind = entry.header().entry_type();
        if entry.header().mode()? & 0o7000 != 0 {
            return Err("package contains a privileged file mode".into());
        }
        if kind.is_file() {
            files += 1;
            total = total
                .checked_add(entry.size())
                .ok_or("invalid package size")?;
            if total > MAX_BYTES || io::copy(&mut entry, &mut io::sink())? != entry.size() {
                return Err("package file is truncated or exceeds the unpacked size limit".into());
            }
        } else if !kind.is_dir() {
            return Err("package contains a link or unsupported entry type".into());
        }
    }
    let mut padding = [0u8; 8192];
    loop {
        let count = decoder.read(&mut padding)?;
        if count == 0 {
            break;
        }
        if padding[..count].iter().any(|&byte| byte != 0) {
            return Err("package contains data after its archive terminator".into());
        }
    }
    if files == 0
        || total == 0
        || decoder.limit() == 0
        || decoder.into_inner().into_inner().position() != bytes.len() as u64
    {
        return Err("package is empty, oversized or has trailing content".into());
    }
    Ok(())
}

pub(super) fn publish_in_guest(operation: &str) -> Result<()> {
    if std::env::current_dir()? != Path::new(super::GUEST) {
        return Err("isolated publication requires /work as its working directory".into());
    }
    let output = export(operation).ok_or("toolchain operation has no publishable artifact")?;
    // Pin the read-only bind before restricting the only writable tree.
    let source = File::open("/result")?;
    sandbox::restrict_workspace(Path::new(super::GUEST))?;
    let bytes = read_bounded(source, output.limit)?;
    validate_export(operation, &bytes)?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let filename = format!("{digest}.{}", output.extension);
    let root = File::open(super::GUEST)?;
    let state = super::artifacts::directory(&root, c".machineroom")?;
    let build = super::artifacts::directory(&state, c"build")?;
    let directory = super::artifacts::directory(&build, &CString::new(operation)?)?;
    if let Err(error) =
        super::artifacts::write_new(&directory, &CString::new(filename.as_str())?, &bytes)
    {
        if error
            .downcast_ref::<io::Error>()
            .is_none_or(|error| error.kind() != io::ErrorKind::AlreadyExists)
        {
            return Err(error);
        }
        let existing = confined_entry(
            &directory,
            Path::new(&filename),
            libc::O_RDONLY | libc::O_NONBLOCK,
        )?;
        if read_bounded(existing, output.limit)? != bytes {
            return Err("existing toolchain artifact differs from its content digest".into());
        }
    }
    println!(
        "{}",
        json!({
            "artifact": format!(".machineroom/build/{operation}/{filename}"),
            "sha256": digest,
            "bytes": bytes.len(),
        })
    );
    Ok(())
}

fn restrict_files(root: &File) -> Result<()> {
    const FS_RIGHTS: u64 = (1 << 15) - 1;
    const READ_EXEC: u64 = (1 << 0) | (1 << 2) | (1 << 3);
    const WRITE: u64 =
        (1 << 1) | (1 << 4) | (1 << 5) | (1 << 7) | (1 << 8) | (1 << 12) | (1 << 13) | (1 << 14);
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &FS_RIGHTS,
            size_of::<u64>(),
            0u32,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    #[repr(C, packed)]
    struct PathRule {
        access: u64,
        parent: i32,
    }
    let system = File::open("/usr")?;
    let dev_null = File::open("/dev/null")?;
    for (path, access) in [
        (root, READ_EXEC | WRITE),
        (&system, READ_EXEC),
        (&dev_null, (1 << 1) | (1 << 2)),
    ] {
        let rule = PathRule {
            access,
            parent: path.as_raw_fd(),
        };
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset.as_raw_fd(),
                1u32,
                &rule,
                0u32,
            )
        } < 0
        {
            return Err(io::Error::last_os_error().into());
        }
    }
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } < 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset.as_raw_fd(), 0u32) } < 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub(super) fn deny_network() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    const AUDIT_ARCH: u32 = 0xc000003e;
    #[cfg(target_arch = "aarch64")]
    const AUDIT_ARCH: u32 = 0xc00000b7;
    const LOAD: u16 = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
    const EQ: u16 = (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16;
    const AND: u16 = (libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K) as u16;
    const RETURN: u16 = (libc::BPF_RET | libc::BPF_K) as u16;
    let insn = |code, jt, jf, k| libc::sock_filter { code, jt, jf, k };
    let mut filter = vec![
        insn(LOAD, 0, 0, 4), // struct seccomp_data.arch
        insn(EQ, 1, 0, AUDIT_ARCH),
        insn(RETURN, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
        insn(LOAD, 0, 0, 0),         // struct seccomp_data.nr
        insn(AND, 0, 1, 0x40000000), // Reject the x32 ABI.
        insn(RETURN, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
    ];
    for number in [
        libc::SYS_socket,
        libc::SYS_connect,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_io_uring_setup,
    ] {
        filter.push(insn(EQ, 0, 1, number as u32));
        filter.push(insn(
            RETURN,
            0,
            0,
            libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        ));
    }
    filter.push(insn(RETURN, 0, 0, libc::SECCOMP_RET_ALLOW));
    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    if unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::os::unix::fs::symlink;

    #[test]
    fn snapshot_copies_only_admitted_tracked_regular_files() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(source.path().join("Makefile"), b"verify").unwrap();
        fs::write(source.path().join(".env"), b"synthetic configuration").unwrap();
        fs::write(source.path().join("untracked.txt"), b"untracked").unwrap();
        let root = File::open(source.path()).unwrap();
        copy_tracked(
            &root,
            target.path(),
            b"100644 abc 0\t.env\x00100644 abc 0\tMakefile\0",
        )
        .unwrap();
        assert_eq!(fs::read(target.path().join("Makefile")).unwrap(), b"verify");
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 1);

        symlink("Makefile", source.path().join("tracked-link")).unwrap();
        let unsafe_target = tempfile::tempdir().unwrap();
        assert!(
            copy_tracked(&root, unsafe_target.path(), b"100644 abc 0\ttracked-link\0",).is_err()
        );
        assert!(!unsafe_target.path().join("tracked-link").exists());
    }

    #[test]
    fn test_reports_require_the_expected_nonempty_case_counts() {
        let temp = tempfile::tempdir().unwrap();
        let root = File::open(temp.path()).unwrap();
        let report_path = temp.path().join("test.json");
        fs::write(&report_path, br#"{"cases":2,"failures":1,"errors":0}"#).unwrap();
        assert_eq!(report(&root, "test.json", true).unwrap(), 2);
        assert!(report(&root, "test.json", false).is_err());
        fs::write(&report_path, br#"{"cases":0,"failures":0,"errors":0}"#).unwrap();
        assert!(report(&root, "test.json", false).is_err());
    }

    #[test]
    fn exports_must_match_their_registered_format() {
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        header.set_size(7);
        header.set_cksum();
        archive
            .append_data(&mut header, "payload.txt", &b"fixture"[..])
            .unwrap();
        let bytes = archive.into_inner().unwrap().finish().unwrap();
        assert!(validate_export("package", &bytes).is_ok());
        assert!(validate_export("package", b"fixture").is_err());
        let mut appended = bytes;
        appended.extend_from_slice(b"trailing content");
        assert!(validate_export("package", &appended).is_err());

        let sbom = br#"{"bomFormat":"CycloneDX","specVersion":"1.6","components":[{"name":"fixture","type":"application"}]}"#;
        assert!(validate_export("sbom_generate", sbom).is_ok());
        assert!(validate_export("sbom_generate", b"{}").is_err());
    }

    fn err(result: Result<impl Sized>) -> String {
        match result {
            Ok(_) => panic!("must fail"),
            Err(error) => error.to_string(),
        }
    }

    fn git_ok(repo: &Path, args: &[&str]) {
        let status = Command::new("/usr/bin/git")
            .args(args)
            .current_dir(repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn index_paths_exclude_state_credentials_and_build_output() {
        for hidden in [
            ".git/config",
            ".machineroom/status.yaml",
            "a/.ssh/id",
            "conf/.npmrc",
            ".env",
            ".env.local",
            "web/node_modules/x.js",
            "dist/app.js",
            ".mr-toolchain/home/x",
        ] {
            assert!(
                source_path(hidden.as_bytes()).unwrap().is_none(),
                "{hidden}"
            );
        }
        for admitted in [".env.example", "src/main.rs", "src/dist/a", ".envrc"] {
            assert_eq!(
                source_path(admitted.as_bytes()).unwrap(),
                Some(Path::new(admitted))
            );
        }
        for invalid in ["", "/etc/passwd", "../up", "a/../b", "a//b", "./a", "a/"] {
            assert!(
                err(source_path(invalid.as_bytes())).contains("invalid path"),
                "{invalid}"
            );
        }
    }

    #[test]
    fn tracked_index_and_copy_reproduce_a_git_checkout() {
        let source = tempfile::tempdir().unwrap();
        let repo = source.path();
        git_ok(repo, &["init", "-q"]);
        fs::create_dir(repo.join("src")).unwrap();
        fs::write(repo.join("Makefile"), "validate:\n").unwrap();
        fs::write(repo.join("src/run.sh"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(repo.join("src/run.sh"), Permissions::from_mode(0o755)).unwrap();
        fs::write(repo.join("untracked"), "no").unwrap();
        git_ok(repo, &["add", "Makefile", "src/run.sh"]);

        let root = File::open(repo).unwrap();
        let index = tracked_index(&root).unwrap();
        let target = tempfile::tempdir().unwrap();
        copy_tracked(&root, target.path(), &index).unwrap();
        let mode = |name: &str| {
            fs::metadata(target.path().join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("Makefile"), 0o600);
        assert_eq!(mode("src/run.sh"), 0o700);
        assert!(!target.path().join("untracked").exists());
    }

    #[test]
    fn tracked_index_requires_a_git_repository() {
        let plain = tempfile::tempdir().unwrap();
        assert!(tracked_index(&File::open(plain.path()).unwrap()).is_err());
    }

    #[test]
    fn copy_rejects_malformed_unmerged_and_shared_entries() {
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("a"), "a").unwrap();
        fs::write(source.path().join("shared"), "s").unwrap();
        fs::hard_link(source.path().join("shared"), source.path().join("alias")).unwrap();
        let root = File::open(source.path()).unwrap();
        for (records, message) in [
            (&b"100644 abc 0 a\0"[..], "invalid Git index record"),
            (b"100644\ta\0", "missing Git object ID"),
            (b"100644 abc 2\ta\0", "unmerged or invalid entry"),
            (b"100644 abc 0 extra\ta\0", "unmerged or invalid entry"),
            (b"160000 abc 0\ta\0", "not a regular file"),
            (b"100644 abc 0\tshared\0", "not a private regular file"),
            (b"100644 abc 0\ta\0", "track a Makefile"),
            (b"", "track a Makefile"),
        ] {
            let target = tempfile::tempdir().unwrap();
            let error = err(copy_tracked(&root, target.path(), records));
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn reports_reject_inconsistent_counts() {
        let temp = tempfile::tempdir().unwrap();
        let root = File::open(temp.path()).unwrap();
        let path = temp.path().join("r.json");
        for body in [
            r#"{"failures":0,"errors":0}"#,
            r#"{"cases":1,"errors":0}"#,
            r#"{"cases":1,"failures":2,"errors":0}"#,
            r#"{"cases":1,"failures":0,"errors":1}"#,
            "not json",
        ] {
            fs::write(&path, body).unwrap();
            assert!(report(&root, "r.json", false).is_err(), "{body}");
        }
        assert!(report(&root, "absent.json", false).is_err());
        symlink("r.json", temp.path().join("link.json")).unwrap();
        assert!(report(&root, "link.json", false).is_err());
    }

    #[test]
    fn sbom_requires_cyclonedx_envelope_and_named_components() {
        for body in [
            r#"{"bomFormat":"SPDX","specVersion":"1.6","components":[]}"#,
            r#"{"bomFormat":"CycloneDX","specVersion":"2.0","components":[]}"#,
            r#"{"bomFormat":"CycloneDX","specVersion":"1.","components":[]}"#,
            r#"{"bomFormat":"CycloneDX","specVersion":"1.6"}"#,
            r#"{"bomFormat":"CycloneDX","specVersion":"1.6","components":[{"name":" ","type":"library"}]}"#,
            r#"{"bomFormat":"CycloneDX","specVersion":"1.6","components":[{"name":"a"}]}"#,
        ] {
            let error = err(validate_export("sbom_generate", body.as_bytes()));
            assert!(error.contains("CycloneDX envelope"), "{body}: {error}");
        }
        assert!(err(validate_export("local_gates", b"{}")).contains("no artifact verifier"));
    }

    fn package(members: &[(&str, tar::EntryType, u32, &[u8])]) -> Vec<u8> {
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, kind, mode, body) in members {
            let mut header = tar::Header::new_gnu();
            // Written raw: `set_path` refuses the unsafe names under test.
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_entry_type(*kind);
            header.set_mode(*mode);
            header.set_size(body.len() as u64);
            header.set_cksum();
            archive.append(&header, *body).unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn packages_reject_links_privileged_modes_and_unsafe_paths() {
        use tar::EntryType::{Directory, Regular, Symlink};
        let ok = package(&[("./", Directory, 0o755, b""), ("./a", Regular, 0o644, b"x")]);
        // A bare "./" entry normalises to an empty path and is refused.
        assert!(validate_package(&ok).is_err());
        validate_package(&package(&[
            ("d", Directory, 0o755, b""),
            ("d/a", Regular, 0o644, b"x"),
        ]))
        .unwrap();
        for (members, message) in [
            (
                vec![("../a", Regular, 0o644, &b"x"[..])],
                "duplicate, invalid",
            ),
            (
                vec![("a", Regular, 0o644, b"x"), ("./a", Regular, 0o644, b"y")],
                "duplicate, invalid",
            ),
            (vec![("a", Regular, 0o4755, b"x")], "privileged file mode"),
            (vec![("a", Symlink, 0o777, b"")], "link or unsupported"),
            (vec![("d", Directory, 0o755, b"")], "package is empty"),
            (vec![("a", Regular, 0o644, b"")], "package is empty"),
        ] {
            let error = err(validate_package(&package(&members)));
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn packages_reject_data_hidden_after_the_terminator() {
        use std::io::Write as _;
        let mut tar_bytes = Vec::new();
        GzDecoder::new(Cursor::new(package(&[(
            "a",
            tar::EntryType::Regular,
            0o644,
            b"x",
        )])))
        .read_to_end(&mut tar_bytes)
        .unwrap();
        tar_bytes.extend_from_slice(b"hidden");
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&tar_bytes).unwrap();
        let error = err(validate_package(&encoder.finish().unwrap()));
        assert!(error.contains("after its archive terminator"), "{error}");
    }

    #[test]
    fn unknown_operations_have_no_recipe_policy_or_export() {
        assert!(policy("init").is_none());
        assert!(export("local_gates").is_none());
        assert_eq!(policy("red_green").unwrap()["recipe"][1], "test-green");
        assert_eq!(policy("package").unwrap()["output"], "dist/package.tar.gz");
        let temp = tempfile::tempdir().unwrap();
        let root = File::open(temp.path()).unwrap();
        assert!(err(run_in_scope(&root, temp.path(), "init")).contains("no reviewed recipe"));
        assert!(err(run_in_guest("init")).contains("no reviewed recipe"));
        assert!(err(publish_in_guest("package")).contains("requires /work"));
    }

    // Seccomp filters bind to the calling thread, so the rest of the suite is unaffected.
    #[test]
    fn network_filter_denies_sockets_on_the_restricted_thread() {
        std::thread::spawn(|| {
            // SAFETY: prctl with integer arguments has no memory preconditions.
            assert_eq!(
                unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) },
                0
            );
            deny_network().unwrap();
            let error = std::net::UdpSocket::bind("127.0.0.1:0").unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::EPERM));
        })
        .join()
        .unwrap();
        assert!(std::net::UdpSocket::bind("127.0.0.1:0").is_ok());
    }

    // Landlock domains also bind to the calling thread.
    #[test]
    fn file_filter_leaves_only_the_workspace_and_system_tools() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret"), b"synthetic").unwrap();
        let (inside, secret) = (workspace.path().to_owned(), outside.path().join("secret"));
        std::thread::spawn(move || {
            restrict_files(&File::open(&inside).unwrap()).unwrap();
            fs::write(inside.join("result"), b"ok").unwrap();
            assert!(Command::new("/usr/bin/true").status().unwrap().success());
            for denied in [fs::read(&secret).map(drop), fs::write(&secret, b"changed")] {
                assert_eq!(denied.unwrap_err().raw_os_error(), Some(libc::EACCES));
            }
        })
        .join()
        .unwrap();
        assert_eq!(
            fs::read(outside.path().join("secret")).unwrap(),
            b"synthetic"
        );
    }
}
