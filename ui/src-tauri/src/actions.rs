//! Catálogo cerrado de acciones del panel (plan v2, §6).
//!
//! El frontend solo envía una [`Action`]: el id y, como mucho, un agente o una
//! versión validados aquí. El argv sale siempre de este módulo, nunca del
//! frontend ni del JSON de `mr doctor`: un `fix` de doctor solo se ejecuta si
//! [`from_fix`] lo reconoce como una acción del catálogo. Una acción a la vez
//! ([`Runner`]); `uninstall` y `sudo` quedan fuera.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Agentes a los que se puede reinstalar la configuración.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Harness {
    All,
    ClaudeCode,
    GrokBuild,
    Opencode,
}

impl Harness {
    pub fn as_str(self) -> &'static str {
        match self {
            Harness::All => "all",
            Harness::ClaudeCode => "claude-code",
            Harness::GrokBuild => "grok-build",
            Harness::Opencode => "opencode",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [
            Harness::All,
            Harness::ClaudeCode,
            Harness::GrokBuild,
            Harness::Opencode,
        ]
        .into_iter()
        .find(|harness| harness.as_str() == text)
    }

    fn label(self) -> &'static str {
        match self {
            Harness::All => "todos los agentes",
            Harness::ClaudeCode => "Claude Code",
            Harness::GrokBuild => "Grok Build",
            Harness::Opencode => "OpenCode",
        }
    }
}

/// Una acción del catálogo. Serializada como `{"id": "...", ...}`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "id", rename_all = "kebab-case")]
pub enum Action {
    DiagnoseRuntime,
    ReinstallRuntime { version: String },
    ReinstallAgent { harness: Harness },
    UpdateCheck,
    UpdateApply,
    Rollback,
    RuntimeSync,
}

/// Cuánta confirmación pide una acción antes de ejecutarse.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Confirm {
    /// Solo lectura: se ejecuta sin diálogo.
    None,
    /// Diálogo con la vista previa y un botón.
    Normal,
    /// Además hay que escribir la palabra de [`Plan::confirm_word`].
    Reinforced,
}

/// Lo que el panel enseña antes de ejecutar: comando, vista previa y verificación.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub action: Action,
    pub title: String,
    pub description: String,
    /// argv completo, empezando por la ruta de `mr`.
    pub command: Vec<String>,
    /// argv de la vista previa (`--dry-run` o equivalente de solo lectura).
    pub preview: Option<Vec<String>>,
    pub confirm: Confirm,
    pub confirm_word: Option<String>,
    /// argv que debe salir con 0 después para dar la acción por resuelta.
    pub verify: Option<Vec<String>>,
    /// Cambia algo en disco (para el historial y el cerrojo).
    pub mutates: bool,
}

fn semver(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 6 && part.bytes().all(|b| b.is_ascii_digit())
        })
}

