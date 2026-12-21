use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn parse_err(values: &[&str]) -> String {
    match parse_args(&args(values)) {
        Ok(_) => panic!("{values:?} must be rejected"),
        Err(error) => error.to_string(),
    }
}

fn err(result: Result<impl std::fmt::Debug>) -> String {
    result.expect_err("must fail").to_string()
}

fn payload(root: &Path) {
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::write(root.join("bin/mr"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(root.join("bin/mr"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.join("package.json"), "{\"version\":\"1.2.3\"}\n").unwrap();
}

type Member<'a> = (&'a str, Option<&'a [u8]>);

/// Writes a GNU tar with the given members; `None` content makes a directory.
fn tar_with(path: &Path, members: &[Member]) {
    let mut builder = tar::Builder::new(File::create(path).unwrap());
    for (name, content) in members {
        let mut header = tar::Header::new_gnu();
        // `set_path` refuses `..`; write the raw name so unsafe paths reach the reader.
        let raw = &mut header.as_old_mut().name;
        raw[..name.len()].copy_from_slice(name.as_bytes());
        match content {
            Some(bytes) => {
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(bytes.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder.append(&header, *bytes).unwrap();
            }
            None => {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_size(0);
                header.set_mode(0o755);
                header.set_cksum();
                builder.append(&header, io::empty()).unwrap();
            }
        }
    }
    builder.finish().unwrap();
}

#[test]
fn parse_args_reads_every_flag() {
    let options = parse_args(&args(&["lock", "--root", "/r", "--check", "--json"])).unwrap();
    assert_eq!(options.root, PathBuf::from("/r"));
    assert!(options.check && options.json && !options.append);
    let append = parse_args(&args(&[
        "lock",
        "--append",
        "--archive",
        "a.tar",
        "--version",
        "1.0.0",
    ]))
    .unwrap();
    assert!(append.append);
    assert_eq!(append.archive, Some(PathBuf::from("a.tar")));
    assert_eq!(append.version.as_deref(), Some("1.0.0"));
}

#[test]
fn parse_args_rejects_invalid_combinations() {
    let cases: [(&[&str], &str); 9] = [
        (&[], "usage: mr release lock"),
        (&["unlock"], "usage: mr release lock"),
        (&["lock", "--root"], "missing --root directory"),
        (&["lock", "--append", "--archive"], "missing --archive path"),
        (&["lock", "--append", "--version"], "missing --version"),
        (&["lock", "--force"], "unknown release lock flag '--force'"),
        (
            &[
                "lock",
                "--append",
                "--check",
                "--archive",
                "a",
                "--version",
                "1",
            ],
            "mutually exclusive",
        ),
        (&["lock", "--append", "--archive", "a"], "--append requires"),
        (&["lock", "--version", "1"], "require --append"),
    ];
    for (values, message) in cases {
        let error = parse_err(values);
        assert!(
            error.contains(message),
            "{values:?}: {error:?} lacks {message:?}"
        );
    }
}

#[test]
fn lock_bytes_lists_modes_and_digests_and_skips_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    payload(dir.path());
    fs::write(dir.path().join(LOCK), "stale").unwrap();
    let lock: Value = serde_json::from_slice(&lock_bytes(dir.path()).unwrap()).unwrap();
    assert_eq!(lock["schema_version"], 1);
    let files = lock["files"].as_object().unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["bin/mr", "package.json"]);
    assert_eq!(files["bin/mr"][0], 0o100_755);
    let digest = format!("{:x}", Sha256::digest(b"#!/bin/sh\n"));
    assert_eq!(files["bin/mr"][1], digest);
}

#[test]
fn lock_bytes_rejects_symlinks_and_special_files() {
    let dir = tempfile::tempdir().unwrap();
    payload(dir.path());
    symlink("bin/mr", dir.path().join("alias")).unwrap();
    assert!(err(lock_bytes(dir.path())).contains("unexpected release symlink: alias"));

    let fifo_dir = tempfile::tempdir().unwrap();
    let fifo = fifo_dir.path().join("pipe");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `name` is a valid NUL-terminated path owned for the call.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert!(err(lock_bytes(fifo_dir.path())).contains("unexpected payload entry: pipe"));
}

#[test]
fn write_and_verify_round_trip_and_detect_drift() {
    let dir = tempfile::tempdir().unwrap();
    payload(dir.path());
    assert!(err(verify_release_lock(dir.path())).contains("does not match"));
    let path = write_release_lock(dir.path()).unwrap();
    assert_eq!(path, dir.path().join(LOCK));
    verify_release_lock(dir.path()).unwrap();
    fs::write(dir.path().join("package.json"), "{}").unwrap();
    assert!(err(verify_release_lock(dir.path())).contains("does not match"));
}

#[test]
fn lock_file_must_not_be_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    payload(dir.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = elsewhere.path().join("lock");
    fs::write(&outside, "x").unwrap();
    symlink(&outside, dir.path().join(LOCK)).unwrap();
    assert!(err(write_release_lock(dir.path())).contains("must not be a symlink"));
    assert_eq!(fs::read_to_string(&outside).unwrap(), "x");
}

#[test]
fn extract_tar_rejects_unsafe_or_unexpected_members() {
    let cases: [(&[Member], &str); 3] = [
        (&[("../escape", Some(b"x"))], "unsafe release archive path"),
        (&[("/abs", Some(b"x"))], "unsafe release archive path"),
        (&[("a", Some(b"x")), ("a", Some(b"y"))], "duplicate entry"),
    ];
    for (members, message) in cases {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("a.tar");
        tar_with(&archive, members);
        let out = dir.path().join("out");
        fs::create_dir(&out).unwrap();
        let error = err(extract_tar(File::open(&archive).unwrap(), &out));
        assert!(error.contains(message), "{members:?}: {error}");
    }
}

#[test]
fn extract_tar_rejects_links() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("a.tar");
    let mut builder = tar::Builder::new(File::create(&archive).unwrap());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    builder
        .append_link(&mut header, "link", "/etc/passwd")
        .unwrap();
    builder.finish().unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let error = err(extract_tar(File::open(&archive).unwrap(), &out));
    assert!(error.contains("link or special file"), "{error}");
}

#[test]
fn extract_tar_restores_directories_files_and_modes() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("a.tar");
    tar_with(&archive, &[("pkg/", None), ("pkg/file", Some(b"data"))]);
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    extract_tar(File::open(&archive).unwrap(), &out).unwrap();
    assert_eq!(fs::read(out.join("pkg/file")).unwrap(), b"data");
    let mode = fs::metadata(out.join("pkg/file"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644);
}

#[test]
fn append_member_rejects_truncated_or_unterminated_archives() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.tar");
    fs::write(&small, [0u8; 512]).unwrap();
    assert!(err(append_member(&small, "x", b"", 0o644)).contains("too small"));
    let odd = dir.path().join("odd.tar");
    fs::write(&odd, [0u8; 1500]).unwrap();
    assert!(err(append_member(&odd, "x", b"", 0o644)).contains("too small"));
    let open = dir.path().join("open.tar");
    fs::write(&open, [1u8; 1024]).unwrap();
    assert!(err(append_member(&open, "x", b"", 0o644)).contains("missing its end marker"));
}

