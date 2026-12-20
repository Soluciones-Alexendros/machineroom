//! Panel de escritorio de MachineRoom (Tauri 2).
pub mod status;

#[tauri::command]
async fn machineroom_status() -> status::Snapshot {
    // `mr doctor` lee disco y lanza procesos: fuera del hilo de la interfaz.
    tauri::async_runtime::spawn_blocking(status::snapshot)
        .await
        .unwrap_or_else(|_| status::Snapshot {
            runtime: status::runtime_dir().display().to_string(),
            version: None,
            lamps: Vec::new(),
        })
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![machineroom_status])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar el panel de MachineRoom");
}
