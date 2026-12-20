//! F2: explicaciones y remedios de `mr doctor`, cambios entre comprobaciones e informe.
use machineroom_panel::report;
use machineroom_panel::status::{Activity, Delta, Snapshot, build, classify, delta};
use serde_json::{Value, json};

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn fast() -> Value {
    let mut fast = fixture("fast-pass.json");
    fast["warnings"] = json!([]);
    fast
}

/// El informe de doctor con `opencode-mcp` roto y los campos de F2.
fn broken_mcp() -> Value {
    let mut report = fixture("doctor-pass.json");
    for check in report["checks"].as_array_mut().unwrap() {
        check["title"] = json!(format!("Título de {}", check["id"].as_str().unwrap()));
        check["why"] = json!("Por qué importa.");
        check["doc"] = json!("docs/install.md#verificación");
        if check["id"] == "opencode-mcp" {
            check["outcome"] = json!("fail");
            check["severity"] = json!("error");
            check["detail"] = json!(
                "mcp.servers.machineroom in /home/op/.config/opencode/opencode.json points elsewhere"
            );
            check["fix"] = json!({
                "scope": "harness",
                "summary": "Reinstalar la instalación única.",
                "argv": ["mr", "install", "--harness", "all", "--user", "--verify"],
                "dry_run": ["mr", "install", "--harness", "all", "--user", "--dry-run"],
            });
        }
    }
    report
}

fn snapshot(report: &Value) -> Snapshot {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("bin")).unwrap();
    std::fs::write(dir.path().join("bin/mr"), "").unwrap();
    let mut snapshot = build(dir.path(), report, &fast(), &Activity::default());
    snapshot.runtime = "/home/op/.local/share/machineroom/current".into();
    snapshot
}

#[test]
fn doctor_explanations_and_fixes_reach_the_lamps() {
    let lamps = classify(&broken_mcp(), &fast(), &Activity::default());
    let opencode = lamps.iter().find(|lamp| lamp.id == "opencode").unwrap();
    let finding = &opencode.findings[0];
    assert_eq!(finding.id, "opencode-mcp");
    assert_eq!(finding.title.as_deref(), Some("Título de opencode-mcp"));
    let fix = finding.fix.as_ref().unwrap();
    assert_eq!(fix.scope, "harness");
    assert_eq!(fix.argv.as_ref().unwrap()[1], "install");
    // La vista Diagnóstico ve también lo que pasa.
    assert!(opencode.checks.len() > opencode.findings.len());
    assert!(opencode.checks.iter().any(|check| check.outcome == "pass"));
}

#[test]
fn old_doctor_reports_without_f2_fields_still_classify() {
    let lamps = classify(&fixture("doctor-pass.json"), &fast(), &Activity::default());
    assert!(
        lamps
            .iter()
            .flat_map(|lamp| &lamp.checks)
            .all(|check| check.fix.is_none())
    );
}

#[test]
fn delta_lists_new_and_resolved_problems() {
    let healthy = snapshot(&fixture("doctor-pass.json"));
    let broken = snapshot(&broken_mcp());
    assert_eq!(
        delta(&healthy, &broken),
        Delta {
            new: vec!["opencode/opencode-mcp".into()],
            resolved: vec![],
        }
    );
    assert_eq!(
        delta(&broken, &healthy).resolved,
        vec!["opencode/opencode-mcp"]
    );
}

#[test]
fn markdown_report_hides_home_and_carries_the_remedy() {
    let mut broken = snapshot(&broken_mcp());
    broken.delta.new = vec!["opencode/opencode-mcp".into()];
    let text = report::markdown(&broken, "/home/op");
    assert!(!text.contains("/home/op"), "{text}");
    assert!(text.contains("`~/.local/share/machineroom/current`"));
    assert!(text.contains("## OpenCode — rojo"));
    assert!(text.contains("**Título de opencode-mcp** (`opencode-mcp`, fail, error)"));
    assert!(text.contains(
        "Remedio: Reinstalar la instalación única. `mr install --harness all --user --verify`"
    ));
    assert!(text.contains("- Nuevo: `opencode/opencode-mcp`"));
    let json = report::json(&broken, "/home/op");
    assert!(!json.contains("/home/op"));
    assert!(serde_json::from_str::<Value>(&json).is_ok());
}
