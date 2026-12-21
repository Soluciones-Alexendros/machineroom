//! Rutas XDG, autoarranque y vigilante. Todo en un test por fichero de entorno:
//! las variables son del proceso.
use machineroom_panel::cli::{autostart_entry, autostart_path, dispatch, set_autostart};
use machineroom_panel::{cache, journal, status, watch};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

fn run(args: &[&str]) -> Option<i32> {
    dispatch(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

/// `cargo test` ejecuta los tests de un binario en hilos: el entorno solo lo toca este.
#[test]
fn xdg_paths_and_autostart_follow_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let set = |key: &str, value: &Path| unsafe { std::env::set_var(key, value) };
    let names = [
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
    ];
    set("HOME", home);
    unsafe { std::env::remove_var("MACHINEROOM_RUNTIME") };
    let paths = || {
        [
            autostart_path(),
            journal::journal_path(),
            cache::cache_path(),
            status::runtime_dir(),
        ]
    };
    let tails = [
        "autostart/machineroom-panel.desktop",
        "machineroom/panel/journal.jsonl",
        "machineroom/panel/snapshot.json",
        "machineroom/current",
    ];
    let defaults = [".config", ".local/state", ".cache", ".local/share"];
    // La especificación XDG manda ignorar una variable vacía o relativa.
    for value in [None, Some(""), Some("relativa")] {
        for name in names {
            match value {
                Some(value) => set(name, Path::new(value)),
                None => unsafe { std::env::remove_var(name) },
            }
        }
        for ((path, base), tail) in paths().iter().zip(defaults).zip(tails) {
            assert_eq!(path, &home.join(base).join(tail), "{value:?}");
        }
    }
    for name in names {
        set(name, &home.join("xdg"));
    }
    for (path, tail) in paths().iter().zip(tails) {
        assert_eq!(path, &home.join("xdg").join(tail));
    }
    set("MACHINEROOM_RUNTIME", Path::new("/opt/rt"));
    assert_eq!(status::runtime_dir(), PathBuf::from("/opt/rt"));
    // Sin runtime, la lectura directa lo dice.
    assert_eq!(
        status::snapshot().lamps[0].findings[0].id,
        "runtime-missing"
    );

    let entry = autostart_path();
    assert_eq!(run(&["autostart", "status"]), Some(0));
    assert_eq!(run(&["autostart", "disable"]), Some(0));
    assert_eq!(run(&["autostart", "enable"]), Some(0));
    let text = std::fs::read_to_string(&entry).unwrap();
    assert!(text.contains(" --hidden\n"), "{text}");
    assert_eq!(run(&["autostart", "status"]), Some(0));
    set_autostart(false).unwrap();
    assert!(!entry.exists());
    // Lo que no se puede escribir o borrar es un error, no un «activado».
    std::fs::create_dir(&entry).unwrap();
    assert!(set_autostart(true).is_err());
    assert_eq!(run(&["autostart", "disable"]), Some(2));
    assert_eq!(run(&["autostart", "otra"]), Some(2));

    for (args, code) in [
        (&["status"][..], 0),
        (&["status", "--format", "json"], 0),
        (&["status", "--format", "text"], 0),
        (&["status", "--color"], 2),
        (&["--help"], 0),
        (&["-h"], 0),
    ] {
        assert_eq!(run(args), Some(code), "{args:?}");
    }
}

#[test]
fn autostart_exec_escapes_field_codes() {
    // `%f` y compañía son códigos de campo en `Exec`: un `%` literal es `%%`.
    assert!(autostart_entry(Path::new("/opt/100%/panel")).contains("Exec=/opt/100%%/panel "));
}

#[test]
fn a_burst_of_changes_asks_for_one_check() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    std::fs::create_dir(&skills).unwrap();
    let (send, receive) = channel();
    let rules = vec![
        watch::Rule::Children(skills.clone()),
        watch::Rule::Exact(dir.path().join("settings.json")),
    ];
    let watcher = watch::spawn(rules, move || {
        let _ = send.send(());
    })
    .expect("inotify");
    // Lo que no está en las reglas no cuenta.
    std::fs::write(dir.path().join("history.jsonl"), "x").unwrap();
    assert!(receive.recv_timeout(Duration::from_millis(900)).is_err());
    for index in 0..5 {
        std::fs::write(skills.join(index.to_string()), "x").unwrap();
    }
    std::fs::write(dir.path().join("settings.json"), "{}").unwrap();
    receive.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(receive.recv_timeout(Duration::from_millis(900)).is_err());
    drop(watcher);
}
