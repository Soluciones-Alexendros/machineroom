//! Estado del MachineRoom instalado, traducido a pilotos.
//!
//! La única fuente es `mr doctor` (ADR-0033): `--harness all --user` para los
//! arneses y `--fast` para el runtime. Este módulo no reimplementa ninguna
//! comprobación; solo agrupa sus resultados por agente y decide el color:
//!
//! - rojo: alguna comprobación obligatoria falla (`severity: error`) o no hay runtime;
//! - ámbar: avisos (`warning`) o el agente no tiene la instalación que necesita;
//! - azul: sano y con el agente o `mr-mcp` en marcha ahora mismo;
//! - verde: sano y en reposo.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
/// Ordenado de mejor a peor: `max()` da el piloto global.
pub enum Led {
    Green,
    Blue,
    Amber,
    Red,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub outcome: String,
    pub severity: String,
    pub detail: String,
    /// Nombre legible, qué importa y dónde leer más: los pone `mr doctor` (F2).
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub doc: Option<String>,
    /// Remedio propuesto por `mr doctor` cuando el check no pasa.
    #[serde(default)]
    pub fix: Option<Fix>,
}

/// Propuesta de arreglo de `mr doctor`. El panel nunca ejecuta su `argv`:
/// solo la [`crate::actions::Action`] que reconoce el catálogo cerrado.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub scope: String,
    pub summary: String,
    #[serde(default)]
    pub argv: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<Vec<String>>,
    /// La acción del catálogo que ejecuta este arreglo, si la hay
    /// ([`crate::actions::from_fix`]). Sin ella, el panel solo deja copiar.
    #[serde(default)]
    pub action: Option<crate::actions::Action>,
}

/// Qué cambió entre dos comprobaciones completas (ids `piloto/check`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub new: Vec<String>,
    pub resolved: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Lamp {
    pub id: String,
    pub label: String,
    pub led: Led,
    pub summary: String,
    /// Lo que hay que enseñar en la tarjeta: lo que no pasa.
    pub findings: Vec<Finding>,
    /// Todas las comprobaciones del piloto, para la vista Diagnóstico.
    #[serde(default)]
    pub checks: Vec<Finding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub runtime: String,
    pub version: Option<String>,
    pub lamps: Vec<Lamp>,
    /// Segundos Unix de la última comprobación completa con `mr doctor`.
    #[serde(default)]
    pub checked_at: u64,
    /// `true` si viene de la cache de disco y aún no se ha vuelto a comprobar.
    #[serde(default)]
    pub cached: bool,
    /// Cambios frente a la comprobación completa anterior.
    #[serde(default)]
    pub delta: Delta,
}

impl Snapshot {
    /// El peor piloto: lo que enseñan la bandeja y el resumen.
    pub fn overall(&self) -> Led {
        self.lamps
            .iter()
            .map(|lamp| lamp.led)
            .max()
            .unwrap_or(Led::Red)
    }
}

/// Ids `piloto/check` de lo que no pasa.
pub fn failing(snapshot: &Snapshot) -> BTreeSet<String> {
    snapshot
        .lamps
        .iter()
        .flat_map(|lamp| {
            lamp.findings
                .iter()
                .map(move |finding| format!("{}/{}", lamp.id, finding.id))
        })
        .collect()
}

/// Qué apareció y qué se resolvió entre `before` y `after`.
pub fn delta(before: &Snapshot, after: &Snapshot) -> Delta {
    let (old, new) = (failing(before), failing(after));
    Delta {
        new: new.difference(&old).cloned().collect(),
        resolved: old.difference(&new).cloned().collect(),
    }
}

/// Segundos Unix de ahora.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// Agentes y procesos que los representan en `/proc`.
#[derive(Clone, Debug, Default)]
pub struct Activity {
    pub processes: BTreeSet<String>,
}

impl Activity {
    fn any(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.processes.contains(*name))
    }
}

struct Group {
    id: &'static str,
    label: &'static str,
    prefixes: &'static [&'static str],
    processes: &'static [&'static str],
    /// La comprobación cuyo `not_applicable` significa "no instalado".
    install_check: Option<&'static str>,
}

