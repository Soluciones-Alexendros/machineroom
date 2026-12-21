use machineroom_runtime::{
    Result, activation, catalog, doctor, doctor_fast, hook, lifecycle, packages, plan_run,
    plan_worker, promote, registered, release, release_lock, render, repair, router, sandbox,
    status, surface, update, validate_release,
};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "Usage: mr status [--repo DIR] [--json]
       mr doctor --fast --runtime DIR [--json]
       mr doctor --sandbox [--json]
       mr doctor [--harness all|codex|opencode|grok-build|claude-code|cursor] [--source DIR] [--target DIR | --user] [--native] [--json]
       mr validate --release DIR [--json]
       mr validate --development [--root DIR] [--check-index] [--skip-pytest]
       mr validate [--root DIR] [--check-index] [--sync-docs] [--json]
       mr validate --root DIR [--print-index|--print-table|--write-index]
       mr package [--root DIR] --out DIR [--check] [--json]
       mr install [--version VERSION] [--source DIR [--allow-unauthenticated]] [--allow-downgrade]
                  [--runtime DIR] [--dry-run] [--json]
                  [--harness all|grok-build|codex|opencode|claude-code] [--repo DIR|--user]
                  [--components skills|full|config] [--verify] [--uninstall]
       mr update [--check|--apply|--auto] [--channel stable|beta] [--maintenance-window HH:MM-HH:MM]
                 [--version VERSION] [--source DIR [--allow-unauthenticated]] [--allow-downgrade] [--runtime DIR] [--json]
       mr uninstall [--harness all|grok-build|codex|opencode|claude-code] [--repo DIR|--user] [--runtime DIR] [--dry-run] [--json]
       mr diagnose [--repo DIR] [--harness all|grok-build|codex|opencode|claude-code] [--source DIR] [--runtime DIR] [--json]
       mr repair [--repo DIR] [--harness all|grok-build|codex|opencode|claude-code] [--source DIR] [--runtime DIR] [--dry-run] [--json]
       mr verify [--repo DIR] [--harness all|grok-build|codex|opencode|claude-code] [--source DIR] [--runtime DIR] [--json]
       mr runtime-sync [--version VERSION | --latest] [--allow-downgrade] [--runtime DIR] [--dry-run] [--json]
       mr rollback [--runtime DIR] [--json]
       mr promote --repo DIR [--run UUID] [--apply] [--json]
       mr route [TEXT] [--repo DIR] [--catalog DIR] [--context] [--top N] [--json]
       mr hook session-start|route-context|shell-gate --protocol claude|grok-tui|cursor
       mr render [--root DIR] [--check] [--json]
       mr surface install|uninstall --surface NAME [--repo DIR] [--source DIR] [--json]
       mr release lock [--root DIR] [--check] [--json]
       mr release lock --append --archive TAR --version VERSION
       mr plan INTENTION [--out PLAN] [--harness NAME] [--repo DIR]
       mr plan close [--repo DIR] [--force]
       mr plan-operation OPERATION
       mr review OPERATION --repo DIR --params -
       mr run OPERATION --repo DIR [--params -]
       mr run PLAN";

