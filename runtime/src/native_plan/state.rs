use crate::{Result, open_at, plan_worker::persist_status, read_bounded, status_from_directory};
use serde_json::{Value, json};
use std::ffi::CStr;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const MAX_PLAN_DOCUMENT: u64 = 8 * 1024 * 1024;

fn create_dir(parent: &File, name: &CStr) -> Result<File> {
    let result = unsafe { libc::mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) };
    if result != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
    }
    Ok(open_at(parent, name, libc::O_DIRECTORY)?)
}

fn lock(dir: &File, name: &CStr, exclusive: libc::c_int) -> io::Result<File> {
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_CREAT,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let file = unsafe { File::from_raw_fd(fd) };
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a regular lock file",
        ));
    }
    loop {
        if unsafe { libc::flock(fd, exclusive) } == 0 {
            return Ok(file);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn fd_path(fd: RawFd) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{fd}"))
}

pub(super) fn ready(repo: &Path) -> Result<bool> {
    let root = File::open(repo)?;
    match open_at(&root, c".machineroom", libc::O_DIRECTORY) {
        Ok(state) => {
            let mut ready = true;
            for name in [c"project.yaml", c"status.yaml"] {
                match open_at(&state, name, libc::O_NONBLOCK) {
                    Ok(file) if file.metadata()?.is_file() => {}
                    Ok(_) => return Err(format!("invalid state file {name:?}").into()),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => ready = false,
                    Err(error) => return Err(error.into()),
                }
            }
            Ok(ready)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match repo.join(".autoworkspace").symlink_metadata() {
                Ok(_) => Err("legacy .autoworkspace state; use migrate_state first".into()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(error.into()),
            }
        }
        Err(error) => Err(error.into()),
    }
}

pub(super) struct Store {
    repo: PathBuf,
    root: File,
    dir: File,
}

impl Store {
    pub(super) fn open(repo: &Path) -> Result<Self> {
        let root = File::open(repo)?;
        let dir = open_at(&root, c".machineroom", libc::O_DIRECTORY)?;
        Ok(Self {
            repo: repo.into(),
            root,
            dir,
        })
    }

    pub(super) fn run_lock(&self) -> Result<Option<File>> {
        let runs = create_dir(&self.dir, c"runs")?;
        match lock(&runs, c".operator.lock", libc::LOCK_EX | libc::LOCK_NB) {
            Ok(lock) => Ok(Some(lock)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn ensure_attached(&self) -> Result<()> {
        let current_root = self.repo.symlink_metadata()?;
        let original_root = self.root.metadata()?;
        if (current_root.dev(), current_root.ino()) != (original_root.dev(), original_root.ino()) {
            return Err("project directory changed during execution".into());
        }
        let current = open_at(&self.root, c".machineroom", libc::O_DIRECTORY)?.metadata()?;
        let original = self.dir.metadata()?;
        if (current.dev(), current.ino()) != (original.dev(), original.ino()) {
            return Err("project state directory changed during execution".into());
        }
        Ok(())
    }

    pub(super) fn load(&self) -> Result<Value> {
        self.ensure_attached()?;
        status_from_directory(&self.dir)
    }

    pub(super) fn update(&self, transform: impl FnOnce(Value) -> Result<Value>) -> Result<Value> {
        self.ensure_attached()?;
        let lock = lock(&self.dir, c"status.yaml.lock", libc::LOCK_EX)?;
        let current = status_from_directory(&self.dir)?;
        let next = transform(current.clone())?;
        if current != next {
            persist_status(&json!({
                "directory_fd": self.dir.as_raw_fd(),
                "lock_fd": lock.as_raw_fd(),
                "status": next,
            }))?;
        }
        Ok(next)
    }

    pub(super) fn ensure_plan(&self, name: &str, data: &Value) -> Result<()> {
        let dir = create_dir(&self.dir, c"plans")?;
        let dir_path = fd_path(dir.as_raw_fd());
        let leaf = std::ffi::CString::new(name)?;
        match open_at(&dir, &leaf, libc::O_NONBLOCK) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut file = tempfile::NamedTempFile::new_in(&dir_path)?;
                writeln!(
                    file,
                    "# Propuesta\n\n```yaml aw-plan\n{}\n```",
                    serde_json::to_string_pretty(data)?
                )?;
                file.as_file().sync_all()?;
                match file.persist_noclobber(dir_path.join(name)) {
                    Ok(_) => dir.sync_all()?,
                    Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) => return Err(error.into()),
        }
        self.verify_plan(name, data)
    }

    pub(super) fn verify_plan(&self, name: &str, data: &Value) -> Result<()> {
        self.ensure_attached()?;
        let dir = open_at(&self.dir, c"plans", libc::O_DIRECTORY)?;
        let leaf = std::ffi::CString::new(name)?;
        let file = open_at(&dir, &leaf, libc::O_NONBLOCK)?;
        let text = String::from_utf8(read_bounded(file, MAX_PLAN_DOCUMENT)?)?;
        let mut blocks = text.lines();
        let mut observed = None;
        while let Some(line) = blocks.next() {
            if line.trim_end_matches(['\t', ' ']) != "```yaml aw-plan" {
                continue;
            }
            let mut block = String::new();
            let mut closed = false;
            for line in blocks.by_ref() {
                if line.trim_end_matches(['\t', ' ']) == "```" {
                    closed = true;
                    break;
                }
                block.push_str(line);
                block.push('\n');
            }
            if !closed {
                return Err("unterminated yaml aw-plan block".into());
            }
            let parsed = serde_json::to_value(yaml_serde::from_str::<yaml_serde::Value>(&block)?)?;
            if observed.replace(parsed).is_some() {
                return Err("expected exactly one yaml aw-plan block".into());
            }
        }
        if observed.as_ref() != Some(data) {
            return Err(format!("plan existente distinto: {name}").into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn project() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join(".machineroom");
        fs::create_dir(&state).unwrap();
        fs::write(state.join("project.yaml"), "").unwrap();
        fs::write(state.join("status.yaml"), "schema_version: 2\ntasks: {}\n").unwrap();
        temp
    }

    #[test]
    fn readiness_separates_missing_from_unsafe_state() {
        let temp = project();
        let state = temp.path().join(".machineroom");
        assert!(ready(temp.path()).unwrap());
        fs::remove_file(state.join("status.yaml")).unwrap();
        assert!(!ready(temp.path()).unwrap());
        fs::create_dir(state.join("status.yaml")).unwrap();
        assert!(ready(temp.path()).is_err());
        fs::remove_dir(state.join("status.yaml")).unwrap();
        symlink("project.yaml", state.join("status.yaml")).unwrap();
        assert!(ready(temp.path()).is_err());
        fs::rename(&state, temp.path().join("moved")).unwrap();
        assert!(!ready(temp.path()).unwrap());
        symlink("moved", &state).unwrap();
        assert!(ready(temp.path()).is_err());
        fs::remove_file(&state).unwrap();
        fs::create_dir(temp.path().join(".autoworkspace")).unwrap();
        let error = ready(temp.path()).unwrap_err().to_string();
        assert!(error.contains("migrate_state"), "{error}");
    }

    #[test]
    fn a_replaced_state_directory_stops_every_operation() {
        let temp = project();
        let repo = temp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        fs::rename(temp.path().join(".machineroom"), repo.join(".machineroom")).unwrap();
        let store = Store::open(&repo).unwrap();
        store.load().unwrap();
        let changed = store
            .update(|mut status| {
                status["advance"] = json!(4);
                Ok(status)
            })
            .unwrap();
        assert_eq!(store.load().unwrap(), changed);

        let state = repo.join(".machineroom");
        fs::rename(&state, repo.join("old")).unwrap();
        fs::create_dir(&state).unwrap();
        let error = store.update(Ok).unwrap_err().to_string();
        assert!(error.contains("state directory changed"), "{error}");
        fs::rename(&repo, temp.path().join("other")).unwrap();
        fs::create_dir(&repo).unwrap();
        let error = store.load().unwrap_err().to_string();
        assert!(error.contains("project directory changed"), "{error}");
    }

    #[test]
    fn locks_are_regular_files_with_one_owner() {
        let temp = project();
        let store = Store::open(temp.path()).unwrap();
        let held = store.run_lock().unwrap();
        assert!(held.is_some());
        assert!(store.run_lock().unwrap().is_none());
        drop(held);
        let path = temp.path().join(".machineroom/runs/.operator.lock");
        fs::remove_file(&path).unwrap();
        let fifo = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        assert!(store.run_lock().is_err());
        fs::remove_file(&path).unwrap();
        symlink("/tmp/victim", &path).unwrap();
        assert!(store.run_lock().is_err());
    }
}
