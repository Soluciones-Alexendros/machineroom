//! Planificador, cache, vigilante y bandeja: lo que hace al panel barato y rápido.
use machineroom_panel::cache;
use machineroom_panel::probe::{Prober, Schedule, Source, Work, due};
use machineroom_panel::status::{Activity, Led, Snapshot};
use machineroom_panel::tray;
use machineroom_panel::watch::{Rule, dirs, relevant, rules};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

fn schedule() -> Schedule {
    Schedule {
        tick: Duration::from_millis(20),
        fast_every: Duration::from_secs(60),
        full_every: Duration::from_secs(600),
    }
}

#[test]
fn first_run_and_requests_are_full_checks() {
    let now = Instant::now();
    let s = schedule();
    assert_eq!(due(now, None, None, false, &s), Work::Full);
    assert_eq!(due(now, Some(now), Some(now), true, &s), Work::Full);
}

#[test]
fn between_deadlines_only_activity_is_read() {
    let s = schedule();
    let start = Instant::now();
    let later = start + Duration::from_secs(30);
    assert_eq!(
        due(later, Some(start), Some(start), false, &s),
        Work::Activity
    );
    let fast = start + Duration::from_secs(61);
    assert_eq!(due(fast, Some(start), Some(start), false, &s), Work::Fast);
    let full = start + Duration::from_secs(601);
    assert_eq!(due(full, Some(full), Some(start), false, &s), Work::Full);
}

#[test]
fn idle_hour_runs_at_most_six_full_checks() {
    let s = Schedule::default();
    let start = Instant::now();
    let (mut last_fast, mut last_full) = (None, None);
    let (mut fulls, mut fasts) = (0, 0);
    let mut at = start;
    while at < start + Duration::from_secs(3600) {
        match due(at, last_fast, last_full, false, &s) {
            Work::Full => {
                fulls += 1;
                last_full = Some(at);
                last_fast = Some(at);
            }
            Work::Fast => {
                fasts += 1;
                last_fast = Some(at);
            }
            Work::Activity => {}
        }
        at += s.tick;
    }
    assert_eq!(fulls, 6, "hoy son 120 por hora");
    assert!(fasts <= 54, "{fasts}");
}

/// Fuente falsa: cuenta llamadas y deja cambiar la actividad.
#[derive(Clone)]
struct Fake {
    runtime: PathBuf,
    fulls: Arc<AtomicUsize>,
    running: Arc<Mutex<Vec<String>>>,
}

impl Source for Fake {
    fn runtime(&self) -> PathBuf {
        self.runtime.clone()
    }
    fn full(&self, _: &Path) -> Value {
        self.fulls.fetch_add(1, Ordering::SeqCst);
        let path = format!(
            "{}/tests/fixtures/doctor-pass.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }
    fn fast(&self, _: &Path) -> Value {
        json!({"outcome": "pass", "version": "12.5.0", "warnings": []})
    }
    fn activity(&self) -> Activity {
        Activity {
            processes: self
                .running
                .lock()
                .unwrap()
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>(),
        }
    }
}

fn fake_runtime() -> (tempfile::TempDir, Fake) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("bin")).unwrap();
    std::fs::write(dir.path().join("bin/mr"), "").unwrap();
    let fake = Fake {
        runtime: dir.path().to_path_buf(),
        fulls: Arc::default(),
        running: Arc::default(),
    };
    (dir, fake)
}

#[test]
fn prober_serves_cache_then_live_and_reacts_to_activity() {
    let (_dir, fake) = fake_runtime();
    let cached = Snapshot {
        runtime: "cache".into(),
        version: Some("12.4.0".into()),
        lamps: Vec::new(),
        checked_at: 1,
        cached: true,
        delta: Default::default(),
    };
    let prober = Prober::new(Some(cached.clone()));
    assert_eq!(prober.current(), Some(cached));

    let (send, receive) = mpsc::channel();
    let handle = prober.spawn(fake.clone(), schedule(), move |snapshot: &Snapshot| {
        let _ = send.send(snapshot.clone());
    });
    let first = receive.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!first.cached);
    assert_eq!(first.version.as_deref(), Some("12.5.0"));
    assert_eq!(first.overall(), Led::Green);
    assert_eq!(fake.fulls.load(Ordering::SeqCst), 1);

    // Arranca Claude Code: el piloto pasa a azul sin otro `mr doctor` completo.
    fake.running.lock().unwrap().push("claude".into());
    let blue = receive.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(blue.overall(), Led::Blue);
    assert_eq!(blue.checked_at, first.checked_at);
    assert_eq!(fake.fulls.load(Ordering::SeqCst), 1);

    // Sin cambios no hay avisos.
    assert!(receive.recv_timeout(Duration::from_millis(150)).is_err());

    // "Comprobar ahora" espera a una comprobación completa nueva.
    let refreshed = prober.refresh_blocking(Duration::from_secs(5)).unwrap();
    assert_eq!(fake.fulls.load(Ordering::SeqCst), 2);
    assert_eq!(refreshed.overall(), Led::Blue);

    prober.stop();
    handle.join().unwrap();
}

#[test]
fn cache_round_trip_marks_snapshot_as_cached() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep/snapshot.json");
    assert!(cache::load(&path).is_none());
    let live = Snapshot {
        runtime: "/rt".into(),
        version: Some("12.5.0".into()),
        lamps: Vec::new(),
        checked_at: 42,
        cached: false,
        delta: Default::default(),
    };
    cache::save(&path, &live).unwrap();
    let back = cache::load(&path).unwrap();
    assert!(back.cached);
    assert_eq!(back.checked_at, 42);
    std::fs::write(&path, "{roto").unwrap();
    assert!(cache::load(&path).is_none());
}

#[test]
fn watcher_ignores_claude_history_but_sees_skill_links() {
    let home = Path::new("/home/op");
    let runtime = Path::new("/home/op/.local/share/machineroom/current");
    let rules = rules(home, runtime);
    let hit = |path: &str| relevant(&rules, &[PathBuf::from(path)]);
    assert!(hit("/home/op/.claude/skills/web-owasp"));
    assert!(hit("/home/op/.claude/settings.json"));
    assert!(hit("/home/op/.local/share/machineroom/current"));
    assert!(hit("/home/op/.local/share/machineroom/current/bin/mr"));
    assert!(!hit("/home/op/.local/share/machineroom/current/state.log"));
    assert!(!hit("/home/op/.local/share/machineroom/12.4.0"));
    assert!(hit("/home/op/.config/opencode/opencode.json"));
    assert!(hit("/run/machineroom-pacman-updated"));
    assert!(!hit("/home/op/.claude/history.jsonl"));
    assert!(!hit("/home/op/.claude/projects/x/y.jsonl"));
    assert!(!hit("/run/user/1000/bus"));
}

#[test]
fn watcher_only_watches_existing_dirs_once() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    std::fs::create_dir(&skills).unwrap();
    let rules = vec![
        Rule::Children(skills.clone()),
        Rule::Exact(skills.join("a")),
        Rule::Children(dir.path().join("missing")),
    ];
    assert_eq!(dirs(&rules), vec![skills]);
}

#[test]
fn tray_icon_is_a_round_led_of_the_worst_lamp() {
    let pixels = tray::led_rgba(Led::Red);
    assert_eq!(pixels.len(), 32 * 32 * 4);
    let at = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
    assert_eq!(at(16, 16), &[0xe0, 0x35, 0x2b, 255]);
    assert_eq!(at(0, 0)[3], 0, "las esquinas son transparentes");
    assert_eq!(tray::tooltip(None), "MachineRoom: comprobando…");
}
