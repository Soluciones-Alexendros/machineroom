//! F5: consejos «Qué hacer ahora» y probador de enrutado.
use machineroom_panel::actions::{Action, ActionResult, Harness, Outcome, Run};
use machineroom_panel::advice::{Command, Level, STALE_SECS, advise};
use machineroom_panel::journal::Entry;
use machineroom_panel::learn::{MAX_CHARS, argv, clean, route};
use machineroom_panel::status::{Finding, Fix, Lamp, Led, Snapshot};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn lamp(id: &str, led: Led, findings: Vec<Finding>) -> Lamp {
    Lamp {
        id: id.into(),
        label: id.to_uppercase(),
        led,
        summary: String::new(),
        findings,
        checks: Vec::new(),
    }
}

fn finding(id: &str, severity: &str, action: Option<Action>) -> Finding {
    Finding {
        id: id.into(),
        outcome: "fail".into(),
        severity: severity.into(),
        title: Some(format!("Título {id}")),
        fix: Some(Fix {
            scope: "harness".into(),
            summary: "Reinstalar.".into(),
            action,
            ..Fix::default()
        }),
        ..Finding::default()
    }
}

fn snapshot(lamps: Vec<Lamp>, checked_at: u64) -> Snapshot {
    Snapshot {
        runtime: "/rt".into(),
        version: Some("12.9.0".into()),
        lamps,
        checked_at,
        cached: false,
        delta: Default::default(),
    }
}

fn entry(at: u64, action: Action, result: ActionResult, preview: bool) -> Entry {
    Entry {
        at,
        outcome: Outcome {
            action,
            title: "Reinstalar OpenCode".into(),
            preview,
            result,
            run: Run::default(),
            verify: None,
        },
    }
}

const NOW: u64 = 10_000_000;

#[test]
fn red_comes_first_with_its_catalog_action_then_amber() {
    let reinstall = Action::ReinstallAgent {
        harness: Harness::Opencode,
    };
    let snap = snapshot(
        vec![
            lamp("grok", Led::Amber, vec![finding("dup", "warning", None)]),
            lamp(
                "opencode",
                Led::Red,
                vec![finding("opencode-mcp", "error", Some(reinstall.clone()))],
            ),
        ],
        NOW - 60,
    );
    let list = advise(Some(&snap), &[], true, NOW);
    assert_eq!(list[0].id, "fix/opencode/opencode-mcp");
    assert_eq!(list[0].level, Level::Error);
    assert_eq!(list[0].action, Some(reinstall));
    assert_eq!(
        list[0].route.as_deref(),
        Some("diagnostico/opencode/opencode-mcp")
    );
    assert!(list[0].body.ends_with("Se puede arreglar desde el panel."));
    assert_eq!(list[1].id, "fix/grok/dup");
    assert_eq!(list[1].action, None);
    assert_eq!(list[1].body, "Reinstalar.");
}

#[test]
fn healthy_install_gets_only_gentle_tips() {
    let snap = snapshot(vec![lamp("runtime", Led::Green, Vec::new())], NOW - 60);
    let ids: Vec<String> = advise(Some(&snap), &[], false, NOW)
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, ["update-check", "autostart", "learn-route"]);
    // Con una búsqueda reciente y autoarranque, solo queda aprender.
    let journal = [entry(
        NOW - 3600,
        Action::UpdateCheck,
        ActionResult::Done,
        false,
    )];
    let ids: Vec<String> = advise(Some(&snap), &journal, true, NOW)
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, ["learn-route"]);
}

#[test]
fn unresolved_actions_and_stale_data_are_flagged() {
    let snap = snapshot(
        vec![lamp("runtime", Led::Green, Vec::new())],
        NOW - STALE_SECS - 120,
    );
    let reinstall = Action::ReinstallAgent {
        harness: Harness::Opencode,
    };
    let journal = [
        // Una simulación posterior no tapa el fallo real.
        entry(NOW - 10, reinstall.clone(), ActionResult::Previewed, true),
        entry(NOW - 20, reinstall, ActionResult::Unresolved, false),
    ];
    let list = advise(Some(&snap), &journal, true, NOW);
    assert_eq!(list[0].id, "last-action");
    assert_eq!(list[0].title, "«Reinstalar OpenCode» no lo resolvió");
    assert_eq!(list[1].id, "stale");
    assert_eq!(list[1].title, "El último dato es de hace 32 min");
    assert_eq!(list[1].command, Some(Command::Refresh));
    let first = advise(None, &[], false, NOW);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id, "first-check");
}

#[test]
fn route_phrases_are_cleaned_and_never_read_as_options() {
    assert_eq!(clean("  --catalog /tmp x ").unwrap(), "catalog /tmp x");
    assert_eq!(clean("revisa\nla web").unwrap(), "revisa la web");
    assert!(clean("   ").is_err());
    assert!(clean("--").is_err());
    assert!(clean(&"a".repeat(MAX_CHARS + 1)).is_err());
    assert_eq!(
        argv(Path::new("/rt"), "hola"),
        [
            "/rt/bin/mr",
            "route",
            "hola",
            "--catalog",
            "/rt",
            "--top",
            "3",
            "--json"
        ]
    );
}

#[test]
fn route_runs_mr_route_against_the_runtime_catalog() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("bin")).unwrap();
    let mr = dir.path().join("bin/mr");
    std::fs::write(
        &mr,
        format!(
            "#!/bin/sh\necho \"$@\" > {}/args\necho '{{\"outcome\":\"pass\",\"abstain\":false,\"results\":[{{\"name\":\"web-compliance\",\"score\":5.6}}]}}'\n",
            dir.path().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&mr, std::fs::Permissions::from_mode(0o755)).unwrap();
    let value = route(dir.path(), "audita la accesibilidad").unwrap();
    assert_eq!(value["results"][0]["name"], "web-compliance");
    assert_eq!(value["query"], "audita la accesibilidad");
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    assert!(args.starts_with("route audita la accesibilidad --catalog "));
    assert!(route(Path::new("/no/such"), "hola").is_err());
}
