//! Informe exportable del estado (vista Diagnóstico → «Copiar informe»), para
//! pegarlo en un issue o pasárselo a un agente. Abrevia `$HOME` a `~`.
use crate::status::{Led, Snapshot};
use std::fmt::Write;

fn led_word(led: Led) -> &'static str {
    match led {
        Led::Green => "verde",
        Led::Blue => "azul",
        Led::Amber => "ámbar",
        Led::Red => "rojo",
    }
}

fn shorten(text: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        // `/home/anabel` no es el `$HOME` de `/home/ana`.
        let inside = after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
        out.push_str(&rest[..at]);
        out.push_str(if inside { home } else { "~" });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Markdown legible: un apartado por piloto con lo que no pasa y su remedio.
pub fn markdown(snapshot: &Snapshot, home: &str) -> String {
    let mut out = String::new();
    let version = snapshot.version.as_deref().unwrap_or("desconocida");
    let _ = writeln!(out, "# Estado de MachineRoom\n");
    let _ = writeln!(
        out,
        "- Runtime: `{}` (versión {version})",
        shorten(&snapshot.runtime, home)
    );
    let _ = writeln!(out, "- Piloto global: {}", led_word(snapshot.overall()));
    let _ = writeln!(out, "- Comprobado: {} (segundos Unix)", snapshot.checked_at);
    for lamp in &snapshot.lamps {
        let _ = writeln!(out, "\n## {} — {}\n", lamp.label, led_word(lamp.led));
        if lamp.findings.is_empty() {
            let _ = writeln!(out, "Sin problemas.");
            continue;
        }
        for finding in &lamp.findings {
            let title = finding.title.as_deref().unwrap_or(&finding.id);
            let _ = writeln!(
                out,
                "- **{title}** (`{}`, {}, {}): {}",
                finding.id,
                finding.outcome,
                finding.severity,
                shorten(&finding.detail, home)
            );
            if let Some(fix) = &finding.fix {
                let _ = write!(out, "  - Remedio: {}", fix.summary);
                if let Some(argv) = &fix.argv {
                    let _ = write!(out, " `{}`", shorten(&argv.join(" "), home));
                }
                out.push('\n');
            }
        }
    }
    if !snapshot.delta.new.is_empty() || !snapshot.delta.resolved.is_empty() {
        let _ = writeln!(out, "\n## Cambios desde la comprobación anterior\n");
        for id in &snapshot.delta.new {
            let _ = writeln!(out, "- Nuevo: `{id}`");
        }
        for id in &snapshot.delta.resolved {
            let _ = writeln!(out, "- Resuelto: `{id}`");
        }
    }
    out
}

/// El snapshot completo en JSON, con `$HOME` abreviado.
pub fn json(snapshot: &Snapshot, home: &str) -> String {
    let text = serde_json::to_string_pretty(snapshot).unwrap_or_default();
    shorten(&text, home)
}