fn release_options(command: &str, args: Vec<OsString>) -> Result<release::Options> {
    let mut args = args.into_iter();
    let mut options = release::Options::default();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => {}
            Some("--dry-run") => options.dry_run = true,
            Some("--latest") if command == "runtime-sync" => options.latest = true,
            Some("--allow-downgrade") if matches!(command, "runtime-sync" | "install") => {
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
            Some("--allow-unauthenticated") if command == "install" => {
                options.allow_unauthenticated = true
            }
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

fn argument(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<OsString> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value").into())
}

fn text_argument(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<String> {
    argument(args, flag)?
        .into_string()
        .map_err(|_| format!("{flag} must be UTF-8").into())
}

fn has_harness_flags(args: &[OsString]) -> bool {
    args.iter().any(|arg| {
        matches!(
            arg.to_str(),
            Some("--harness" | "--repo" | "--user" | "--components" | "--verify" | "--uninstall")
        )
    })
}

fn install_command(args: Vec<OsString>) -> Result<u8> {
    let mut request = lifecycle::InstallRequest::default();
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => {}
            Some("--dry-run") => request.release.dry_run = true,
            Some("--allow-downgrade") => request.release.allow_downgrade = true,
            Some("--allow-unauthenticated") => request.release.allow_unauthenticated = true,
            Some("--verify") => request.verify = true,
            Some("--uninstall") => request.uninstall = true,
            Some("--user") => request.user = true,
            Some("--version") if request.release.version.is_none() => {
                request.release.version = Some(text_argument(&mut args, "--version")?);
            }
            Some("--source") if request.release.source.is_none() => {
                request.release.source = Some(PathBuf::from(argument(&mut args, "--source")?));
            }
            Some("--runtime") if request.release.runtime.is_none() => {
                request.release.runtime = Some(PathBuf::from(argument(&mut args, "--runtime")?));
            }
            Some("--repo") if request.repo.is_none() => {
                request.repo = Some(PathBuf::from(argument(&mut args, "--repo")?));
            }
            Some("--harness") if request.harness.is_none() => {
                request.harness = Some(text_argument(&mut args, "--harness")?);
            }
            Some("--components") if request.components.is_none() => {
                request.components = Some(text_argument(&mut args, "--components")?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if request.repo.is_some() && request.user {
        return Err("--repo and --user are mutually exclusive".into());
    }
    let harness = request.harness.as_deref().ok_or(USAGE)?;
    lifecycle::expand_harness(harness)?;
    match request.components.as_deref() {
        None | Some("skills") => {}
        Some("full") if matches!(harness, "grok-build" | "claude-code") => {}
        Some("full") => {
            return Err(
                "--components full is only supported for grok-build and claude-code".into(),
            );
        }
        Some("config") if harness == "opencode" => {}
        Some("config") => {
            return Err("--components config is only supported for opencode".into());
        }
        Some(_) => return Err("--components must be skills|full|config".into()),
    }
    if request.verify && request.uninstall {
        return Err("--verify and --uninstall are mutually exclusive".into());
    }
    let (report, code) = lifecycle::install(&request)?;
    println!("{report}");
    Ok(code)
}

fn update_command(args: Vec<OsString>) -> Result<u8> {
    let mut options = release::Options::default();
    let mut channel = None;
    let mut check = false;
    let mut apply = false;
    let mut auto = false;
    let mut window = None;
    let mut json_output = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--check") => check = true,
            Some("--apply") => apply = true,
            Some("--auto") => auto = true,
            Some("--allow-downgrade") => options.allow_downgrade = true,
            Some("--allow-unauthenticated") => options.allow_unauthenticated = true,
            Some("--version") if options.version.is_none() => {
                options.version = Some(text_argument(&mut args, "--version")?);
            }
            // Offline / air-gapped update from a verified local payload (no `gh`).
            Some("--source") if options.source.is_none() => {
                options.source = Some(PathBuf::from(argument(&mut args, "--source")?));
            }
            Some("--runtime") if options.runtime.is_none() => {
                options.runtime = Some(PathBuf::from(argument(&mut args, "--runtime")?));
            }
            Some("--channel") if channel.is_none() => {
                channel = Some(release::Channel::parse(&text_argument(
                    &mut args,
                    "--channel",
                )?)?);
            }
            Some("--maintenance-window") if window.is_none() => {
                window = Some(update::Window::parse(&text_argument(
                    &mut args,
                    "--maintenance-window",
                )?)?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if check && (apply || auto) || apply && auto {
        return Err("--check, --apply and --auto are mutually exclusive".into());
    }
    if window.is_some() && !auto {
        return Err("--maintenance-window requires --auto".into());
    }
    let channel = channel.unwrap_or_default();
    let mode = if check {
        update::Mode::Check
    } else if auto {
        update::Mode::Auto
    } else {
        update::Mode::Apply
    };
    let request = update::Request {
        release: options,
        channel,
        mode,
        window,
    };
    match update::run(request) {
        Ok((report, code)) => {
            if json_output {
                println!("{report}");
            } else if report["outcome"] == "fail" {
                eprintln!("update: {}", report["detail"].as_str().unwrap_or("failed"));
            } else {
                println!(
                    "update: {} v{} ({})",
                    report["outcome"].as_str().unwrap_or("ok"),
                    report["version"].as_str().unwrap_or("?"),
                    channel.name()
                );
            }
            Ok(code)
        }
        Err(error) => {
            if json_output {
                println!(
                    "{}",
                    json!({"outcome": "fail", "command": "update", "detail": error.to_string()})
                );
            } else {
                eprintln!("update: {error}");
            }
            Ok(1)
        }
    }
}

fn uninstall_command(args: Vec<OsString>) -> Result<u8> {
    let mut harness = None;
    let mut repo = None;
    let mut user = false;
    let mut runtime = None;
    let mut dry_run = false;
    let mut json_output = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--dry-run") => dry_run = true,
            Some("--user") => user = true,
            Some("--harness") if harness.is_none() => {
                harness = Some(text_argument(&mut args, "--harness")?);
            }
            Some("--repo") if repo.is_none() => {
                repo = Some(PathBuf::from(argument(&mut args, "--repo")?));
            }
            Some("--runtime") if runtime.is_none() => {
                runtime = Some(PathBuf::from(argument(&mut args, "--runtime")?));
            }
            _ => return Err(USAGE.into()),
        }
    }
    if repo.is_some() && user {
        return Err("--repo and --user are mutually exclusive".into());
    }
    if harness.is_none() && (repo.is_some() || user) {
        return Err("--repo and --user require --harness".into());
    }
    if let Some(selection) = harness.as_deref() {
        lifecycle::expand_harness(selection)?;
    }
    let (report, code) = lifecycle::uninstall(&lifecycle::UninstallRequest {
        harness,
        repo,
        user,
        runtime,
        dry_run,
    })?;
    if json_output {
        println!("{report}");
    } else {
        println!(
            "uninstall: {} (runtime={}, harnesses={})",
            report["status"].as_str().unwrap_or_default(),
            report["runtime"]["removed"],
            report["harnesses"]
                .as_object()
                .map_or(0, serde_json::Map::len)
        );
    }
    Ok(code)
}

fn package_command(args: Vec<OsString>) -> Result<u8> {
    let mut args = args.into_iter();
    let mut root = None;
    let mut out = None;
    let mut check = false;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--check") => check = true,
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(argument(&mut args, "--root")?));
            }
            Some("--out") if out.is_none() => {
                out = Some(PathBuf::from(argument(&mut args, "--out")?));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let root = root.unwrap_or(std::env::current_dir()?).canonicalize()?;
    let out = std::path::absolute(out.ok_or(USAGE)?)?;
    let report = if check {
        packages::check(&root, &out)?
    } else {
        let manifest = packages::write(&root, &out)?;
        let derived: Vec<Value> = manifest["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|skill| {
                json!({
                    "name": skill["name"], "version": skill["version"],
                    "archive": skill["archive"], "archive_sha256": skill["archive_sha256"],
                    "digest": skill["digest"]
                })
            })
            .collect();
        json!({
            "schema_version": packages::SCHEMA_VERSION, "outcome": "pass",
            "skills": derived.len(), "out": out.clone(), "generated_from": manifest["generated_from"],
            "packages": derived
        })
    };
    let code = u8::from(report["outcome"] != "pass");
    if json_output {
        println!("{report}");
    } else if code == 0 {
        println!("package: {} skills -> {}", report["skills"], out.display());
    } else {
        for error in report["errors"]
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

fn repair_command(command: &str, args: Vec<OsString>) -> Result<u8> {
    let mut options = repair::Options::default();
    let mut json_output = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--json") => json_output = true,
            Some("--dry-run") if command == "repair" && !options.dry_run => options.dry_run = true,
            Some("--repo") if options.repo.is_none() => {
                options.repo = Some(PathBuf::from(argument(&mut args, "--repo")?));
            }
            Some("--harness") if options.harness.is_none() => {
                options.harness = Some(text_argument(&mut args, "--harness")?);
            }
            Some("--source") if options.source.is_none() => {
                options.source = Some(PathBuf::from(argument(&mut args, "--source")?));
            }
            Some("--runtime") if options.runtime.is_none() => {
                options.runtime = Some(PathBuf::from(argument(&mut args, "--runtime")?));
            }
            _ => return Err(USAGE.into()),
        }
    }
    if !matches!(
        options.harness.as_deref(),
        None | Some("all" | "grok-build" | "codex" | "opencode" | "claude-code")
    ) {
        return Err("unsupported harness: use all|grok-build|codex|opencode|claude-code".into());
    }
    let (report, code) = match command {
        "diagnose" => repair::diagnose(&options)?,
        "repair" => repair::repair(&options)?,
        "verify" => repair::verify(&options)?,
        _ => return Err(USAGE.into()),
    };
    if json_output {
        println!("{report}");
    } else {
        let summary = &report["summary"];
        println!(
            "{}: {} (ok={}, missing={}, corrupt={}, mode_drift={}, untracked={})",
            command,
            report["outcome"].as_str().unwrap_or_default(),
            summary["ok"],
            summary["missing"],
            summary["corrupt"],
            summary["mode_drift"],
            summary["untracked"]
        );
        for item in report["files"].as_array().into_iter().flatten() {
            let status = item["status"].as_str().unwrap_or_default();
            if status != "ok" {
                println!("{status} {}", item["path"].as_str().unwrap_or_default());
            }
        }
        if let Some(reason) = report["reason"].as_str() {
            println!("{reason}");
        }
    }
    Ok(code)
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
            Some("--user") => options.user = true,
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
                    "all" | "codex" | "opencode" | "grok-build" | "claude-code" | "cursor"
                ) {
                    return Err("unsupported harness".into());
                }
            }
            _ => return Err(USAGE.into()),
        }
    }
    if options.user {
        // User-scope destinations live under $HOME (OpenCode under XDG); the
        // harness layout resolves each one from this root.
        options.target = options
            .home
            .clone()
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .ok_or("doctor --user requires HOME")?;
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
    let (report, code) = doctor::report(&options)?;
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
    let mut print_index = false;
    let mut print_table = false;
    let mut write_index = false;
    let mut sync_docs = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--root") if root.is_none() => {
                root = Some(PathBuf::from(args.next().ok_or("missing catalog root")?));
            }
            Some("--check-index") => check_index = true,
            Some("--json") => json_output = true,
            Some("--print-index") => print_index = true,
            Some("--print-table") => print_table = true,
            Some("--write-index") => write_index = true,
            Some("--sync-docs") => sync_docs = true,
            _ => return Err(USAGE.into()),
        }
    }
    let exclusive = [
        print_index,
        print_table,
        write_index,
        sync_docs,
        check_index,
    ];
    if exclusive.iter().filter(|flag| **flag).count() > 1
        || (print_index || print_table) && json_output
    {
        return Err(USAGE.into());
    }
    let root = root.unwrap_or(std::env::current_dir()?);
    if print_index || print_table {
        let output = if print_index {
            catalog::index_json(&root)?
        } else {
            catalog::table(&catalog::index(&root)?)
        };
        print!("{output}");
        return Ok(0);
    }
    if write_index {
        catalog::write_index(&root)?;
        println!(
            "Index OK: {} skills",
            catalog::index(&root)?["skills"]
                .as_array()
                .map_or(0, Vec::len)
        );
        return Ok(0);
    }
    let (result, code) = match if sync_docs {
        catalog::sync(&root)
    } else {
        catalog::validate(&root, check_index)
    } {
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

/// Catalog root for `mr route`: the explicit `--catalog`, the project when it is a
/// machineroom checkout, or the runtime this binary belongs to (`<runtime>/bin/mr`).
fn route_catalog(explicit: Option<PathBuf>, repo: &std::path::Path) -> Result<Option<PathBuf>> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    if repo.join("skills").is_dir() {
        return Ok(None);
    }
    let runtime = std::env::current_exe()?
        .parent()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf);
    match runtime {
        Some(root) if root.join("skills").is_dir() => Ok(Some(root)),
        _ => Err("no skill catalog: pass --catalog DIR or run from a checkout or runtime".into()),
    }
}

