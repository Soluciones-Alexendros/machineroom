//! Subcomandos de línea de órdenes, sin abrir ventana:
//!
//! - `machineroom-panel status [--format waybar|json|text]`: lee la cache, nunca
//!   lanza `mr doctor` (módulo de Waybar).
//! - `machineroom-panel autostart enable|disable|status`: entrada XDG que arranca
//!   el panel en la bandeja con la sesión.
use crate::cache;
use crate::status::{Led, Snapshot, now};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Más viejo que esto, el módulo de Waybar lo marca como `stale`.
pub const STALE_SECS: u64 = 30 * 60;

pub const USAGE: &str = "uso: machineroom-panel [--hidden]
       machineroom-panel status [--format waybar|json|text]
       machineroom-panel autostart enable|disable|status";

fn led_name(led: Led) -> &'static str {
    match led {
        Led::Green => "green",
        Led::Blue => "blue",
        Led::Amber => "amber",
        Led::Red => "red",
    }
}

fn age(seconds: u64) -> String {
    match seconds {
        0..60 => "hace un momento".into(),
        60..3600 => format!("hace {} min", seconds / 60),
        _ => format!("hace {} h", seconds / 3600),
    }
}

/// Salida JSON para un módulo `custom` de Waybar (`return-type: json`).
pub fn waybar(snapshot: Option<&Snapshot>, now: u64) -> Value {
    let Some(snapshot) = snapshot else {
        return json!({
            "text": "●",
            "alt": "unknown",
            "class": ["unknown"],
            "tooltip": "MachineRoom: sin datos todavía. Abre el panel.",
        });
    };
    let led = led_name(snapshot.overall());
    let elapsed = now.saturating_sub(snapshot.checked_at);
    let mut class = vec![led.to_owned()];
    if elapsed > STALE_SECS {
        class.push("stale".into());
    }
    let mut lines = vec![match &snapshot.version {
        Some(version) => format!("MachineRoom {version}"),
        None => "MachineRoom".into(),
    }];
    for lamp in &snapshot.lamps {
        lines.push(format!("{}: {}", lamp.label, lamp.summary));
        for finding in lamp.findings.iter().take(3) {
            let name = finding.title.as_deref().unwrap_or(&finding.id);
            lines.push(format!("  · {name}"));
        }
    }
    lines.push(format!("Comprobado {}", age(elapsed)));
    json!({
        "text": "●",
        "alt": led,
        "class": class,
        "tooltip": lines.join("\n"),
    })
}

/// Una línea legible para la terminal.
pub fn text(snapshot: Option<&Snapshot>, now: u64) -> String {
    match snapshot {
        None => "sin datos: abre el panel una vez".into(),
        Some(snapshot) => {
            let lamps: Vec<String> = snapshot
                .lamps
                .iter()
                .map(|lamp| format!("{} {}", lamp.label, led_name(lamp.led)))
                .collect();
            format!(
                "{} · {} · {}",
                led_name(snapshot.overall()),
                lamps.join(", "),
                age(now.saturating_sub(snapshot.checked_at))
            )
        }
    }
}

pub fn autostart_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("autostart/machineroom-panel.desktop")
}

/// Entrada XDG que arranca `exe --hidden` con la sesión.
pub fn autostart_entry(exe: &Path) -> String {
    // `%` abre un código de campo: uno literal se escribe `%%`.
    let exe = exe.display().to_string().replace('%', "%%");
    // Exec: comillas solo si hace falta (la especificación reserva espacios y comillas).
    let exec = if exe.contains([' ', '"', '\\', '`', '$']) {
        format!(
            "\"{}\"",
            exe.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('`', "\\`")
                .replace('$', "\\$")
        )
    } else {
        exe
    };
    format!(
        "[Desktop Entry]
Type=Application
Name=MachineRoom
Comment=Panel de estado de MachineRoom en la bandeja
Exec={exec} --hidden
Icon=machineroom-panel
Terminal=false
X-GNOME-Autostart-enabled=true
"
    )
}

/// Escribe (o borra) la entrada de autoarranque.
pub fn set_autostart(enable: bool) -> Result<(), String> {
    autostart(if enable { "enable" } else { "disable" }).map(|_| ())
}

fn autostart(action: &str) -> Result<String, String> {
    let path = autostart_path();
    match action {
        "enable" => {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(&path, autostart_entry(&exe)).map_err(|error| error.to_string())?;
            Ok(format!("autoarranque activado: {}", path.display()))
        }
        "disable" => match std::fs::remove_file(&path) {
            Ok(()) => Ok(format!(
                "autoarranque desactivado: {} borrado",
                path.display()
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok("autoarranque ya estaba desactivado".into())
            }
            Err(error) => Err(error.to_string()),
        },
        "status" => Ok(if path.is_file() {
            format!("activado ({})", path.display())
        } else {
            "desactivado".into()
        }),
        _ => Err(USAGE.into()),
    }
}

/// Atiende un subcomando y devuelve su código de salida, o `None` si hay que
/// abrir el panel.
pub fn dispatch(args: &[String]) -> Option<i32> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let print = |result: Result<String, String>| match result {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(text) => {
            eprintln!("{text}");
            2
        }
    };
    match words.as_slice() {
        [] | ["--hidden"] => None,
        ["status", rest @ ..] => {
            let format = match rest {
                [] => "text",
                ["--format", format] => format,
                _ => return Some(print(Err(USAGE.into()))),
            };
            let snapshot = cache::load(&cache::cache_path());
            let now = now();
            Some(print(match format {
                "waybar" => Ok(waybar(snapshot.as_ref(), now).to_string()),
                "json" => serde_json::to_string(&snapshot).map_err(|error| error.to_string()),
                "text" => Ok(text(snapshot.as_ref(), now)),
                _ => Err(USAGE.into()),
            }))
        }
        ["autostart", action] => Some(print(autostart(action))),
        ["--help" | "-h"] => Some(print(Ok(USAGE.into()))),
        _ => Some(print(Err(USAGE.into()))),
    }
}
