//! Icono de bandeja con el color del peor piloto y un menú corto.
use crate::status::{Led, Snapshot};
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

pub const OPEN: &str = "open";
pub const CHECK: &str = "check";
pub const QUIT: &str = "quit";

/// Colores de `ui/src/styles.css` (`--green`, `--blue`, `--amber`, `--red`).
pub fn color(led: Led) -> [u8; 3] {
    match led {
        Led::Green => [0x22, 0xa4, 0x47],
        Led::Blue => [0x16, 0x77, 0xff],
        Led::Amber => [0xe6, 0x9a, 0x00],
        Led::Red => [0xe0, 0x35, 0x2b],
    }
}

/// Un círculo de 32×32 en RGBA, con borde suavizado.
pub fn led_rgba(led: Led) -> Vec<u8> {
    const SIZE: usize = 32;
    let [r, g, b] = color(led);
    let center = (SIZE as f32 - 1.0) / 2.0;
    let radius = SIZE as f32 / 2.0 - 2.0;
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let distance = ((x as f32 - center).powi(2) + (y as f32 - center).powi(2)).sqrt();
            let alpha = (radius + 0.5 - distance).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[r, g, b, (alpha * 255.0) as u8]);
        }
    }
    pixels
}

fn icon(led: Led) -> Image<'static> {
    Image::new_owned(led_rgba(led), 32, 32)
}

pub fn tooltip(snapshot: Option<&Snapshot>) -> String {
    match snapshot.map(Snapshot::overall) {
        None => "MachineRoom: comprobando…".into(),
        Some(Led::Green) => "MachineRoom: todo correcto".into(),
        Some(Led::Blue) => "MachineRoom: en funcionamiento".into(),
        Some(Led::Amber) => "MachineRoom: hay avisos".into(),
        Some(Led::Red) => "MachineRoom: hay errores".into(),
    }
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Crea el icono. Falla si el escritorio no tiene bandeja; el panel sigue sin ella.
pub fn build<R: Runtime, F>(
    app: &AppHandle<R>,
    snapshot: Option<&Snapshot>,
    on_check: F,
) -> tauri::Result<TrayIcon<R>>
where
    F: Fn() + Send + Sync + 'static,
{
    let open = MenuItemBuilder::with_id(OPEN, "Abrir panel").build(app)?;
    let check = MenuItemBuilder::with_id(CHECK, "Comprobar ahora").build(app)?;
    let quit = MenuItemBuilder::with_id(QUIT, "Salir").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&open, &check])
        .separator()
        .item(&quit)
        .build()?;
    TrayIconBuilder::with_id("machineroom")
        .icon(icon(snapshot.map_or(Led::Green, Snapshot::overall)))
        .tooltip(tooltip(snapshot))
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            OPEN => show_main(app),
            CHECK => on_check(),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)
}

pub fn update<R: Runtime>(tray: &TrayIcon<R>, snapshot: &Snapshot) {
    let _ = tray.set_icon(Some(icon(snapshot.overall())));
    let _ = tray.set_tooltip(Some(tooltip(Some(snapshot))));
}