/// `mr route`: deterministic skill routing (restored after the #138 rebase dropped it;
/// the grok-build `route_context` hook depends on it).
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
    let mut catalog = None;
    let mut context = false;
    let mut top = 3usize;
    let mut json_output = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--context") => context = true,
            Some("--json") => json_output = true,
            Some("--repo") if repo.is_none() => {
                repo = Some(PathBuf::from(argument(&mut args, "--repo")?));
            }
            Some("--catalog") if catalog.is_none() => {
                catalog = Some(PathBuf::from(argument(&mut args, "--catalog")?));
            }
            Some("--top") => {
                top = text_argument(&mut args, "--top")?
                    .parse()
                    .map_err(|_| "--top must be a positive integer")?;
            }
            _ => return Err(USAGE.into()),
        }
    }
    if text.is_empty() && !context {
        return Err(USAGE.into());
    }
    let repo = repo.map_or_else(std::env::current_dir, Ok)?;
    let catalog = route_catalog(catalog, &repo)?;
    let report = router::route(
        &text,
        &router::Options {
            repo,
            catalog,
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
    }
    Ok(0)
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
    // `MR_CORE` was retired in 11.0.0: the native core is the only executor. Any
    // defined value (including the historical `py`/`rs`) is a usage error, so an
    // old script cannot silently keep driving a core that no longer exists.
    if std::env::var_os("MR_CORE").is_some() {
        return Err(
            "MR_CORE was retired in 11.0.0; unset it and use the native mr (ADR-0025)".into(),
        );
    }
    let args: Vec<_> = args.collect();
    if command == "route" {
        return route_command(args);
    }
    if command == "hook" {
        let mut parsed = Vec::new();
        for value in &args {
            parsed.push(
                value
                    .to_str()
                    .ok_or("hook arguments must be UTF-8")?
                    .to_owned(),
            );
        }
        return hook::run(hook::parse_args(&parsed)?).map(|code| code as u8);
    }
    if command == "release" {
        let mut parsed = Vec::new();
        for value in &args {
            parsed.push(
                value
                    .to_str()
                    .ok_or("release arguments must be UTF-8")?
                    .to_owned(),
            );
        }
        return release_lock::run(release_lock::parse_args(&parsed)?);
    }
    if command == "render" {
        let mut parsed = Vec::new();
        for value in &args {
            parsed.push(
                value
                    .to_str()
                    .ok_or("render arguments must be UTF-8")?
                    .to_owned(),
            );
        }
        return render::run(render::parse_args(&parsed)?);
    }
    if command == "surface" {
        let mut parsed = Vec::new();
        for value in &args {
            parsed.push(
                value
                    .to_str()
                    .ok_or("surface arguments must be UTF-8")?
                    .to_owned(),
            );
        }
        return surface::run(surface::parse_args(&parsed)?);
    }
    if command == "promote" {
        return promote_command(args);
    }
    if command == "review" {
        let [operation, repo_flag, repo, params_flag, stdin] = args.as_slice() else {
            return Err(USAGE.into());
        };
        if repo_flag != "--repo" || params_flag != "--params" || stdin != "-" {
            return Err(USAGE.into());
        }
        let params = registered::read_request(std::io::stdin().lock())?;
        let result = match registered::profile(operation.to_str().ok_or("invalid operation")?)? {
            Some(registered::Profile::Operator | registered::Profile::OperatorRead) => {
                registered::verify_operator(
                    operation.to_str().ok_or("invalid operation")?,
                    &PathBuf::from(repo),
                    &params,
                )?
            }
            _ => registered::verify_review(
                operation.to_str().ok_or("invalid operation")?,
                &PathBuf::from(repo),
                &params,
            )?,
        };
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
    if command == "validate" && args.iter().any(|arg| arg == "--development") {
        return development_validate(args);
    }
    if command == "update" {
        return update_command(args);
    }
    if command == "uninstall" {
        return uninstall_command(args);
    }
    if matches!(command, "diagnose" | "repair" | "verify") {
        return repair_command(command, args);
    }
    if command == "install" && has_harness_flags(&args) {
        return install_command(args);
    }
    if command == "package" {
        return package_command(args);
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
    // Helpers the runtime spawns (skill scripts, hooks) must not write `__pycache__` into
    // the installed runtime tree, which is covered by its digest.
    unsafe {
        std::env::set_var("PYTHONDONTWRITEBYTECODE", "1");
    }
    // Rust ignores SIGPIPE by default; restore the default so `mr ... | head`
    // terminates quietly instead of panicking on a closed stdout.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    match run() {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("mr: {error}");
            2.into()
        }
    }
}
