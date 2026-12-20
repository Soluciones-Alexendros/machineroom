//! Notificaciones de escritorio: solo cuando un piloto empeora a rojo (Q3).
use crate::status::{Led, Snapshot};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Alert {
    pub title: String,
    pub body: String,
}

/// Pilotos que pasan a rojo de `before` a `after`, en una sola alerta.
///
/// No avisa con un dato de la cache (`cached`), sin dato previo (al arrancar no
/// se sabe si empeoró) ni si el piloto ya estaba en rojo.
pub fn worsened(before: Option<&Snapshot>, after: &Snapshot) -> Option<Alert> {
    let before = before?;
    if after.cached {
        return None;
    }
    let was = |id: &str| {
        before
            .lamps
            .iter()
            .find(|lamp| lamp.id == id)
            .map(|lamp| lamp.led)
    };
    let red: Vec<_> = after
        .lamps
        .iter()
        .filter(|lamp| lamp.led == Led::Red && was(&lamp.id).is_some_and(|led| led != Led::Red))
        .collect();
    let first = red.first()?;
    let labels: Vec<&str> = red.iter().map(|lamp| lamp.label.as_str()).collect();
    let cause = first
        .findings
        .iter()
        .find(|finding| finding.severity == "error")
        .map(|finding| finding.title.clone().unwrap_or_else(|| finding.id.clone()));
    Some(Alert {
        title: format!("MachineRoom: {} en rojo", labels.join(", ")),
        body: match cause {
            Some(cause) => format!("{cause}. Abre el panel para ver el remedio."),
            None => "Abre el panel para ver el remedio.".into(),
        },
    })
}