impl Action {
    /// Rechaza parámetros fuera de lo permitido (versión que no es `X.Y.Z`).
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Action::ReinstallRuntime { version } if !semver(version) => {
                Err(format!("versión no válida: {version}"))
            }
            _ => Ok(()),
        }
    }

    pub fn plan(&self, runtime: &Path) -> Result<Plan, String> {
        self.validate()?;
        let mr = runtime.join("bin/mr").to_string_lossy().into_owned();
        let rt = runtime.to_string_lossy().into_owned();
        let argv = |args: &[&str]| -> Vec<String> {
            std::iter::once(mr.clone())
                .chain(args.iter().map(|arg| (*arg).to_owned()))
                .collect()
        };
        let fast = Some(argv(&["doctor", "--fast", "--runtime", &rt, "--json"]));
        let plan = |title: String,
                    description: &str,
                    command: Vec<String>,
                    preview: Option<Vec<String>>,
                    confirm: Confirm,
                    verify: Option<Vec<String>>| Plan {
            action: self.clone(),
            title,
            description: description.to_owned(),
            command,
            preview,
            confirm,
            confirm_word: (confirm == Confirm::Reinforced).then(|| self.word().to_owned()),
            verify,
            mutates: confirm != Confirm::None,
        };
        Ok(match self {
            Action::DiagnoseRuntime => plan(
                "Diagnosticar el runtime".into(),
                "Compara cada fichero del runtime con su manifiesto. Solo lee.",
                argv(&["diagnose", "--runtime", &rt, "--json"]),
                None,
                Confirm::None,
                None,
            ),
            Action::ReinstallRuntime { version } => plan(
                format!("Reinstalar el runtime {version}"),
                "Descarga la release verificada y la vuelve a activar. No toca la configuración de los agentes.",
                argv(&["install", "--version", version, "--runtime", &rt, "--json"]),
                Some(argv(&[
                    "install",
                    "--version",
                    version,
                    "--runtime",
                    &rt,
                    "--dry-run",
                    "--json",
                ])),
                Confirm::Normal,
                fast,
            ),
            Action::ReinstallAgent { harness } => {
                let name = harness.as_str();
                plan(
                    format!("Reinstalar {}", harness.label()),
                    "Rehace enlaces de skills y configuración (MCP, hooks) del agente y lo verifica. Idempotente.",
                    argv(&[
                        "install",
                        "--harness",
                        name,
                        "--user",
                        "--runtime",
                        &rt,
                        "--verify",
                        "--json",
                    ]),
                    Some(argv(&[
                        "install",
                        "--harness",
                        name,
                        "--user",
                        "--runtime",
                        &rt,
                        "--dry-run",
                        "--json",
                    ])),
                    Confirm::Normal,
                    Some(argv(&[
                        "doctor",
                        "--harness",
                        name,
                        "--user",
                        "--source",
                        &rt,
                        "--json",
                    ])),
                )
            }
            Action::UpdateCheck => plan(
                "Buscar actualización".into(),
                "Consulta si hay una versión más nueva. Solo lee.",
                argv(&["update", "--check", "--runtime", &rt, "--json"]),
                None,
                Confirm::None,
                None,
            ),
            Action::UpdateApply => plan(
                "Actualizar MachineRoom".into(),
                "Instala la última versión estable y la activa. Si algo sale mal, «Volver a la versión anterior» la deshace.",
                argv(&["update", "--apply", "--runtime", &rt, "--json"]),
                // `mr update --apply` no admite --dry-run: la vista previa es --check.
                Some(argv(&["update", "--check", "--runtime", &rt, "--json"])),
                Confirm::Reinforced,
                fast,
            ),
            Action::Rollback => plan(
                "Volver a la versión anterior".into(),
                "Reactiva el runtime previo a la última actualización.",
                argv(&["rollback", "--runtime", &rt, "--json"]),
                None,
                Confirm::Reinforced,
                fast,
            ),
            Action::RuntimeSync => plan(
                "Sincronizar el runtime".into(),
                "Alinea el runtime con la última release publicada.",
                argv(&["runtime-sync", "--latest", "--runtime", &rt, "--json"]),
                Some(argv(&[
                    "runtime-sync",
                    "--latest",
                    "--runtime",
                    &rt,
                    "--dry-run",
                    "--json",
                ])),
                Confirm::Normal,
                fast,
            ),
        })
    }

    fn word(&self) -> &'static str {
        match self {
            Action::UpdateApply => "actualizar",
            Action::Rollback => "revertir",
            _ => "confirmar",
        }
    }
}

/// Todas las acciones que el panel ofrece sin contexto (vista Mantenimiento).
pub fn catalog() -> Vec<Action> {
    vec![
        Action::DiagnoseRuntime,
        Action::UpdateCheck,
        Action::ReinstallAgent {
            harness: Harness::All,
        },
        Action::ReinstallAgent {
            harness: Harness::ClaudeCode,
        },
        Action::ReinstallAgent {
            harness: Harness::GrokBuild,
        },
        Action::ReinstallAgent {
            harness: Harness::Opencode,
        },
        Action::RuntimeSync,
        Action::UpdateApply,
        Action::Rollback,
    ]
}

/// Reconoce un `fix.argv` de `mr doctor` como acción del catálogo, o nada.
///
/// Solo dos formas: `mr install --version X.Y.Z` (runtime) y
/// `mr install --harness H --user --verify` (agente). Cualquier otra cosa,
/// `--repo` incluido, se queda en «copiar el comando».
pub fn from_fix(argv: &[String]) -> Option<Action> {
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["mr", "install", "--version", version] if semver(version) => {
            Some(Action::ReinstallRuntime {
                version: (*version).to_owned(),
            })
        }
        ["mr", "install", "--harness", harness, "--user", "--verify"] => {
            Harness::parse(harness).map(|harness| Action::ReinstallAgent { harness })
        }
        _ => None,
    }
}

/// Una línea de salida en vivo.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub stream: &'static str,
    pub text: String,
}

/// Resultado de ejecutar un argv.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Run {
    pub argv: Vec<String>,
    pub code: Option<i32>,
    pub millis: u64,
    /// Últimas líneas (como mucho [`TAIL`]).
    pub tail: Vec<String>,
    /// `outcome` del JSON de `mr`, si lo hubo.
    pub outcome: Option<String>,
}

