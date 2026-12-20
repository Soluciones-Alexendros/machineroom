//! Vigila los ficheros que cambian el estado de la instalación y pide una
//! comprobación completa cuando algo relevante cambia (agrupando 500 ms).
//!
//! No vigila árboles recursivos: `~/.claude` se escribe sin parar (historial,
//! proyectos), así que solo cuentan las rutas de `rules`.
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Rule {
    /// Cuenta solo este fichero.
    Exact(PathBuf),
    /// Cuenta cualquier entrada directa de este directorio.
    Children(PathBuf),
}

impl Rule {
    fn matches(&self, path: &Path) -> bool {
        match self {
            Rule::Exact(file) => path == file,
            Rule::Children(dir) => path.parent() == Some(dir.as_path()) || path == dir,
        }
    }

    /// El directorio que hay que vigilar para ver este cambio.
    fn dir(&self) -> Option<&Path> {
        match self {
            Rule::Exact(file) => file.parent(),
            Rule::Children(dir) => Some(dir),
        }
    }
}

/// Lo que cambia el estado: el enlace `current` (cambio de versión), el binario
/// y el manifiesto del runtime, los enlaces de skills de cada arnés, la
/// configuración de OpenCode y el aviso del hook de pacman.
///
/// Nada de "cualquier fichero del runtime": si `mr doctor` escribiera ahí, cada
/// comprobación provocaría otra.
pub fn rules(home: &Path, runtime: &Path) -> Vec<Rule> {
    vec![
        Rule::Exact(runtime.to_path_buf()),
        Rule::Exact(runtime.join("bin/mr")),
        Rule::Exact(runtime.join(".runtime-manifest.json")),
        Rule::Children(home.join(".claude/skills")),
        Rule::Exact(home.join(".claude/settings.json")),
        Rule::Children(home.join(".grok/skills")),
        Rule::Exact(home.join(".config/opencode/opencode.json")),
        Rule::Exact(home.join(".config/opencode/opencode.jsonc")),
        Rule::Children(home.join(".config/opencode/skills")),
        Rule::Exact(PathBuf::from("/run/machineroom-pacman-updated")),
    ]
}

/// Mínimo entre dos comprobaciones pedidas por el vigilante: aunque algo
/// escriba sin parar en una ruta vigilada, como mucho una cada 30 s.
pub const COOLDOWN: Duration = Duration::from_secs(30);

/// ¿Alguna de estas rutas cambiadas importa?
pub fn relevant(rules: &[Rule], paths: &[PathBuf]) -> bool {
    paths
        .iter()
        .any(|path| rules.iter().any(|rule| rule.matches(path)))
}

/// Directorios existentes que hay que vigilar (sin repetir).
pub fn dirs(rules: &[Rule]) -> Vec<PathBuf> {
    rules
        .iter()
        .filter_map(Rule::dir)
        .filter(|dir| dir.is_dir())
        .map(Path::to_path_buf)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Arranca el vigilante. Hay que conservar el valor devuelto: al soltarlo se
/// deja de vigilar. `None` si inotify no está disponible (queda el sondeo).
pub fn spawn<F>(rules: Vec<Rule>, on_dirty: F) -> Option<RecommendedWatcher>
where
    F: Fn() + Send + 'static,
{
    let (send, receive) = mpsc::channel::<()>();
    let matching = rules.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && !event.kind.is_access()
            && relevant(&matching, &event.paths)
        {
            let _ = send.send(());
        }
    })
    .ok()?;
    for dir in dirs(&rules) {
        let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
    }
    std::thread::spawn(move || {
        while receive.recv().is_ok() {
            // Agrupa la ráfaga (un `mr install` toca decenas de enlaces).
            while receive.recv_timeout(Duration::from_millis(500)).is_ok() {}
            on_dirty();
            std::thread::sleep(COOLDOWN);
        }
    });
    Some(watcher)
}
