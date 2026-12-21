//! Lógica de los comandos del panel, sin ventana, y lo que el panel dice cuando
//! `mr` falla o responde algo raro.
use machineroom_panel::actions::{Action, ActionResult, Runner, execute};
use machineroom_panel::probe::{Prober, Schedule, Source};
use machineroom_panel::status::{self, Activity, Finding, Lamp, Led, Snapshot};
use machineroom_panel::{alerts, cache, cli, commands, journal, report, tray};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Mismo motivo que en `actions.rs`: escribir y ejecutar scripts en paralelo da
/// ETXTBSY.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mr(dir: &Path, body: &str) {
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let mr = dir.join("bin/mr");
    std::fs::write(&mr, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&mr, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn snapshot(led: Led) -> Snapshot {
    Snapshot {
        runtime: "/home/ana/rt".into(),
        version: None,
        lamps: vec![Lamp {
            id: "runtime".into(),
            label: "Runtime".into(),
            led,
            summary: String::new(),
            findings: vec![Finding {
                id: "x".into(),
                severity: "error".into(),
                detail: "/home/anabel/f y /home/ana".into(),
                ..Finding::default()
            }],
            checks: Vec::new(),
        }],
        checked_at: 7,
        cached: false,
        delta: Default::default(),
    }
}

#[test]
fn the_report_needs_a_check_and_a_known_format() {
    let empty = Prober::default();
    assert!(
        commands::export(&empty, "json", "/home/ana")
            .unwrap_err()
            .contains("todavía no hay")
    );
    let prober = Prober::new(Some(snapshot(Led::Red)));
    let markdown = commands::export(&prober, "markdown", "/home/ana").unwrap();
    assert!(markdown.contains("- Runtime: `~/rt` (versión desconocida)"));
    let json: Value =
        serde_json::from_str(&commands::export(&prober, "json", "/home/ana").unwrap()).unwrap();
    assert_eq!(json["runtime"], "~/rt");
    assert_eq!(
        commands::export(&prober, "pdf", "/home/ana").unwrap_err(),
        "formato desconocido: pdf"
    );
}

#[test]
fn only_the_home_directory_itself_is_shortened() {
    let text = report::markdown(&snapshot(Led::Red), "/home/ana");
    assert!(text.contains("/home/anabel/f y ~"), "{text}");
    let text = report::markdown(&snapshot(Led::Red), "/");
    assert!(text.contains("/home/ana/rt"), "{text}");
}

#[test]
fn an_action_is_logged_and_asks_for_a_new_check_only_if_it_changed_something() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let journal_file = dir.path().join("state/journal.jsonl");
    let paths = (dir.path(), &*journal_file);
    let sync = Action::RuntimeSync;
    mr(dir.path(), "echo hola\nexit 0");
    let runner = Runner::default();

    let lines = Mutex::new(Vec::new());
    let run = |action: &Action, preview| {
        let prober = Prober::default();
        let entry = commands::run_action(&runner, &prober, paths, action, preview, &|line| {
            lines.lock().unwrap().push(line.text);
        });
        (entry, prober.requested())
    };
    let (entry, asked) = run(&sync, true);
    assert_eq!(entry.unwrap().outcome.result, ActionResult::Previewed);
    assert!(!asked);
    let (entry, asked) = run(&Action::UpdateCheck, false);
    assert_eq!(entry.unwrap().outcome.result, ActionResult::Done);
    assert!(!asked);
    let (entry, asked) = run(&sync, false);
    assert_eq!(entry.unwrap().outcome.result, ActionResult::Resolved);
    assert!(asked);
    assert!(lines.lock().unwrap().contains(&"hola".to_owned()));
    // También si falla: pudo quedarse a medias.
    mr(dir.path(), "exit 5");
    let (entry, asked) = run(&sync, false);
    assert_eq!(entry.unwrap().outcome.result, ActionResult::Failed);
    assert!(asked);
    assert_eq!(journal::read(&journal_file).len(), 4);

    let invalid = Action::ReinstallRuntime {
        version: "1; rm".into(),
    };
    let (entry, asked) = run(&invalid, false);
    assert!(entry.unwrap_err().contains("versión no válida"));
    assert!(!asked);
    assert_eq!(journal::read(&journal_file).len(), 4);
    assert_eq!(commands::plans(dir.path()).len(), 9);
}

#[test]
fn publishing_saves_the_cache_and_alerts_once_per_worsening() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("panel/snapshot.json");
    let last = Mutex::new(None);
    let publish = |led| commands::publish(&last, &file, &snapshot(led));
    assert_eq!(publish(Led::Green), None);
    assert_eq!(
        publish(Led::Red),
        Some(alerts::Alert {
            title: "MachineRoom: Runtime en rojo".into(),
            body: "x. Abre el panel para ver el remedio.".into(),
        })
    );
    assert_eq!(publish(Led::Red), None);
    assert_eq!(cache::load(&file).unwrap().overall(), Led::Red);
}

#[test]
fn output_that_is_not_utf8_does_not_cut_the_command_short() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    mr(
        dir.path(),
        "printf 'mal \\377 byte\\n'\nsleep 0.2\necho sigue || exit 9\necho '{\"outcome\":\"pass\"}'\necho 42 >&2",
    );
    let argv = [dir.path().join("bin/mr").to_string_lossy().into_owned()];
    let run = execute(&argv, &|_| {});
    assert_eq!(run.code, Some(0), "{run:?}");
    assert!(run.tail.contains(&"mal \u{fffd} byte".to_owned()));
    assert!(run.tail.contains(&"sigue".to_owned()), "{run:?}");
    assert_eq!(run.outcome.as_deref(), Some("pass"));

    assert_eq!(execute(&[], &|_| {}).code, None);
    let missing = execute(&["/no/existe".to_owned()], &|_| {});
    assert_eq!(missing.code, None);
    assert!(missing.tail[0].contains("no se pudo lanzar"));
}