impl Run {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

pub const TAIL: usize = 60;

/// Ejecuta `argv` sin shell, con stdin cerrado, y entrega cada línea a `on_line`.
pub fn execute(argv: &[String], on_line: &(dyn Fn(Line) + Sync)) -> Run {
    let started = Instant::now();
    let mut run = Run {
        argv: argv.to_vec(),
        ..Run::default()
    };
    let Some((program, args)) = argv.split_first() else {
        return run;
    };
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            let text = format!("no se pudo lanzar {program}: {error}");
            on_line(Line {
                stream: "stderr",
                text: text.clone(),
            });
            run.tail.push(text);
            run.millis = started.elapsed().as_millis() as u64;
            return run;
        }
    };
    let collected: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    std::thread::scope(|scope| {
        let pump = |stream: &'static str, reader: Box<dyn std::io::Read + Send>| {
            let collected = &collected;
            scope.spawn(move || {
                // Con `lines()`, un byte que no es UTF-8 cerraría la tubería y
                // mataría al comando a medias (SIGPIPE).
                for bytes in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
                    let text = String::from_utf8_lossy(&bytes);
                    let text = text.strip_suffix('\r').unwrap_or(&text).to_owned();
                    on_line(Line {
                        stream,
                        text: text.clone(),
                    });
                    if let Ok(mut lines) = collected.lock() {
                        lines.push(text);
                    }
                }
            });
        };
        if let Some(out) = stdout {
            pump("stdout", Box::new(out));
        }
        if let Some(err) = stderr {
            pump("stderr", Box::new(err));
        }
    });
    run.code = child.wait().ok().and_then(|status| status.code());
    run.millis = started.elapsed().as_millis() as u64;
    let lines = collected.into_inner().unwrap_or_default();
    run.outcome = lines
        .iter()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|value| value["outcome"].as_str().map(str::to_owned));
    let skip = lines.len().saturating_sub(TAIL);
    run.tail = lines.into_iter().skip(skip).collect();
    run
}

/// Cómo terminó una acción, para el historial.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionResult {
    /// Vista previa (`--dry-run`) terminada.
    Previewed,
    /// Terminó con 0 y, si tenía verificación, la verificación pasó.
    Resolved,
    /// Terminó con 0 pero la verificación no pasó.
    Unresolved,
    /// El comando falló.
    Failed,
    /// Solo lectura terminada con 0.
    Done,
}

/// Ejecución completa de una acción: comando y, si procede, verificación.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Outcome {
    pub action: Action,
    pub title: String,
    pub preview: bool,
    pub result: ActionResult,
    pub run: Run,
    pub verify: Option<Run>,
}

/// Cerrojo: una acción a la vez en todo el panel.
#[derive(Clone, Default)]
pub struct Runner {
    busy: Arc<Mutex<Option<Action>>>,
}

impl Runner {
    pub fn busy(&self) -> Option<Action> {
        self.busy.lock().ok().and_then(|guard| guard.clone())
    }

    /// Ejecuta la vista previa (`preview = true`) o la acción con su verificación.
    /// Falla sin ejecutar nada si ya hay otra acción en marcha o la acción no
    /// tiene vista previa.
    pub fn run(
        &self,
        action: &Action,
        runtime: &Path,
        preview: bool,
        on_line: &(dyn Fn(Line) + Sync),
    ) -> Result<Outcome, String> {
        let plan = action.plan(runtime)?;
        let argv = if preview {
            plan.preview
                .clone()
                .ok_or("esta acción no tiene vista previa")?
        } else {
            plan.command.clone()
        };
        {
            let mut busy = self.busy.lock().map_err(|_| "cerrojo envenenado")?;
            if let Some(other) = busy.as_ref() {
                return Err(format!("ya hay una acción en marcha: {other:?}"));
            }
            *busy = Some(action.clone());
        }
        let release = Release(self.busy.clone());
        let run = execute(&argv, on_line);
        let mut verify = None;
        let result = if preview {
            if run.ok() {
                ActionResult::Previewed
            } else {
                ActionResult::Failed
            }
        } else if !run.ok() {
            ActionResult::Failed
        } else if let Some(check) = &plan.verify {
            on_line(Line {
                stream: "panel",
                text: "Verificando…".into(),
            });
            let checked = execute(check, &|_| {});
            let passed = checked.ok();
            verify = Some(checked);
            if passed {
                ActionResult::Resolved
            } else {
                ActionResult::Unresolved
            }
        } else if plan.mutates {
            ActionResult::Resolved
        } else {
            ActionResult::Done
        };
        drop(release);
        Ok(Outcome {
            action: action.clone(),
            title: plan.title,
            preview,
            result,
            run,
            verify,
        })
    }
}

/// Suelta el cerrojo también si `execute` entra en pánico.
struct Release(Arc<Mutex<Option<Action>>>);

impl Drop for Release {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.0.lock() {
            *busy = None;
        }
    }
}

/// Ruta del runtime por defecto, la misma que lee el panel.
pub fn runtime() -> PathBuf {
    crate::status::runtime_dir()
}
