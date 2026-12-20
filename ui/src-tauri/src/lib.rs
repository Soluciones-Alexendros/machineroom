//! Panel de escritorio de MachineRoom (Tauri 2).
pub mod actions;
pub mod advice;
pub mod alerts;
pub mod cache;
pub mod cli;
pub mod journal;
pub mod learn;
pub mod probe;
pub mod report;
pub mod status;
pub mod tray;
pub mod watch;

use probe::{Installed, Prober, Schedule};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent};

/// Nombre del evento que recibe el frontend con cada snapshot nuevo.
pub const CHANGED: &str = "status://changed";

/// Hay bandeja: cerrar la ventana la oculta en vez de salir.
struct HasTray(bool);
/// Mantiene vivos el vigilante y el icono mientras viva la aplicación.
struct Keep(#[allow(dead_code)] Mutex<Vec<Box<dyn std::any::Any + Send>>>);

/// El último snapshot conocido (cache incluida), sin lanzar `mr doctor`.
#[tauri::command]
fn machineroom_status(prober: tauri::State<'_, Prober>) -> Option<status::Snapshot> {
    prober.current()
}

/// Comprobación completa a demanda; espera a que termine.
#[tauri::command]
async fn machineroom_refresh(
    prober: tauri::State<'_, Prober>,
) -> Result<Option<status::Snapshot>, String> {
    let prober = prober.inner().clone();
    tauri::async_runtime::spawn_blocking(move || prober.refresh_blocking(Duration::from_secs(180)))
        .await
        .map_err(|error| error.to_string())
}

/// Informe del último estado en `markdown` o `json`, con `$HOME` abreviado.
#[tauri::command]
fn machineroom_report(prober: tauri::State<'_, Prober>, format: String) -> Result<String, String> {
    let snapshot = prober
        .current()
        .ok_or("todavía no hay ninguna comprobación")?;
    let home = std::env::var("HOME").unwrap_or_default();
    match format.as_str() {
        "markdown" => Ok(report::markdown(&snapshot, &home)),
        "json" => Ok(report::json(&snapshot, &home)),
        other => Err(format!("formato desconocido: {other}")),
    }
}

/// Evento con cada línea de salida de la acción en marcha.
pub const ACTION_LINE: &str = "action://line";
/// Evento al terminar una acción (con su resultado).
pub const ACTION_DONE: &str = "action://done";

/// Planes de todas las acciones del catálogo, para la vista Mantenimiento.
#[tauri::command]
fn machineroom_actions() -> Vec<actions::Plan> {
    let runtime = actions::runtime();
    actions::catalog()
        .iter()
        .filter_map(|action| action.plan(&runtime).ok())
        .collect()
}

/// Plan de una acción concreta (p. ej. el `fix` de un check) sin ejecutarla.
#[tauri::command]
fn machineroom_action_plan(action: actions::Action) -> Result<actions::Plan, String> {
    action.plan(&actions::runtime())
}

/// Ejecuta la vista previa o la acción; la salida llega por [`ACTION_LINE`].
#[tauri::command]
async fn machineroom_action_run(
    app: tauri::AppHandle,
    runner: tauri::State<'_, actions::Runner>,
    prober: tauri::State<'_, Prober>,
    action: actions::Action,
    preview: bool,
) -> Result<actions::Outcome, String> {
    let runner = runner.inner().clone();
    let prober = prober.inner().clone();
    let emitter = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        runner.run(&action, &actions::runtime(), preview, &|line| {
            let _ = emitter.emit(ACTION_LINE, line);
        })
    })
    .await
    .map_err(|error| error.to_string())??;
    let entry = journal::Entry {
        at: status::now(),
        outcome: outcome.clone(),
    };
    let _ = journal::append(&journal::journal_path(), &entry);
    if !outcome.preview && outcome.result != actions::ActionResult::Done {
        prober.request_full();
    }
    let _ = app.emit(ACTION_DONE, &entry);
    Ok(outcome)
}

/// Historial de acciones, de la más reciente a la más antigua.
#[tauri::command]
fn machineroom_journal() -> Vec<journal::Entry> {
    journal::read(&journal::journal_path())
}

/// Abre el panel. Con `hidden` (autoarranque) empieza en la bandeja, si la hay.
/// Consejos «Qué hacer ahora», de más a menos urgente.
#[tauri::command]
fn machineroom_advice(prober: tauri::State<'_, Prober>) -> Vec<advice::Advice> {
    advice::advise(
        prober.current().as_ref(),
        &journal::read(&journal::journal_path()),
        cli::autostart_path().is_file(),
        status::now(),
    )
}

/// Activa el autoarranque en la bandeja (o lo quita) y devuelve el estado final.
#[tauri::command]
fn machineroom_autostart(enable: bool) -> Result<bool, String> {
    cli::set_autostart(enable)?;
    Ok(cli::autostart_path().is_file())
}

/// Qué skill respondería a una frase (`mr route`, solo lee).
#[tauri::command]
async fn machineroom_route(text: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || learn::route(&status::runtime_dir(), &text))
        .await
        .map_err(|error| error.to_string())?
}

/// Abre el panel. Con `hidden` (autoarranque) empieza en la bandeja, si la hay.
pub fn run(hidden: bool) {
    let cache_file = cache::cache_path();
    let prober = Prober::new(cache::load(&cache_file));
    tauri::Builder::default()
        // Primero: una segunda instancia solo enfoca la ventana existente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app)
        }))
        .plugin(tauri_plugin_notification::init())
        .manage(prober.clone())
        .manage(actions::Runner::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            let check = prober.clone();
            let tray = tray::build(&handle, prober.current().as_ref(), move || {
                check.request_full()
            })
            .ok();
            app.manage(HasTray(tray.is_some()));
            // La ventana nace oculta (tauri.conf.json) para no parpadear al
            // arrancar en la bandeja.
            if !(hidden && tray.is_some()) {
                tray::show_main(&handle);
            }
            let emitter = handle.clone();
            let tray_icon = tray.clone();
            let notifier = handle.clone();
            let last = Mutex::new(prober.current());
            prober.spawn(Installed, Schedule::default(), move |snapshot| {
                let _ = cache::save(&cache_file, snapshot);
                if let Ok(mut last) = last.lock() {
                    if let Some(alert) = alerts::worsened(last.as_ref(), snapshot) {
                        use tauri_plugin_notification::NotificationExt;
                        let _ = notifier
                            .notification()
                            .builder()
                            .title(alert.title)
                            .body(alert.body)
                            .show();
                    }
                    *last = Some(snapshot.clone());
                }
                if let Some(tray) = &tray_icon {
                    tray::update(tray, snapshot);
                }
                let _ = emitter.emit(CHANGED, snapshot);
            });
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let dirty = prober.clone();
            let watcher = watch::spawn(watch::rules(&home, &status::runtime_dir()), move || {
                dirty.request_full()
            });
            let mut keep: Vec<Box<dyn std::any::Any + Send>> = Vec::new();
            if let Some(watcher) = watcher {
                keep.push(Box::new(watcher));
            }
            app.manage(Keep(Mutex::new(keep)));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.app_handle().state::<HasTray>().0
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            machineroom_status,
            machineroom_refresh,
            machineroom_report,
            machineroom_actions,
            machineroom_action_plan,
            machineroom_action_run,
            machineroom_journal,
            machineroom_advice,
            machineroom_autostart,
            machineroom_route
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar el panel de MachineRoom");
}
