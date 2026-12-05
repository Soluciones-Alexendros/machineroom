use crate::Result;
use serde_json::Value;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::path::{Path, PathBuf};

const STATE: &str = ".machineroom";
const MAX_CONTENT: usize = 64 * 1024;

pub(super) const DESTINATIONS: [(&str, &str, &str); 6] = [
    ("schema_write", "schemas", ".json"),
    ("status_board", "status-boards", ".md"),
    ("specify", "specifications", ".md"),
    ("plan", "plans", ".md"),
    ("tasks", "tasks", ".md"),
    ("plan_self_change", "plans", ".md"),
];

pub(super) fn destination(operation: &str) -> Option<(&'static str, &'static str)> {
    DESTINATIONS
        .iter()
        .find_map(|&(id, directory, extension)| (id == operation).then_some((directory, extension)))
}

pub(super) struct Request<'a> {
    name: &'a str,
    content: &'a str,
    directory: &'static str,
}

impl<'a> Request<'a> {
    pub(super) fn validate(operation: &'a str, value: &'a Value) -> Result<Self> {
        let (directory, extension) = destination(operation).ok_or("no artifact destination")?;
        let args = value
            .as_object()
            .filter(|args| args.len() == 2)
            .ok_or("expected name and content")?;
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .ok_or("expected an artifact name")?;
        let content = args
            .get("content")
            .and_then(Value::as_str)
            .ok_or("expected artifact text")?;
        let stem = name
            .strip_suffix(extension)
            .ok_or("unexpected artifact extension")?;
        if stem.is_empty()
            || stem.len() > 80
            || !stem
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err("artifact name must be a single lowercase ASCII filename".into());
        }
        if content.trim().is_empty() || content.len() > MAX_CONTENT || content.contains('\0') {
            return Err("artifact content must contain 1–65536 bytes of text".into());
        }
        if operation == "schema_write" && !serde_json::from_str::<Value>(content)?.is_object() {
            return Err("schema artifact must be a JSON object".into());
        }
        Ok(Self {
            name,
            content,
            directory,
        })
    }

    pub(super) fn relative_path(&self) -> PathBuf {
        Path::new(STATE).join(self.directory).join(self.name)
    }

    pub(super) fn publish(&self) -> Result<()> {
        let root = File::open(super::GUEST)?;
        let state = directory(&root, c".machineroom")?;
        let folder = directory(&state, &CString::new(self.directory)?)?;
        write_new(&folder, &CString::new(self.name)?, self.content.as_bytes())
    }
}

pub(super) fn directory(parent: &File, name: &CStr) -> Result<File> {
    if unsafe { libc::mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) } < 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
    } else {
        parent.sync_all()?;
    }
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_RDONLY | libc::O_CLOEXEC | libc::O_DIRECTORY) as u64;
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_XDEV | libc::RESOLVE_NO_SYMLINKS;
    let descriptor = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            parent.as_raw_fd(),
            name.as_ptr(),
            &how,
            size_of::<libc::open_how>(),
        )
    };
    if descriptor < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(descriptor as i32) })
}

pub(super) fn write_new(parent: &File, name: &CStr, content: &[u8]) -> Result<()> {
    let mut random = [0u8; 16];
    let count = unsafe { libc::getrandom(random.as_mut_ptr().cast(), random.len(), 0) };
    if count != random.len() as isize {
        return Err("could not generate a temporary artifact name".into());
    }
    let temporary = CString::new(format!(".artifact-{:032x}", u128::from_ne_bytes(random)))?;
    let dir = parent.as_raw_fd();
    let descriptor = unsafe {
        libc::openat(
            dir,
            temporary.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC,
            0o600,
        )
    };
    if descriptor < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut file = unsafe { File::from_raw_fd(descriptor) };
    let result = (|| {
        file.write_all(content)?;
        file.sync_all()?;
        if unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                dir,
                temporary.as_ptr(),
                dir,
                name.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })();
    if let Err(error) = result {
        unsafe { libc::unlinkat(dir, temporary.as_ptr(), 0) };
        return Err(error.into());
    }
    parent.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn artifacts_are_confined_to_the_registered_leaf_and_format() {
        let valid = json!({"name":"invoice.json", "content":"{\"type\":\"object\"}"});
        assert_eq!(
            Request::validate("schema_write", &valid)
                .unwrap()
                .relative_path(),
            Path::new(".machineroom/schemas/invoice.json")
        );
        for invalid in [
            json!({"name":"../invoice.json", "content":"{}"}),
            json!({"name":"invoice.md", "content":"{}"}),
            json!({"name":"invoice.json", "content":"[]"}),
            json!({"name":"invoice.json", "content":"{}", "argv":[]}),
        ] {
            assert!(Request::validate("schema_write", &invalid).is_err());
        }
    }

    #[test]
    fn publishing_a_second_artifact_does_not_replace_the_first() {
        let scratch = tempfile::tempdir().unwrap();
        let dir = File::open(scratch.path()).unwrap();
        write_new(&dir, c"artifact.md", b"first").unwrap();
        assert!(write_new(&dir, c"artifact.md", b"second").is_err());
        assert_eq!(
            std::fs::read(scratch.path().join("artifact.md")).unwrap(),
            b"first"
        );
        assert_eq!(scratch.path().read_dir().unwrap().count(), 1);
    }
}