#[test]
fn append_member_adds_a_readable_member_after_the_payload() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("a.tar");
    tar_with(&archive, &[("pkg/file", Some(b"data"))]);
    append_member(&archive, "pkg/extra", b"lock", 0o644).unwrap();
    let mut reader = tar::Archive::new(File::open(&archive).unwrap());
    let names: Vec<String> = reader
        .entries()
        .unwrap()
        .map(|entry| entry.unwrap().path().unwrap().display().to_string())
        .collect();
    assert_eq!(names, ["pkg/file", "pkg/extra"]);
}

#[test]
fn append_release_lock_checks_version_and_existing_lock() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("machineroom-1.2.3");
    payload(&source);
    let archive = dir.path().join("a.tar");
    let mut builder = tar::Builder::new(File::create(&archive).unwrap());
    builder
        .append_dir_all("machineroom-1.2.3", &source)
        .unwrap();
    builder.finish().unwrap();
    drop(builder);
    let mismatch = err(append_release_lock(&archive, "9.9.9"));
    assert!(mismatch.contains("No such file"), "{mismatch}");

    fs::write(source.join(LOCK), "{}").unwrap();
    let locked = dir.path().join("locked.tar");
    let mut builder = tar::Builder::new(File::create(&locked).unwrap());
    builder
        .append_dir_all("machineroom-1.2.3", &source)
        .unwrap();
    builder.finish().unwrap();
    drop(builder);
    assert!(err(append_release_lock(&locked, "1.2.3")).contains("already includes"));
}

#[test]
fn append_release_lock_rejects_a_mislabelled_package() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("machineroom-2.0.0");
    payload(&source);
    let archive = dir.path().join("a.tar");
    let mut builder = tar::Builder::new(File::create(&archive).unwrap());
    builder
        .append_dir_all("machineroom-2.0.0", &source)
        .unwrap();
    builder.finish().unwrap();
    drop(builder);
    let error = err(append_release_lock(&archive, "2.0.0"));
    assert!(error.contains("archive version differs"), "{error}");
}
