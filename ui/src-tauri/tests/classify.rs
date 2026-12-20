//! Pilotos a partir de salidas reales de `mr doctor` (fixtures).
use machineroom_panel::status::{Activity, Lamp, Led, activity, classify};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn clean_fast() -> Value {
    let mut fast = fixture("fast-pass.json");
    fast["warnings"] = json!([]);
    fast
}

fn running(names: &[&str]) -> Activity {
    Activity {
        processes: names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<BTreeSet<_>>(),
    }
}

fn lamp<'a>(lamps: &'a [Lamp], id: &str) -> &'a Lamp {
    lamps.iter().find(|lamp| lamp.id == id).unwrap()
}

fn set_check(report: &mut Value, id: &str, outcome: &str, severity: &str) {
    let check = report["checks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|check| check["id"] == id)
        .unwrap();
    check["outcome"] = json!(outcome);
    check["severity"] = json!(severity);
}

#[test]
fn healthy_install_at_rest_is_all_green() {
    let lamps = classify(
        &fixture("doctor-pass.json"),
        &clean_fast(),
        &Activity::default(),
    );
    let ids: Vec<_> = lamps.iter().map(|lamp| lamp.id.as_str()).collect();
    assert_eq!(ids, ["runtime", "claude-code", "grok-build", "opencode"]);
    for lamp in &lamps {
        assert_eq!(lamp.led, Led::Green, "{}: {:?}", lamp.id, lamp.findings);
        assert!(lamp.findings.is_empty(), "{}: {:?}", lamp.id, lamp.findings);
    }
}

#[test]
fn running_agents_turn_blue() {
    let lamps = classify(
        &fixture("doctor-pass.json"),
        &clean_fast(),
        &running(&["claude", "mr-mcp"]),
    );
    assert_eq!(lamp(&lamps, "claude-code").led, Led::Blue);
    assert_eq!(lamp(&lamps, "runtime").led, Led::Blue);
    assert_eq!(lamp(&lamps, "opencode").led, Led::Green);
}

#[test]
fn fast_warnings_make_the_runtime_amber() {
    let lamps = classify(
        &fixture("doctor-pass.json"),
        &fixture("fast-pass.json"),
        &Activity::default(),
    );
    let runtime = lamp(&lamps, "runtime");
    assert_eq!(runtime.led, Led::Amber);
    assert_eq!(runtime.findings[0].id, "runtime-warning");
}

#[test]
fn broken_claude_catalog_is_red_and_warns_grok() {
    let mut report = fixture("doctor-pass.json");
    set_check(&mut report, "claude-code-skill-links", "fail", "error");
    let lamps = classify(&report, &clean_fast(), &running(&["claude"]));
    assert_eq!(lamp(&lamps, "claude-code").led, Led::Red);
    let grok = lamp(&lamps, "grok-build");
    assert_eq!(grok.led, Led::Amber);
    assert_eq!(grok.findings[0].id, "grok-build-catalog");
}

#[test]
fn missing_opencode_install_is_amber() {
    let mut report = fixture("doctor-pass.json");
    set_check(
        &mut report,
        "opencode-skill-links",
        "not_applicable",
        "info",
    );
    let lamps = classify(&report, &clean_fast(), &Activity::default());
    let opencode = lamp(&lamps, "opencode");
    assert_eq!(opencode.led, Led::Amber);
    assert_eq!(opencode.findings[0].id, "opencode-install");
}

#[test]
fn unreachable_runtime_is_red() {
    let lamps = classify(&Value::Null, &Value::Null, &Activity::default());
    let runtime = lamp(&lamps, "runtime");
    assert_eq!(runtime.led, Led::Red);
    assert_eq!(runtime.findings[0].outcome, "not_run");
}

#[test]
fn activity_reads_comm_and_argv0() {
    let proc = tempfile::tempdir().unwrap();
    let pid = proc.path().join("4242");
    std::fs::create_dir(&pid).unwrap();
    std::fs::write(pid.join("comm"), "node\n").unwrap();
    std::fs::write(pid.join("cmdline"), b"/usr/bin/opencode\0--serve\0").unwrap();
    std::fs::create_dir(proc.path().join("self")).unwrap();
    let seen = activity(proc.path());
    assert!(seen.processes.contains("node"));
    assert!(seen.processes.contains("opencode"));
    assert_eq!(seen.processes.len(), 2);
}
