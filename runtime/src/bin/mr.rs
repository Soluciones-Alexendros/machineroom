use machineroom_runtime::{
    Result, activation, catalog, doctor, doctor_fast, plan_run, plan_worker, promote, registered,
    release, router, sandbox, status, validate_release,
};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "Usage: mr status [--repo DIR] [--json]
       mr doctor --fast --runtime DIR [--json]
       mr doctor --sandbox [--json]
       mr doctor [--harness all|codex|opencode|grok-build] [--source DIR] [--target DIR] [--native] [--fix] [--verify] [--json]
       mr validate --release DIR [--json]
       mr validate --versions [--root DIR] [--json]
       mr release lock DIR [--out FILE] [--force] [--json]
       mr release verify DIR [--json]
       mr validate --development [--root DIR] [--check-index] [--skip-pytest]
       mr validate [--root DIR] [--check-index] [--json]
       mr install [--version VERSION] [--source DIR] [--runtime DIR] [--harness all|grok-build|codex|opencode] [--repo DIR] [--user] [--verify] [--dry-run] [--json]
       mr runtime-sync [--version VERSION | --latest] [--allow-downgrade] [--runtime DIR] [--dry-run] [--json]
       mr rollback [--runtime DIR] [--json]
       mr route TEXT [--repo DIR] [--context] [--top N] [--json]
       mr promote --repo DIR [--run UUID] [--apply] [--json]
       mr plan INTENTION [--out PLAN] [--harness NAME] [--repo DIR]
       mr plan-operation OPERATION
       mr review OPERATION --repo DIR --params -
       mr run OPERATION --repo DIR [--params -]
       mr run PLAN";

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
        "install" | "runtime-sync" | "rollback" => {
            process
                .arg(source.join("tools/harness/installer_cli.py"))
                .arg(match command {
                    "install" => "runtime-install",
                    "runtime-sync" => "runtime-update",
                    _ => "runtime-rollback",
                });
        }
        _ => return Err(USAGE.into()),
    };
    Ok(process.args(args).status()?.code().unwrap_or(1) as u8)
}

fn release_options(command: &str, args: Vec<OsString>) -> Result<release::Options> {
    let mut args = args.into_iter();
    let mut options = release::Options::default();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => {}
            Some("--dry-run") => options.dry_run = true,
            Some("--latest") if command == "runtime-sync" => options.latest = true,
            Some("--allow-downgrade") if command == "runtime-sync" => {
                options.allow_downgrade = true
            }
            Some("--version") if options.version.is_none() => {
                options.version = Some(
                    args.next()
                        .and_then(|value| value.into_string().ok())
                        .ok_or("missing version")?,
                );
            }
            Some("--source") if command == "install" && options.source.is_none() => {
                options.source = Some(PathBuf::from(args.next().ok_or("missing release source")?));
            }
            Some("--harness") if command == "install" && options.harness.is_none() => {
                let harness = args
                    .next()
                    .and_then(|value| value.into_string().ok())
                    .ok_or("missing install harness")?;
                if !matches!(
                    harness.as_str(),
                    "all" | "codex" | "opencode" | "grok-build"
                ) {
                    return Err("unsupported harness".into());
                }
                options.harness = Some(harness);
            }
            Some("--repo") if command == "install" && options.repo.is_none() => {
                options.repo = Some(PathBuf::from(args.next().ok_or("missing install repo")?));
            }
            Some("--user") if command == "install" => options.user = true,
            Some("--verify") if command == "install" => options.verify = true,
            Some("--runtime") if options.runtime.is_none() => {
                options.runtime = Some(PathBuf::from(
                    args.next().ok_or("missing runtime directory")?,
                ));
            }
            _ => return Err(USAGE.into()),
        }
    }
    if options.latest && options.version.is_some() {
        return Err("--version and --latest are mutually exclusive".into());
    }
    Ok(options)
}