#[test]
fn agents_are_never_green_when_the_doctor_gave_no_report() {
    let fast = json!({"outcome": "pass", "version": "1.2.3"});
    for report in [Value::Null, json!({}), json!({"checks": "roto"})] {
        let lamps = status::classify(&report, &fast, &Activity::default());
        assert_eq!(lamps[0].led, Led::Red, "{:?}", lamps[0]);
        assert_eq!(lamps[0].findings[0].id, "doctor-report");
        for lamp in &lamps[1..] {
            assert_eq!(lamp.led, Led::Amber, "{lamp:?}");
            assert!(!lamp.findings.is_empty());
        }
    }
}

#[test]
fn reading_the_installed_runtime_runs_both_doctors() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let missing = status::build(dir.path(), &Value::Null, &Value::Null, &Activity::default());
    assert_eq!(missing.overall(), Led::Red);
    assert_eq!(missing.lamps[0].findings[0].id, "runtime-missing");

    mr(dir.path(), "echo \"[\\\"$*\\\"]\"");
    let root = dir.path().display();
    assert_eq!(
        status::read_full(dir.path())[0],
        format!("doctor --harness all --user --source {root} --json")
    );
    assert_eq!(
        status::read_fast(dir.path())[0],
        format!("doctor --fast --runtime {root} --json")
    );
    mr(dir.path(), "echo no es json");
    assert_eq!(status::read_fast(dir.path()), Value::Null);
    assert_eq!(status::read_full(Path::new("/no/existe")), Value::Null);
    let activity = status::activity(Path::new("/no/existe"));
    assert!(activity.processes.is_empty());
}

/// Cada comprobación completa espera a que el test la suelte con su versión.
struct Gated {
    runtime: PathBuf,
    started: Sender<()>,
    release: Receiver<&'static str>,
    version: Mutex<&'static str>,
}

impl Source for Gated {
    fn runtime(&self) -> PathBuf {
        self.runtime.clone()
    }
    fn full(&self, _: &Path) -> Value {
        self.started.send(()).unwrap();
        *self.version.lock().unwrap() = self.release.recv().unwrap();
        json!({"checks": []})
    }
    fn fast(&self, _: &Path) -> Value {
        json!({"outcome": "pass", "version": *self.version.lock().unwrap()})
    }
    fn activity(&self) -> Activity {
        Activity::default()
    }
}

#[test]
fn a_refresh_never_settles_for_the_check_that_was_already_running() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("bin")).unwrap();
    std::fs::write(dir.path().join("bin/mr"), "").unwrap();
    let (started, on_start) = channel();
    let (free, release) = channel();
    let prober = Prober::default();
    let source = Gated {
        runtime: dir.path().to_owned(),
        started,
        release,
        version: Mutex::new(""),
    };
    let schedule = Schedule {
        tick: Duration::from_millis(5),
        fast_every: Duration::from_secs(600),
        full_every: Duration::from_secs(600),
    };
    let worker = prober.spawn(source, schedule, |_| {});
    let wait = Duration::from_secs(10);
    on_start.recv_timeout(wait).unwrap();
    // La primera sigue en marcha cuando se pide otra.
    let waiting = {
        let prober = prober.clone();
        std::thread::spawn(move || prober.refresh_blocking(wait))
    };
    while !prober.requested() {
        std::thread::sleep(Duration::from_millis(1));
    }
    free.send("vieja").unwrap();
    on_start.recv_timeout(wait).unwrap();
    free.send("nueva").unwrap();
    let fresh = waiting.join().unwrap().unwrap();
    assert_eq!(fresh.version.as_deref(), Some("nueva"));

    // Con el planificador parado no se queda esperando.
    prober.stop();
    worker.join().unwrap();
    assert!(prober.refresh_blocking(wait).is_some());
    let idle = Prober::default();
    assert_eq!(idle.refresh_blocking(Duration::from_millis(20)), None);
}

#[test]
fn the_tray_says_the_same_as_the_worst_lamp() {
    for (led, words, rgb) in [
        (Led::Green, "todo correcto", [0x22, 0xa4, 0x47]),
        (Led::Blue, "en funcionamiento", [0x16, 0x77, 0xff]),
        (Led::Amber, "hay avisos", [0xe6, 0x9a, 0x00]),
        (Led::Red, "hay errores", [0xe0, 0x35, 0x2b]),
    ] {
        assert!(tray::tooltip(Some(&snapshot(led))).ends_with(words));
        assert_eq!(tray::color(led), rgb);
        assert!(cli::text(Some(&snapshot(led)), 7 + 7200).ends_with("hace 2 h"));
    }
    assert!(tray::tooltip(None).ends_with("comprobando…"));
    assert!(cli::text(None, 0).starts_with("sin datos"));
    // Los colores son los de la hoja de estilos.
    let css = include_str!("../../src/styles.css").to_lowercase();
    for led in [Led::Green, Led::Blue, Led::Amber, Led::Red] {
        let [r, g, b] = tray::color(led);
        assert!(css.contains(&format!("#{r:02x}{g:02x}{b:02x}")), "{led:?}");
    }
}
