//! Catálogo cerrado, cerrojo y verificación con un `mr` falso que registra su argv.
use machineroom_panel::actions::{
    self, Action, ActionResult, Confirm, Harness, Runner, execute, from_fix,
};
use machineroom_panel::journal;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

/// Los tests de este fichero escriben un script y lo ejecutan. Si otro test hace
/// `fork` mientras el script sigue abierto para escritura, el hijo hereda ese
/// descriptor hasta su `exec` y ejecutar el script falla con ETXTBSY. Se
/// ejecutan de uno en uno.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Runtime falso: `bin/mr` apunta cada argv a `calls.log` y sale con el código
/// de `exit-<subcomando>` si existe (0 si no). `sleep` en el primer argumento
/// lo hace esperar a `release`.
fn fake_runtime(dir: &Path) {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let script = format!(
        r#"#!/bin/sh
echo "$*" >> "{log}"
if [ -f "{dir}/hold" ]; then while [ ! -f "{dir}/release" ]; do sleep 0.05; done; fi
echo "linea de $1"
echo "aviso" >&2
code=0
[ -f "{dir}/exit-$1" ] && code=$(cat "{dir}/exit-$1")
echo '{{"outcome":"done"}}'
exit $code
"#,
        log = dir.join("calls.log").display(),
        dir = dir.display()
    );
    let mr = dir.join("bin/mr");
    std::fs::write(&mr, script).unwrap();
    std::fs::set_permissions(&mr, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn calls(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("calls.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn only_two_doctor_fix_shapes_map_to_actions() {
    let _serial = serial();
    assert_eq!(
        from_fix(&strings(&[
            "mr",
            "install",
            "--harness",
            "opencode",
            "--user",
            "--verify"
        ])),
        Some(Action::ReinstallAgent {
            harness: Harness::Opencode
        })
    );
    assert_eq!(
        from_fix(&strings(&["mr", "install", "--version", "12.6.0"])),
        Some(Action::ReinstallRuntime {
            version: "12.6.0".into()
        })
    );
    for argv in [
        &[
            "mr",
            "install",
            "--harness",
            "all",
            "--repo",
            "/x",
            "--verify",
        ][..],
        &["mr", "uninstall", "--harness", "all", "--user"],
        &["mr", "install", "--version", "12.6.0; rm -rf ~"],
        &["mr", "install", "--harness", "codex", "--user", "--verify"],
        &["sudo", "mr", "install", "--version", "12.6.0"],
        &[
            "mr",
            "install",
            "--harness",
            "all",
            "--user",
            "--verify",
            "--source",
            "/tmp",
        ],
    ] {
        assert_eq!(from_fix(&strings(argv)), None, "{argv:?}");
    }
}

#[test]
fn the_frontend_cannot_smuggle_arguments() {
    let _serial = serial();
    let bad: Result<Action, _> =
        serde_json::from_str(r#"{"id":"reinstall-agent","harness":"all --source /tmp"}"#);
    assert!(bad.is_err());
    let unknown: Result<Action, _> = serde_json::from_str(r#"{"id":"uninstall"}"#);
    assert!(unknown.is_err());
    let version: Action =
        serde_json::from_str(r#"{"id":"reinstall-runtime","version":"1.2.3 --source /x"}"#)
            .unwrap();
    assert!(version.plan(Path::new("/rt")).is_err());
}

#[test]
fn plans_follow_the_catalog() {
    let _serial = serial();
    let rt = Path::new("/rt");
    let agent = Action::ReinstallAgent {
        harness: Harness::GrokBuild,
    }
    .plan(rt)
    .unwrap();
    assert_eq!(
        agent.command,
        strings(&[
            "/rt/bin/mr",
            "install",
            "--harness",
            "grok-build",
            "--user",
            "--runtime",
            "/rt",
            "--verify",
            "--json"
        ])
    );
    assert!(agent.preview.unwrap().contains(&"--dry-run".to_owned()));
    assert_eq!(agent.confirm, Confirm::Normal);
    let update = Action::UpdateApply.plan(rt).unwrap();
    assert_eq!(update.confirm, Confirm::Reinforced);
    assert_eq!(update.confirm_word.as_deref(), Some("actualizar"));
    assert!(update.preview.unwrap().contains(&"--check".to_owned()));
    let rollback = Action::Rollback.plan(rt).unwrap();
    assert_eq!(rollback.confirm, Confirm::Reinforced);
    assert!(rollback.preview.is_none());
    assert_eq!(
        Action::DiagnoseRuntime.plan(rt).unwrap().confirm,
        Confirm::None
    );
    for plan in actions::catalog()
        .iter()
        .map(|action| action.plan(rt).unwrap())
    {
        assert!(
            !plan
                .command
                .iter()
                .any(|arg| arg == "uninstall" || arg == "sudo")
        );
        assert_eq!(plan.command[0], "/rt/bin/mr");
    }
}

#[test]
fn execute_streams_lines_and_reads_the_outcome() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    fake_runtime(dir.path());
    let lines = std::sync::Mutex::new(Vec::new());
    let run = execute(
        &[
            dir.path().join("bin/mr").display().to_string(),
            "diagnose".into(),
        ],
        &|line| lines.lock().unwrap().push((line.stream, line.text)),
    );
    assert!(run.ok());
    assert_eq!(run.outcome.as_deref(), Some("done"));
    let lines = lines.into_inner().unwrap();
    assert!(lines.contains(&("stdout", "linea de diagnose".into())));
    assert!(lines.contains(&("stderr", "aviso".into())));
    let missing = execute(&strings(&["/no/such/mr"]), &|_| {});
    assert_eq!(missing.code, None);
    assert!(!missing.ok());
}

#[test]
fn apply_runs_the_command_then_the_verification() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    fake_runtime(dir.path());
    let runner = Runner::default();
    let action = Action::ReinstallAgent {
        harness: Harness::Opencode,
    };
    let preview = runner.run(&action, dir.path(), true, &|_| {}).unwrap();
    assert_eq!(preview.result, ActionResult::Previewed);
    let applied = runner.run(&action, dir.path(), false, &|_| {}).unwrap();
    assert_eq!(applied.result, ActionResult::Resolved);
    let log = calls(dir.path());
    assert_eq!(log.len(), 3, "{log:?}");
    assert!(log[0].contains("--dry-run"));
    assert!(log[1].starts_with("install --harness opencode --user"));
    assert!(log[2].starts_with("doctor --harness opencode --user"));

    // Verificación que no pasa: «no resuelto» aunque el comando saliera con 0.
    std::fs::write(dir.path().join("exit-doctor"), "1").unwrap();
    let unresolved = runner.run(&action, dir.path(), false, &|_| {}).unwrap();
    assert_eq!(unresolved.result, ActionResult::Unresolved);
    // Comando que falla: no se verifica.
    std::fs::write(dir.path().join("exit-install"), "3").unwrap();
    let before = calls(dir.path()).len();
    let failed = runner.run(&action, dir.path(), false, &|_| {}).unwrap();
    assert_eq!(failed.result, ActionResult::Failed);
    assert!(failed.verify.is_none());
    assert_eq!(calls(dir.path()).len(), before + 1);
    // Sin vista previa: error y nada ejecutado.
    assert!(
        runner
            .run(&Action::Rollback, dir.path(), true, &|_| {})
            .is_err()
    );
    assert_eq!(calls(dir.path()).len(), before + 1);
}

#[test]
fn only_one_action_runs_at_a_time() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    fake_runtime(dir.path());
    std::fs::write(dir.path().join("hold"), "").unwrap();
    let runner = Runner::default();
    let background = {
        let runner = runner.clone();
        let root = dir.path().to_owned();
        std::thread::spawn(move || runner.run(&Action::UpdateCheck, &root, false, &|_| {}))
    };
    // El primero queda dentro del cerrojo hasta que exista `release`.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while runner.busy().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the first action never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let refused = runner.run(&Action::DiagnoseRuntime, dir.path(), false, &|_| {});
    assert!(refused.unwrap_err().contains("ya hay una acción"));
    std::fs::write(dir.path().join("release"), "").unwrap();
    let first = background.join().unwrap().unwrap();
    assert_eq!(first.result, ActionResult::Done);
    assert!(runner.busy().is_none());
    assert_eq!(calls(dir.path()).len(), 1);
}

#[test]
fn journal_keeps_the_latest_entries() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    fake_runtime(dir.path());
    let path = dir.path().join("state/journal.jsonl");
    let outcome = Runner::default()
        .run(&Action::DiagnoseRuntime, dir.path(), false, &|_| {})
        .unwrap();
    for at in 0..(journal::KEEP as u64 + 5) {
        journal::append(
            &path,
            &journal::Entry {
                at,
                outcome: outcome.clone(),
            },
        )
        .unwrap();
    }
    std::fs::write(
        &path,
        std::fs::read_to_string(&path).unwrap() + "no es json\n",
    )
    .unwrap();
    let entries = journal::read(&path);
    assert_eq!(entries.len(), journal::KEEP);
    assert_eq!(entries[0].at, journal::KEEP as u64 + 4);
    assert_eq!(entries[0].outcome.result, ActionResult::Done);
}
