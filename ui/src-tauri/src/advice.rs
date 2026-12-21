//! Consejos «Qué hacer ahora»: reglas que solo leen el estado, el historial y
//! si el autoarranque está activo. No ejecutan nada: proponen una acción del
//! catálogo, una vista o un comando del panel.
use crate::actions::{Action, ActionResult};
use crate::journal::Entry;
use crate::status::{Led, Snapshot};
use serde::Serialize;

/// Sin comprobación completa en este tiempo, el dato se considera viejo.
pub const STALE_SECS: u64 = 30 * 60;
/// Cada cuánto conviene buscar una actualización.
pub const UPDATE_CHECK_SECS: u64 = 7 * 24 * 3600;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Error,
    Warning,
    Info,
}

/// Lo que el panel sabe hacer sin el catálogo de `mr`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Command {
    Refresh,
    Autostart,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Advice {
    pub id: String,
    pub level: Level,
    pub title: String,
    pub body: String,
    /// Vista a la que lleva (`diagnostico/opencode/opencode-mcp`, `mantenimiento`…).
    pub route: Option<String>,
    pub action: Option<Action>,
    pub command: Option<Command>,
}

fn advice(id: &str, level: Level, title: String, body: String) -> Advice {
    Advice {
        id: id.into(),
        level,
        title,
        body,
        route: None,
        action: None,
        command: None,
    }
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h", seconds / 3600),
        _ => format!("{} días", seconds / 86_400),
    }
}

/// Consejos de más a menos urgente. `journal` va de lo más reciente a lo más antiguo.
pub fn advise(
    snapshot: Option<&Snapshot>,
    journal: &[Entry],
    autostart: bool,
    now: u64,
) -> Vec<Advice> {
    let mut out = Vec::new();
    let Some(snapshot) = snapshot else {
        let mut first = advice(
            "first-check",
            Level::Info,
            "Primera comprobación en curso".into(),
            "El panel aún no tiene datos. Tarda unos segundos.".into(),
        );
        first.command = Some(Command::Refresh);
        return vec![first];
    };
    // 1. Lo que está en rojo y luego en ámbar, con su remedio si lo hay.
    for wanted in [Led::Red, Led::Amber] {
        for lamp in snapshot.lamps.iter().filter(|lamp| lamp.led == wanted) {
            let severity = if wanted == Led::Red {
                "error"
            } else {
                "warning"
            };
            let Some(finding) = lamp
                .findings
                .iter()
                .find(|finding| finding.severity == severity)
            else {
                continue;
            };
            let name = finding.title.clone().unwrap_or_else(|| finding.id.clone());
            let action = finding.fix.as_ref().and_then(|fix| fix.action.clone());
            let body = match (&finding.fix, &action) {
                (Some(fix), Some(_)) => {
                    format!("{} Se puede arreglar desde el panel.", fix.summary)
                }
                (Some(fix), None) => fix.summary.clone(),
                (None, _) => finding
                    .why
                    .clone()
                    .unwrap_or_else(|| finding.detail.clone()),
            };
            let mut item = advice(
                &format!("fix/{}/{}", lamp.id, finding.id),
                if wanted == Led::Red {
                    Level::Error
                } else {
                    Level::Warning
                },
                format!("{}: {name}", lamp.label),
                body,
            );
            item.route = Some(format!("diagnostico/{}/{}", lamp.id, finding.id));
            item.action = action;
            out.push(item);
        }
    }
    // 2. Una acción reciente que no resolvió.
    if let Some(entry) = journal.iter().find(|entry| !entry.outcome.preview)
        && matches!(
            entry.outcome.result,
            ActionResult::Failed | ActionResult::Unresolved
        )
    {
        let mut item = advice(
            "last-action",
            Level::Warning,
            format!("«{}» no lo resolvió", entry.outcome.title),
            "Mira la salida en el historial antes de repetirla.".into(),
        );
        item.route = Some("mantenimiento".into());
        out.push(item);
    }
    // 3. Dato viejo.
    let age = now.saturating_sub(snapshot.checked_at);
    if age > STALE_SECS {
        let mut item = advice(
            "stale",
            Level::Info,
            format!("El último dato es de hace {}", ago(age)),
            "Comprueba ahora para ver el estado actual.".into(),
        );
        item.command = Some(Command::Refresh);
        out.push(item);
    }
    // 4. Hace mucho que no se busca actualización.
    let checked_update = journal.iter().any(|entry| {
        entry.outcome.action == Action::UpdateCheck
            && entry.outcome.result == ActionResult::Done
            && now.saturating_sub(entry.at) < UPDATE_CHECK_SECS
    });
    if !checked_update {
        let mut item = advice(
            "update-check",
            Level::Info,
            "Busca si hay una versión nueva".into(),
            "Solo consulta: no instala nada.".into(),
        );
        item.action = Some(Action::UpdateCheck);
        out.push(item);
    }
    // 5. Sin autoarranque, el panel no avisa hasta que lo abres.
    if !autostart {
        let mut item = advice(
            "autostart",
            Level::Info,
            "Arranca el panel con la sesión".into(),
            "Se queda en la bandeja y avisa si algo pasa a rojo.".into(),
        );
        item.command = Some(Command::Autostart);
        out.push(item);
    }
    // 6. Aprender a pedir las cosas.
    let mut learn = advice(
        "learn-route",
        Level::Info,
        "Prueba qué skill responde a una frase".into(),
        "Escribe lo que pedirías a un agente y mira qué skill se activa.".into(),
    );
    learn.route = Some("aprender".into());
    out.push(learn);
    out
}
