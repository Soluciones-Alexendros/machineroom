//! Panel de escritorio de MachineRoom (Tauri 2).
pub mod cache;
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

pub fn run() {
    let cache_file = cache::cache_path();
    let prober = Prober::new(cache::load(&cache_file));
    tauri::Builder::default()
        // Primero: una segunda instancia solo enfoca la ventana existente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app)
        }))
        .manage(prober.clone())
        .setup(move |app| {
            let handle = app.handle().clone();
            let check = prober.clone();
            let tray = tray::build(&handle, prober.current().as_ref(), move || {
                check.request_full()
            })
            .ok();
            app.manage(HasTray(tray.is_some()));
            let emitter = handle.clone();
            let tray_icon = tray.clone();
            prober.spawn(Installed, Schedule::default(), move |snapshot| {
                let _ = cache::save(&cache_file, snapshot);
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
            machineroom_report
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar el panel de MachineRoom");
}