fn harness_doctor(args: Vec<OsString>) -> Result<u8> {
    let mut options = doctor::Options::default();
    let mut json_output = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut arg = || args.next().ok_or("doctor flag requires a value");
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--native") => options.native = true,
            Some("--full") => options.full = true,
            Some("--check-home") => options.check_home = true,
            Some("--fix") => options.fix = true,
            Some("--verify") => options.verify = true,
            Some("--target") => options.target = PathBuf::from(arg()?),
            Some("--source") => options.source = Some(PathBuf::from(arg()?)),
            Some("--home") => options.home = Some(PathBuf::from(arg()?)),
            Some("--expected-version") => {
                options.expected_version =
                    Some(arg()?.into_string().map_err(|_| "invalid version")?);
            }
            Some("--harness") => {
                options.harness = arg()?.into_string().map_err(|_| "invalid harness")?;
                if !matches!(
                    options.harness.as_str(),
                    "all" | "codex" | "opencode" | "grok-build"
                ) {
                    return Err("unsupported harness".into());
                }
            }
            _ => return Err(USAGE.into()),
        }
    }
    let source = options.source.as_deref().unwrap_or(&options.target);
    if !options.target.is_dir() || !source.is_dir() {
        let absolute =
            |path: &std::path::Path| path.canonicalize().or_else(|_| std::path::absolute(path));
        eprintln!(
            "ERROR: target/source is not a directory: {} / {}",
            absolute(&options.target)?.display(),
            absolute(source)?.display()
        );
        return Ok(2);
    }
    let (report, code) = if options.fix {
        doctor::repair(&options)?
    } else {
        doctor::report(&options)?
    };
    if json_output {
        println!("{report}");
    } else {
        println!(
            "{}: {}",
            options.harness,
            report["outcome"].as_str().unwrap_or_default()
        );
        for reason in report["reasons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            println!("{reason}");
        }
    }
    Ok(code)
}

fn catalog_validate(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let mut root = None;
    let mut check_index = false;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(args.next().ok_or("missing catalog root")?));
            }
            Some("--check-index") => check_index = true,
            Some("--json") => json_output = true,
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.unwrap_or(std::env::current_dir()?);
    let (result, code) = match catalog::validate(&root, check_index) {
        Ok(report) => {
            let code = u8::from(report["outcome"] != "pass");
            (report, code)
        }
        Err(error) => (json!({"outcome": "fail", "errors": [error.to_string()]}), 1),
    };
    if json_output {
        println!("{result}");
    } else if code == 0 {
        println!("Index OK: {} skills", result["skills"]);
    } else {
        for error in result["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            eprintln!("FAIL {error}");
        }
    }
    Ok(code)
}

fn development_validate(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let mut root = None;
    let mut forwarded = Vec::new();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--development") => {}
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(
                    args.next().ok_or("missing development root")?,
                ));
            }
            Some("--check-index" | "--skip-pytest" | "--pytest-only" | "--smoke-only") => {
                forwarded.push(flag);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.unwrap_or(std::env::current_dir()?).canonicalize()?;
    let gate = root.join("run-validation.sh");
    if !gate.is_file() {
        return Err("development root is missing run-validation.sh".into());
    }
    let result = Command::new("bash")
        .arg(gate)
        .args(forwarded)
        .current_dir(root)
        .status()?;
    Ok(result
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(1))
}