const GROUPS: [Group; 3] = [
    Group {
        id: "claude-code",
        label: "Claude Code",
        prefixes: &["claude-code-"],
        processes: &["claude"],
        install_check: Some("claude-code-skill-links"),
    },
    Group {
        id: "grok-build",
        label: "Grok Build",
        prefixes: &["grok-", "cursor-full-components"],
        processes: &["grok"],
        install_check: None,
    },
    Group {
        id: "opencode",
        label: "OpenCode",
        prefixes: &["opencode-"],
        processes: &["opencode"],
        install_check: Some("opencode-skill-links"),
    },
];

fn findings(report: &Value) -> Vec<Finding> {
    report["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|check| {
            let text = |key: &str| check[key].as_str().map(str::to_owned);
            Finding {
                id: text("id").unwrap_or_default(),
                outcome: text("outcome").unwrap_or_default(),
                severity: text("severity").unwrap_or_else(|| "info".into()),
                detail: text("detail").unwrap_or_default(),
                title: text("title"),
                why: text("why"),
                doc: text("doc"),
                fix: serde_json::from_value::<Fix>(check["fix"].clone())
                    .ok()
                    .map(|mut fix| {
                        fix.action = fix.argv.as_deref().and_then(crate::actions::from_fix);
                        fix
                    }),
            }
        })
        .collect()
}

fn worst(findings: &[Finding]) -> Option<Led> {
    if findings.iter().any(|finding| finding.severity == "error") {
        Some(Led::Red)
    } else if findings.iter().any(|finding| finding.severity == "warning") {
        Some(Led::Amber)
    } else {
        None
    }
}

/// Lo que hay que enseñar: todo lo que no pasa, salvo `not_applicable`
/// informativos (arneses que no se usan, superficies opcionales).
fn visible(findings: Vec<Finding>) -> Vec<Finding> {
    findings
        .into_iter()
        .filter(|finding| finding.outcome != "pass" && finding.severity != "info")
        .collect()
}

fn summary(led: Led) -> String {
    match led {
        Led::Green => "Correcto, en reposo",
        Led::Blue => "En funcionamiento",
        Led::Amber => "Hay avisos",
        Led::Red => "Hay errores",
    }
    .to_owned()
}

fn install_all(last: &str) -> Vec<String> {
    ["mr", "install", "--harness", "all", "--user", last]
        .map(String::from)
        .to_vec()
}

/// Hallazgo sintético de `mr doctor --fast` (no es un check del informe completo).
fn integrity() -> Finding {
    Finding {
        title: Some("Integridad del runtime".into()),
        why: Some("`mr doctor --fast` compara el runtime con su manifiesto sin red.".into()),
        doc: Some("docs/repair-contract.md#mr-diagnose".into()),
        ..Finding::default()
    }
}

