//! Lo que hacen los comandos del panel, sin ventana ni `AppHandle`: `lib.rs`
//! solo resuelve las rutas del usuario y los conecta con Tauri.
use crate::actions::{self, Action, ActionResult, Line, Outcome, Plan, Runner};
use crate::alerts::{self, Alert};
use crate::journal::{self, Entry};
use crate::probe::Prober;
use crate::status::Snapshot;
use crate::{cache, report, status};
use std::path::Path;
use std::sync::Mutex;

/// Informe del último estado en `markdown` o `json`, con `home` abreviado.
pub fn export(prober: &Prober, format: &str, home: &str) -> Result<String, String> {
    let snapshot = prober
        .current()
        .ok_or("todavía no hay ninguna comprobación")?;
    match format {
        "markdown" => Ok(report::markdown(&snapshot, home)),
        "json" => Ok(report::json(&snapshot, home)),
        other => Err(format!("formato desconocido: {other}")),
    }
}

/// Planes de todas las acciones del catálogo.
pub fn plans(runtime: &Path) -> Vec<Plan> {
    actions::catalog()
        .iter()
        .filter_map(|action| action.plan(runtime).ok())
        .collect()
}

/// Ejecuta una acción y la deja en el historial. Si pudo cambiar algo, pide otra
/// comprobación completa. Falla sin anotar nada si la acción no llegó a empezar.
pub fn run_action(
    runner: &Runner,
    prober: &Prober,
    (runtime, journal): (&Path, &Path),
    action: &Action,
    preview: bool,
    on_line: &(dyn Fn(Line) + Sync),
) -> Result<Entry, String> {
    let outcome: Outcome = runner.run(action, runtime, preview, on_line)?;
    if !outcome.preview && outcome.result != ActionResult::Done {
        prober.request_full();
    }
    let entry = Entry {
        at: status::now(),
        outcome,
    };
    let _ = journal::append(journal, &entry);
    Ok(entry)
}

/// Guarda un snapshot nuevo en la cache y dice si hay que avisar de que empeoró.
pub fn publish(
    last: &Mutex<Option<Snapshot>>,
    cache_file: &Path,
    snapshot: &Snapshot,
) -> Option<Alert> {
    let _ = cache::save(cache_file, snapshot);
    let mut last = last.lock().ok()?;
    let alert = alerts::worsened(last.as_ref(), snapshot);
    *last = Some(snapshot.clone());
    alert
}
