use machineroom_runtime::{
    Result, activation, doctor_fast, registered, sandbox, status, validate_release,
};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "Usage: mr status [--repo DIR] [--json]
       mr doctor --fast --runtime DIR [--json]
       mr doctor --sandbox [--json]
       mr validate --release DIR [--json]
       mr rollback [--runtime DIR] [--json]
       mr run init --repo DIR";

fn python(command: &str, args: &[OsString]) -> Result<u8> {
    let source = PathBuf::from(
        std::env::var_os("MR_SOURCE").ok_or("MR_SOURCE must point to the Python release")?,
    )
    .canonicalize()?;
    let mut process = Command::new("python3");
    match command {
        "status" => {
            process
                .arg(source.join("tools/workspace-router/run.py"))
                .arg("--status");
        }
        "doctor" => {
            process
                .arg(source.join("tools/harness/doctor.py"))
                .arg("--source")
                .arg(&source);
        }
        "validate" => {
            process = Command::new("bash");
            process
                .current_dir(&source)
                .arg(source.join("run-validation.sh"));
        }
        "rollback" => {
            process
                .arg(source.join("tools/harness/installer_cli.py"))
                .arg("runtime-rollback");
        }
        _ => return Err(USAGE.into()),
    };
    Ok(process.args(args).status()?.code().unwrap_or(1) as u8)
}

fn native(command: &str, args: Vec<OsString>) -> Result<Result<Value>> {
    let mut args = args.into_iter();
    let mut path = None;
    let mut fast = false;
    let path_flag = match command {
        "status" => "--repo",
        "doctor" | "rollback" => "--runtime",
        "validate" => "--release",
        _ => return Err(USAGE.into()),
    };
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => {}
            Some("--fast") if command == "doctor" && !fast => fast = true,
            Some(value) if value == path_flag && path.is_none() => {
                path = Some(PathBuf::from(args.next().ok_or("missing directory")?));
            }
            _ => return Err(USAGE.into()),
        }
    }
    match command {
        "status" => Ok(status(&path.unwrap_or(std::env::current_dir()?))),
        "doctor" if fast => Ok(doctor_fast(&path.ok_or(USAGE)?)),
        "validate" => Ok(validate_release(&path.ok_or(USAGE)?)),
        "rollback" => Ok(activation::rollback(path.as_deref())),
        _ => Err(USAGE.into()),
    }
}

fn run() -> Result<u8> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let command = command.to_str().ok_or(USAGE)?;
    if command == "__check-sandbox-scope" {
        sandbox::check_effective_scope()?;
        return Ok(0);
    }
    if command == "__registered-init-scope" {
        let repo = PathBuf::from(args.next().ok_or("missing worktree")?);
        let identity = args.next().ok_or("missing worktree identity")?;
        registered::init_in_scope(&repo, identity.to_str().ok_or("invalid worktree identity")?)?;
        return Ok(0);
    }
    if command == "__registered-init-guest" {
        registered::init_in_guest()?;
        return Ok(0);
    }
    if matches!(command, "-h" | "--help") {
        println!("{USAGE}");
        return Ok(0);
    }
    if command == "--version" {
        println!("mr {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    let args: Vec<_> = args.collect();
    if command == "run" {
        let [operation, flag, repo] = args.as_slice() else {
            return Err(USAGE.into());
        };
        if operation != "init" || flag != "--repo" {
            return Err(USAGE.into());
        }
        let result = registered::run_init(&PathBuf::from(repo))?;
        println!("{result}");
        return Ok(if result["outcome"] == "succeeded" {
            0
        } else {
            3
        });
    }
    if command == "doctor" && args.iter().any(|arg| arg == "--sandbox") {
        if args.iter().any(|arg| arg != "--sandbox" && arg != "--json") {
            return Err(USAGE.into());
        }
        let report = sandbox::preflight()?;
        println!("{report}");
        return Ok(if report["outcome"] == "pass" { 0 } else { 3 });
    }
    match std::env::var("MR_CORE").as_deref() {
        Ok("py") => return python(command, &args),
        Ok("rs") | Err(std::env::VarError::NotPresent) => {}
        _ => return Err("MR_CORE must be py or rs".into()),
    }
    match native(command, args)? {
        Ok(result) => {
            println!("{result}");
            Ok(0)
        }
        Err(error) => {
            println!(
                "{}",
                json!({"outcome": "fail", "detail": error.to_string()})
            );
            Ok(1)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("mr: {error}");
            2.into()
        }
    }
}