/// Agrupa un informe de `mr doctor --harness all --user` y uno de
/// `mr doctor --fast` en un piloto por agente más el del runtime.
pub fn classify(report: &Value, fast: &Value, activity: &Activity) -> Vec<Lamp> {
    let all = findings(report);
    let reported = report["checks"].is_array();
    let owned = |finding: &Finding| {
        GROUPS.iter().any(|group| {
            group
                .prefixes
                .iter()
                .any(|prefix| finding.id.starts_with(prefix))
        })
    };
    let claude_catalog = all
        .iter()
        .find(|finding| finding.id == "claude-code-skill-links")
        .map(|finding| finding.outcome.clone());
    let mut lamps = Vec::new();

    let mut runtime: Vec<Finding> = all
        .iter()
        .filter(|finding| !owned(finding) && !finding.id.starts_with("codex-"))
        .cloned()
        .collect();
    if !reported {
        runtime.push(Finding {
            id: "doctor-report".into(),
            outcome: "not_run".into(),
            severity: "error".into(),
            detail: "mr doctor no devolvió un informe".into(),
            title: Some("Comprobación completa".into()),
            why: Some("Sin el informe de `mr doctor` no se sabe cómo están los agentes.".into()),
            doc: Some("docs/harness-setup.md#arneses-y-destinos".into()),
            fix: None,
        });
    }
    match fast["outcome"].as_str() {
        Some("pass") => {}
        Some(outcome) => runtime.push(Finding {
            id: "runtime-integrity".into(),
            outcome: outcome.into(),
            severity: "error".into(),
            detail: fast["detail"]
                .as_str()
                .unwrap_or("mr doctor --fast no pasa")
                .into(),
            ..integrity()
        }),
        None => runtime.push(Finding {
            id: "runtime-integrity".into(),
            outcome: "not_run".into(),
            severity: "error".into(),
            detail: "mr doctor --fast no devolvió un informe".into(),
            ..integrity()
        }),
    }
    for warning in fast["warnings"].as_array().into_iter().flatten() {
        runtime.push(Finding {
            id: "runtime-warning".into(),
            outcome: "warning".into(),
            severity: "warning".into(),
            detail: warning.as_str().unwrap_or_default().into(),
            title: Some("Aviso del runtime".into()),
            why: Some("`mr doctor --fast` avisa de algo que no rompe la instalación.".into()),
            doc: Some("docs/install.md#verificación".into()),
            fix: None,
        });
    }
    let led = worst(&runtime).unwrap_or(if activity.any(&["mr-mcp"]) {
        Led::Blue
    } else {
        Led::Green
    });
    lamps.push(Lamp {
        id: "runtime".into(),
        label: "Runtime".into(),
        led,
        summary: summary(led),
        findings: visible(runtime.clone()),
        checks: runtime,
    });

    for group in &GROUPS {
        let mut mine: Vec<Finding> = all
            .iter()
            .filter(|finding| {
                group
                    .prefixes
                    .iter()
                    .any(|prefix| finding.id.starts_with(prefix))
            })
            .cloned()
            .collect();
        if !reported {
            mine.push(Finding {
                id: format!("{}-unchecked", group.id),
                outcome: "not_run".into(),
                severity: "warning".into(),
                detail: "Sin comprobar: mr doctor no devolvió un informe".into(),
                title: Some("Sin comprobar".into()),
                ..Finding::default()
            });
        }
        let missing = group.install_check.is_some_and(|id| {
            mine.iter()
                .any(|finding| finding.id == id && finding.outcome == "not_applicable")
        });
        if missing {
            mine.push(Finding {
                id: format!("{}-install", group.id),
                outcome: "not_installed".into(),
                severity: "warning".into(),
                detail: "No instalado: ejecuta `mr install --harness all --user`".into(),
                title: Some("Instalación".into()),
                why: Some("Este agente no tiene la instalación única de MachineRoom.".into()),
                doc: Some("docs/install.md#instalación-única-para-los-tres-agentes".into()),
                fix: Some(Fix {
                    scope: "harness".into(),
                    summary: "Instalar la instalación única (Claude Code, Grok Build y OpenCode)."
                        .into(),
                    argv: Some(install_all("--verify")),
                    dry_run: Some(install_all("--dry-run")),
                    action: Some(crate::actions::Action::ReinstallAgent {
                        harness: crate::actions::Harness::All,
                    }),
                }),
            });
        }
        // El terminal de Grok Build lee el catálogo de Claude Code (ADR-0033).
        if reported && group.id == "grok-build" && claude_catalog.as_deref() != Some("pass") {
            mine.push(Finding {
                id: "grok-build-catalog".into(),
                outcome: "not_installed".into(),
                severity: "warning".into(),
                detail: "Grok Build usa el catálogo de ~/.claude, que no está instalado o no pasa"
                    .into(),
                title: Some("Catálogo compartido".into()),
                why: Some(
                    "El terminal de Grok Build lee las skills de Claude Code (ADR-0033).".into(),
                ),
                doc: Some(
                    "docs/architecture/decisions/ADR-0033-catalogo-unico-en-claude.md".into(),
                ),
                fix: Some(Fix {
                    scope: "harness".into(),
                    summary: "Instalar la instalación única (Claude Code, Grok Build y OpenCode)."
                        .into(),
                    argv: Some(install_all("--verify")),
                    dry_run: Some(install_all("--dry-run")),
                    action: Some(crate::actions::Action::ReinstallAgent {
                        harness: crate::actions::Harness::All,
                    }),
                }),
            });
        }
        let led = worst(&mine).unwrap_or(if activity.any(group.processes) {
            Led::Blue
        } else {
            Led::Green
        });
        lamps.push(Lamp {
            id: group.id.into(),
            label: group.label.into(),
            led,
            summary: summary(led),
            findings: visible(mine.clone()),
            checks: mine,
        });
    }
    lamps
}