fn route_command(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter().peekable();
    let mut words = Vec::new();
    while let Some(next) = args.peek() {
        if next.to_str().is_some_and(|value| value.starts_with("--")) {
            break;
        }
        words.push(
            args.next()
                .and_then(|value| value.into_string().ok())
                .ok_or("route text must be UTF-8")?,
        );
    }
    let text = words.join(" ");
    let mut repo = None;
    let mut context = false;
    let mut top = 3usize;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--context") => context = true,
            Some("--json") => json_output = true,
            Some("--repo") if repo.is_none() => {
                repo = Some(PathBuf::from(args.next().ok_or("missing route repo")?));
            }
            Some("--top") => {
                top = args
                    .next()
                    .and_then(|value| value.into_string().ok())
                    .and_then(|value| value.parse().ok())
                    .ok_or("invalid route top")?;
            }
            _ => return Err(USAGE.into()),
        }
    }
    if text.is_empty() && !context {
        return Err(USAGE.into());
    }
    let report = router::route(
        &text,
        &router::Options {
            repo: repo.map_or_else(std::env::current_dir, Ok)?,
            context,
            top,
        },
    )?;
    if json_output {
        println!("{report}");
    } else {
        for row in report["results"].as_array().into_iter().flatten() {
            println!(
                "{:.2} {} [{}]",
                row["score"].as_f64().unwrap_or_default(),
                row["name"].as_str().unwrap_or_default(),
                row["score_kind"].as_str().unwrap_or_default()
            );
        }
        if report["abstain"] == true {
            eprintln!("ABSTAIN: no lexical or contextual signal");
        }
    }
    Ok(u8::from(report["outcome"] != "pass") * 3)
}

fn promote_command(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let mut repo = None;
    let mut run = None;
    let mut apply = false;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--apply") => apply = true,
            Some("--repo") if repo.is_none() => {
                repo = Some(PathBuf::from(args.next().ok_or("missing promote repo")?));
            }
            Some("--run") if run.is_none() => {
                run = Some(
                    args.next()
                        .and_then(|value| value.into_string().ok())
                        .ok_or("missing promote run")?,
                );
            }
            _ => return Err(USAGE.into()),
        }
    }
    let repo = repo.map_or_else(std::env::current_dir, Ok)?;
    let report = match promote::promote(&repo, run.as_deref(), apply) {
        Ok(report) => report,
        Err(error) => {
            if json_output {
                println!(
                    "{}",
                    json!({"outcome": "fail", "detail": error.to_string()})
                );
            } else {
                eprintln!("promote: {error}");
            }
            return Ok(1);
        }
    };
    if json_output {
        println!("{report}");
    } else {
        println!(
            "promote: {} (run={}, applied={})",
            report["outcome"].as_str().unwrap_or_default(),
            report["run_id"].as_str().unwrap_or_default(),
            report["applied"]
        );
    }
    Ok(u8::from(report["outcome"] != "pass"))
}

fn versions_validate(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let mut root = None;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--versions") => {}
            Some("--json") => json_output = true,
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(args.next().ok_or("missing versions root")?));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.unwrap_or(std::env::current_dir()?).canonicalize()?;
    let report = release::versions(&root)?;
    if json_output {
        println!("{report}");
    } else if report["outcome"] == "pass" {
        println!(
            "Versions OK: {}",
            report["version"].as_str().unwrap_or_default()
        );
    } else {
        for check in report["checks"].as_array().into_iter().flatten() {
            if check["outcome"] != "pass" {
                eprintln!("FAIL {}", check["detail"].as_str().unwrap_or_default());
            }
        }
    }
    Ok(u8::from(report["outcome"] != "pass"))
}

fn release_command(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let operation = args.next().ok_or(USAGE)?;
    let operation = operation.to_str().ok_or(USAGE)?;
    let mut root = None;
    let mut out = None;
    let mut force = false;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--force") if operation == "lock" => force = true,
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(args.next().ok_or("missing release root")?));
            }
            Some("--out") if operation == "lock" && out.is_none() => {
                out = Some(PathBuf::from(args.next().ok_or("missing lock output")?));
            }
            value if root.is_none() && !value.is_some_and(|value| value.starts_with('-')) => {
                root = Some(PathBuf::from(flag));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.ok_or(USAGE)?;
    let report = match operation {
        "lock" => release::write_lock(&root, out.as_deref(), force)?,
        "verify" => release::verify(&root)?,
        _ => return Err(USAGE.into()),
    };
    if json_output {
        println!("{report}");
    } else {
        println!(
            "{}: {}",
            operation,
            report["outcome"].as_str().unwrap_or_default()
        );
    }
    Ok(u8::from(report["outcome"] != "pass"))
}

