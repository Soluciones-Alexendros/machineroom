//! F4: notificaciones al empeorar a rojo, módulo de Waybar y autoarranque.
use machineroom_panel::alerts::worsened;
use machineroom_panel::cli::{STALE_SECS, autostart_entry, dispatch, text, waybar};
use machineroom_panel::status::{Finding, Lamp, Led, Snapshot};
use std::path::Path;

fn lamp(id: &str, label: &str, led: Led, findings: Vec<Finding>) -> Lamp {
    Lamp {
        id: id.into(),
        label: label.into(),
        led,
        summary: format!("{led:?}"),
        findings,
        checks: Vec::new(),
    }
}

fn error(id: &str, title: Option<&str>) -> Finding {
    Finding {
        id: id.into(),
        outcome: "fail".into(),
        severity: "error".into(),
        title: title.map(str::to_owned),
        ..Finding::default()
    }
}

fn snapshot(opencode: Led, claude: Led) -> Snapshot {
    let finding = |led| match led {
        Led::Red => vec![error("opencode-mcp", Some("Servidor MCP en OpenCode"))],
        _ => Vec::new(),
    };
    Snapshot {
        runtime: "/rt".into(),
        version: Some("12.8.0".into()),
        lamps: vec![
            lamp("runtime", "Runtime", Led::Green, Vec::new()),
            lamp("claude-code", "Claude Code", claude, Vec::new()),
            lamp("opencode", "OpenCode", opencode, finding(opencode)),
        ],
        checked_at: 1_000,
        cached: false,
        delta: Default::default(),
    }
}

#[test]
fn notifies_only_when_a_lamp_turns_red() {
    let green = snapshot(Led::Green, Led::Green);
    let red = snapshot(Led::Red, Led::Green);
    let alert = worsened(Some(&green), &red).expect("green → red notifies");
    assert_eq!(alert.title, "MachineRoom: OpenCode en rojo");
    assert!(alert.body.starts_with("Servidor MCP en OpenCode."));
    // Ya estaba en rojo, mejora, o ámbar: nada.
    assert_eq!(worsened(Some(&red), &red), None);
    assert_eq!(worsened(Some(&red), &green), None);
    assert_eq!(
        worsened(Some(&green), &snapshot(Led::Amber, Led::Green)),
        None
    );
    // Sin dato previo o con un dato de la cache: nada.
    assert_eq!(worsened(None, &red), None);
    let mut cached = red.clone();
    cached.cached = true;
    assert_eq!(worsened(Some(&green), &cached), None);
    // Dos a la vez: una sola alerta con los dos nombres.
    let both = snapshot(Led::Red, Led::Red);
    assert_eq!(
        worsened(Some(&green), &both).unwrap().title,
        "MachineRoom: Claude Code, OpenCode en rojo"
    );
}

#[test]
fn waybar_reads_the_worst_lamp_and_marks_stale_data() {
    let red = snapshot(Led::Red, Led::Green);
    let out = waybar(Some(&red), 1_000 + 120);
    assert_eq!(out["alt"], "red");
    assert_eq!(out["class"], serde_json::json!(["red"]));
    let tooltip = out["tooltip"].as_str().unwrap();
    assert!(tooltip.starts_with("MachineRoom 12.8.0\n"));
    assert!(tooltip.contains("OpenCode: Red\n  · Servidor MCP en OpenCode"));
    assert!(tooltip.ends_with("Comprobado hace 2 min"));
    let stale = waybar(Some(&red), 1_000 + STALE_SECS + 1);
    assert_eq!(stale["class"], serde_json::json!(["red", "stale"]));
    let none = waybar(None, 0);
    assert_eq!(none["alt"], "unknown");
    assert_eq!(
        text(Some(&red), 1_000),
        "red · Runtime green, Claude Code green, OpenCode red · hace un momento"
    );
}

#[test]
fn status_reads_the_cache_without_running_doctor() {
    let dir = tempfile::tempdir().unwrap();
    // Sin cache: la orden responde igual, sin lanzar nada.
    unsafe {
        std::env::set_var("XDG_CACHE_HOME", dir.path());
    }
    let started = std::time::Instant::now();
    assert_eq!(
        dispatch(&["status".into(), "--format".into(), "waybar".into()]),
        Some(0)
    );
    assert!(started.elapsed().as_millis() < 200);
    assert_eq!(
        dispatch(&["status".into(), "--format".into(), "xml".into()]),
        Some(2)
    );
    assert_eq!(dispatch(&["--hidden".into()]), None);
    assert_eq!(dispatch(&[]), None);
    assert_eq!(dispatch(&["borrar".into()]), Some(2));
}

#[test]
fn autostart_entry_starts_hidden_and_quotes_odd_paths() {
    let entry = autostart_entry(Path::new("/usr/bin/machineroom-panel"));
    assert!(entry.contains("\nExec=/usr/bin/machineroom-panel --hidden\n"));
    assert!(entry.starts_with("[Desktop Entry]\nType=Application\n"));
    let odd = autostart_entry(Path::new("/opt/mi panel/$x"));
    assert!(odd.contains("Exec=\"/opt/mi panel/\\$x\" --hidden"));
}