/// `$MACHINEROOM_RUNTIME` o `${XDG_DATA_HOME:-~/.local/share}/machineroom/current`.
pub fn runtime_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("MACHINEROOM_RUNTIME") {
        return PathBuf::from(path);
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    data.join("machineroom/current")
}

/// Nombres de los procesos en marcha (`comm` y el nombre de `argv[0]`).
pub fn activity(proc_root: &Path) -> Activity {
    let mut processes = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return Activity::default();
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .bytes()
            .all(|byte| byte.is_ascii_digit())
        {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(entry.path().join("comm")) {
            processes.insert(comm.trim().to_owned());
        }
        if let Ok(cmdline) = std::fs::read(entry.path().join("cmdline"))
            && let Some(argv0) = cmdline.split(|byte| *byte == 0).next()
            && let Some(base) = Path::new(&*String::from_utf8_lossy(argv0)).file_name()
        {
            processes.insert(base.to_string_lossy().into_owned());
        }
    }
    Activity { processes }
}

fn run_json(command: &mut Command) -> Value {
    command
        .output()
        .ok()
        .and_then(|output| serde_json::from_slice(&output.stdout).ok())
        .unwrap_or(Value::Null)
}

/// El binario `mr` del runtime instalado.
pub fn mr_path(runtime: &Path) -> PathBuf {
    runtime.join("bin/mr")
}

/// `mr doctor --harness all --user`: lento (todos los arneses).
pub fn read_full(runtime: &Path) -> Value {
    run_json(
        Command::new(mr_path(runtime))
            .args(["doctor", "--harness", "all", "--user", "--source"])
            .arg(runtime)
            .arg("--json"),
    )
}

/// `mr doctor --fast`: integridad del runtime, barato.
pub fn read_fast(runtime: &Path) -> Value {
    run_json(
        Command::new(mr_path(runtime))
            .args(["doctor", "--fast", "--runtime"])
            .arg(runtime)
            .arg("--json"),
    )
}

fn missing_runtime(runtime: &Path) -> Snapshot {
    let detail = format!(
        "No hay runtime en {}: instala MachineRoom",
        runtime.display()
    );
    let mut lamps = vec![Lamp {
        id: "runtime".into(),
        label: "Runtime".into(),
        led: Led::Red,
        summary: summary(Led::Red),
        findings: vec![Finding {
            id: "runtime-missing".into(),
            outcome: "fail".into(),
            severity: "error".into(),
            detail,
            title: Some("Runtime".into()),
            why: Some("Sin runtime no hay `mr`, ni skills, ni MCP para ningún agente.".into()),
            doc: Some("docs/install.md#instalación-en-un-comando".into()),
            fix: None,
        }],
        checks: Vec::new(),
    }];
    for group in &GROUPS {
        lamps.push(Lamp {
            id: group.id.into(),
            label: group.label.into(),
            led: Led::Red,
            summary: summary(Led::Red),
            findings: Vec::new(),
            checks: Vec::new(),
        });
    }
    Snapshot {
        runtime: runtime.display().to_string(),
        version: None,
        lamps,
        checked_at: now(),
        cached: false,
        delta: Delta::default(),
    }
}

/// Construye el snapshot a partir de los informes ya leídos.
pub fn build(runtime: &Path, report: &Value, fast: &Value, activity: &Activity) -> Snapshot {
    if !mr_path(runtime).is_file() {
        return missing_runtime(runtime);
    }
    Snapshot {
        runtime: runtime.display().to_string(),
        version: fast["version"].as_str().map(str::to_owned),
        lamps: classify(report, fast, activity),
        checked_at: now(),
        cached: false,
        delta: Delta::default(),
    }
}

/// Lee el estado real: dos llamadas a `mr doctor` y un barrido de `/proc`.
pub fn snapshot() -> Snapshot {
    let runtime = runtime_dir();
    if !mr_path(&runtime).is_file() {
        return missing_runtime(&runtime);
    }
    build(
        &runtime,
        &read_full(&runtime),
        &read_fast(&runtime),
        &activity(Path::new("/proc")),
    )
}