fn native(command: &str, args: Vec<OsString>) -> Result<Result<Value>> {
    if matches!(command, "install" | "runtime-sync") {
        return Ok(release::install(&release_options(command, args)?));
    }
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
    if command == "__plan-worker" {
        plan_worker::run()?;
        return Ok(0);
    }
    if command == "__plan-scheduler" {
        plan_worker::schedule()?;
        return Ok(0);
    }
    if command == "__grok-adapter" {
        return plan_run::exec_grok(&args.collect::<Vec<_>>());
    }
    if command == "__check-sandbox-scope" {
        sandbox::check_effective_scope()?;
        return Ok(0);
    }
    if command == "__registered-scope" {
        let repo = PathBuf::from(args.next().ok_or("missing worktree")?);
        let identity = args.next().ok_or("missing worktree identity")?;
        let operation = args.next().ok_or("missing operation")?;
        registered::run_in_scope(
            &repo,
            identity.to_str().ok_or("invalid worktree identity")?,
            operation.to_str().ok_or("invalid operation")?,
        )?;
        return Ok(0);
    }
    if command == "__registered-guest" {
        let operation = args.next().ok_or("missing operation")?;
        registered::run_in_guest(operation.to_str().ok_or("invalid operation")?)?;
        return Ok(0);
    }
    if command == "__registered-toolchain-publish" {
        let operation = args.next().ok_or("missing operation")?;
        registered::publish_toolchain_artifact(operation.to_str().ok_or("invalid operation")?)?;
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
    if command == "route" {
        return route_command(args);
    }
    if command == "promote" {
        return promote_command(args);
    }
    if command == "release" {
        return release_command(args);
    }
    if command == "review" {
        let [operation, repo_flag, repo, params_flag, stdin] = args.as_slice() else {
            return Err(USAGE.into());
        };
        if repo_flag != "--repo" || params_flag != "--params" || stdin != "-" {
            return Err(USAGE.into());
        }
        let params = registered::read_request(std::io::stdin().lock())?;
        let result = registered::verify_review(
            operation.to_str().ok_or("invalid operation")?,
            &PathBuf::from(repo),
            &params,
        )?;
        println!("{result}");
        return Ok(0);
    }
    if command == "plan" {
        return plan_run::generate(&args);
    }
    if command == "plan-operation" {
        let [operation] = args.as_slice() else {
            return Err(USAGE.into());
        };
        let operation = operation.to_str().ok_or("invalid operation")?;
        println!("{}", registered::operator_preflight(operation)?);
        return Ok(3);
    }
    if command == "run" {
        if let [plan] = args.as_slice() {
            if plan == "--help" || plan == "-h" {
                println!("{USAGE}");
                return Ok(0);
            }
            return plan_run::execute(&PathBuf::from(plan));
        }
        let (operation, repo, params) = match args.as_slice() {
            [operation, flag, repo] if flag == "--repo" => (operation, repo, serde_json::json!({})),
            [operation, flag, repo, input, stdin]
                if flag == "--repo" && input == "--params" && stdin == "-" =>
            {
                (
                    operation,
                    repo,
                    registered::read_request(std::io::stdin().lock())?,
                )
            }
            _ => return Err(USAGE.into()),
        };
        let result = registered::run(
            operation.to_str().ok_or("invalid operation")?,
            &PathBuf::from(repo),
            &params,
        )?;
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
    if command == "validate" && args.iter().any(|arg| arg == "--versions") {
        return versions_validate(args);
    }
    if command == "validate" && args.iter().any(|arg| arg == "--development") {
        return development_validate(args);
    }
    match std::env::var("MR_CORE").as_deref() {
        Ok("py") => return python(command, &args),
        Ok("rs") | Err(std::env::VarError::NotPresent) => {}
        _ => return Err("MR_CORE must be py or rs".into()),
    }
    if command == "doctor" && !args.iter().any(|arg| arg == "--fast") {
        return harness_doctor(args);
    }
    if command == "validate" && !args.iter().any(|arg| arg == "--release") {
        return catalog_validate(args);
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
