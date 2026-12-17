use machineroom_runtime::{Result, mcp};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn uid() -> u32 {
    // geteuid takes no arguments and does not fail.
    unsafe { libc::geteuid() }
}

fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SO_PEERCRED fills a ucred for a connected AF_UNIX stream.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if size as usize != size_of::<libc::ucred>() {
        return Err(io::Error::other("invalid peer credentials"));
    }
    Ok(credentials.uid)
}

fn bind_socket(directory: &Path) -> Result<(File, UnixListener)> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(directory.join("mcp.lock"))?;
    let info = lock.metadata()?;
    if !info.is_file() || info.uid() != uid() || info.mode() & 0o077 != 0 {
        return Err("invalid MCP socket lock".into());
    }
    // Keep the exclusive lock for the lifetime of the listener.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    let path = directory.join("mcp.sock");
    match path.symlink_metadata() {
        Ok(info) => {
            if !info.file_type().is_socket() || info.uid() != uid() {
                return Err("refusing to replace an unmanaged MCP socket path".into());
            }
            match UnixStream::connect(&path) {
                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
                    fs::rename(
                        &path,
                        directory.join(format!(".mcp.sock.previous-{timestamp}")),
                    )?;
                }
                _ => return Err("MCP socket is in use".into()),
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;
    Ok((lock, listener))
}

fn serve_socket(tools: mcp::Tools) -> Result<()> {
    const LIMIT: usize = 16;
    let base =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is required")?);
    let info = base.symlink_metadata()?;
    if !base.is_absolute() || !info.is_dir() || info.uid() != uid() || info.mode() & 0o077 != 0 {
        return Err("XDG_RUNTIME_DIR must be a private directory owned by the current user".into());
    }
    let directory = base.join("machineroom");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err.into()),
    }
    let info = directory.symlink_metadata()?;
    if !info.is_dir() || info.uid() != uid() || info.mode() & 0o077 != 0 {
        return Err("invalid Machineroom socket directory".into());
    }
    let (_lock, listener) = bind_socket(&directory)?;
    let active = Arc::new(AtomicUsize::new(0));
    for connection in listener.incoming() {
        let stream = connection?;
        if peer_uid(&stream).ok() != Some(uid()) || active.load(Ordering::Relaxed) >= LIMIT {
            continue;
        }
        active.fetch_add(1, Ordering::Relaxed);
        let peers = Arc::clone(&active);
        let tools = tools.clone();
        let worker = std::thread::Builder::new().spawn(move || {
            let result = (|| {
                stream.set_read_timeout(Some(Duration::from_secs(30)))?;
                stream.set_write_timeout(Some(Duration::from_secs(30)))?;
                mcp::serve(&stream, &stream, &tools)
            })();
            if let Err(error) = result {
                eprintln!("mr-mcp: {error}");
            }
            peers.fetch_sub(1, Ordering::Relaxed);
        });
        if let Err(error) = worker {
            active.fetch_sub(1, Ordering::Relaxed);
            eprintln!("mr-mcp: {error}");
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    // Helpers the runtime spawns (skill scripts, hooks) must not write `__pycache__` into
    // the installed runtime tree, which is covered by its digest.
    unsafe {
        std::env::set_var("PYTHONDONTWRITEBYTECODE", "1");
    }
    // A closed client stream must end the process, not panic inside a write.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let mut args = std::env::args_os().skip(1);
    let mut tools = mcp::Tools {
        project: std::env::current_dir()?,
        runtime: None,
        release: None,
        allow_init: false,
        allow_workspace: false,
        allow_toolchain: false,
    };
    let mut socket = false;
    while let Some(flag) = args.next() {
        let target = match flag.to_str() {
            Some("--repo") => &mut tools.project,
            Some("--runtime") => tools.runtime.insert(PathBuf::new()),
            Some("--release") => tools.release.insert(PathBuf::new()),
            Some("--unix") => {
                socket = true;
                continue;
            }
            Some("--allow-init") => {
                tools.allow_init = true;
                continue;
            }
            Some("--allow-workspace") => {
                tools.allow_workspace = true;
                continue;
            }
            Some("--allow-toolchain") => {
                tools.allow_toolchain = true;
                continue;
            }
            Some("--help" | "-h") => {
                println!(
                    "Usage: mr-mcp [--repo DIR] [--runtime DIR] [--release DIR] [--unix] [--allow-init] [--allow-workspace] [--allow-toolchain]"
                );
                return Ok(());
            }
            _ => return Err("unrecognized mr-mcp argument; use --help".into()),
        };
        *target = PathBuf::from(args.next().ok_or("missing directory")?).canonicalize()?;
    }
    if socket {
        serve_socket(tools)
    } else {
        mcp::serve(io::stdin().lock(), io::stdout().lock(), &tools)
    }
}
