//! `mr update` orchestration: channels, modes, maintenance window and migrations.
//!
//! `release::install` still owns acquisition, verification and atomic activation.
//! This module resolves the target version of a channel, refuses to download when
//! the runtime is already up to date, defers outside a maintenance window, and
//! runs the project state migrations before the postvalidation.
use crate::{Result, doctor_fast, migrations, release, status};
use semver::Version;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub use release::Channel;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Check,
    Apply,
    Auto,
}

pub struct Request {
    pub release: release::Options,
    pub channel: Channel,
    pub mode: Mode,
    pub window: Option<Window>,
}

/// `HH:MM-HH:MM` local-time interval. A window that starts after it ends wraps
/// midnight; equal bounds mean "always open".
pub struct Window {
    start: u16,
    end: u16,
}

impl Window {
    pub fn parse(value: &str) -> Result<Self> {
        let (start, end) = value
            .split_once('-')
            .ok_or("--maintenance-window must be HH:MM-HH:MM")?;
        Ok(Self {
            start: clock(start)?,
            end: clock(end)?,
        })
    }

    pub fn label(&self) -> String {
        format!(
            "{:02}:{:02}-{:02}:{:02}",
            self.start / 60,
            self.start % 60,
            self.end / 60,
            self.end % 60
        )
    }

    fn contains(&self, minute: u16) -> bool {
        if self.start == self.end {
            return true;
        }
        if self.start < self.end {
            (self.start..self.end).contains(&minute)
        } else {
            minute >= self.start || minute < self.end
        }
    }
}

fn clock(value: &str) -> Result<u16> {
    let (hour, minute) = value
        .split_once(':')
        .ok_or("--maintenance-window must be HH:MM-HH:MM")?;
    let hour: u16 = hour
        .parse()
        .map_err(|_| "--maintenance-window hours must be numeric")?;
    let minute: u16 = minute
        .parse()
        .map_err(|_| "--maintenance-window minutes must be numeric")?;
    if hour > 23 || minute > 59 {
        return Err("--maintenance-window must be HH:MM-HH:MM".into());
    }
    Ok(hour * 60 + minute)
}

fn now_minutes() -> Result<u16> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    // `libc` deprecates the `time_t` alias while musl moves to 64-bit, but it is
    // still the parameter type of `localtime_r`; keep the alias for ABI safety.
    #[allow(deprecated)]
    let time = libc::time_t::try_from(seconds).map_err(|_| "system clock out of range")?;
    let mut local = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `time` is a valid timestamp and `local` points to writable memory
    // for the duration of the call; the result is checked for null.
    let result = unsafe { libc::localtime_r(&time, local.as_mut_ptr()) };
    if result.is_null() {
        return Err("cannot resolve the local time".into());
    }
    // SAFETY: `localtime_r` returned a non-null pointer, so it initialized `local`.
    let local = unsafe { local.assume_init() };
    Ok(u16::try_from(local.tm_hour * 60 + local.tm_min).unwrap_or(0))
}

/// Run one `mr update` invocation. The returned report is already in the JSON
/// contract printed by the CLI; the exit code distinguishes success (`0`) from a
/// refused or failed update (`1`). Usage errors are returned as `Err` (exit `2`).
pub fn run(request: Request) -> Result<(Value, u8)> {
    let channel = request.channel;
    if request.mode == Mode::Auto
        && let Some(window) = &request.window
        && !window.contains(now_minutes()?)
    {
        return Ok((
            json!({
                "outcome": "deferred", "channel": channel.name(),
                "window": window.label(),
                "detail": "outside the maintenance window; nothing was written"
            }),
            0,
        ));
    }
    let repository = release::repository();
    let target = match &request.release.version {
        Some(version) => Version::parse(version)?,
        None => release::latest(&repository, channel)?,
    };
    let installed = release::installed(request.release.runtime.as_deref())?;
    if let Some((_, local)) = &installed
        && *local == target
    {
        return Ok((
            json!({
                "outcome": "up_to_date", "channel": channel.name(),
                "version": target.to_string(),
                "detail": "the installed runtime already matches the channel"
            }),
            0,
        ));
    }
    let mut options = request.release;
    options.update = true;
    options.channel = channel;
    options.version = Some(target.to_string());
    options.dry_run = request.mode == Mode::Check;
    let mut report = match release::install(&options) {
        Ok(report) => report,
        Err(error) => return Ok((failure(error), 1)),
    };
    report["channel"] = json!(channel.name());
    if request.mode == Mode::Check {
        report["outcome"] = json!("checked");
        return Ok((report, 0));
    }
    let project = std::env::current_dir()?;
    match migrations::apply(&project) {
        Ok(migrated) => report["migrations"] = migrated,
        Err(error) => {
            report["outcome"] = json!("fail");
            report["migrations"] = json!({"outcome": "fail", "detail": error.to_string()});
            return Ok((report, 1));
        }
    }
    let destination = report["destination"]
        .as_str()
        .ok_or("update report is missing its destination")?;
    match doctor_fast(Path::new(destination)) {
        Ok(verification) => report["verify"] = verification,
        Err(error) => {
            report["outcome"] = json!("fail");
            report["detail"] = json!(format!("runtime postvalidation failed: {error}"));
            return Ok((report, 1));
        }
    }
    if project_state(&project) {
        match status(&project) {
            Ok(state) => report["project_schema"] = state["schema_version"].clone(),
            Err(error) => {
                report["outcome"] = json!("fail");
                report["detail"] = json!(format!("project state postvalidation failed: {error}"));
                return Ok((report, 1));
            }
        }
    }
    report["outcome"] = json!("applied");
    Ok((report, 0))
}

fn project_state(project: &Path) -> bool {
    fs::symlink_metadata(project.join(".machineroom")).is_ok_and(|metadata| metadata.is_dir())
}

fn failure(error: Box<dyn std::error::Error>) -> Value {
    json!({"outcome": "fail", "command": "update", "detail": error.to_string()})
}
