//! Explanation and remedy for each `mr doctor` check (panel v2, F2).
//!
//! `finalize` stamps every check with `title`, `why` and `doc`, and checks that
//! do not pass with a `fix`. The text is operator-facing, in Spanish, like the
//! rest of the operator documentation; identifiers and commands stay in English.
//!
//! `fix.argv` is a proposal, not an authorization: the panel only runs an argv
//! that matches its own closed action catalog. `scope` says who acts:
//! `runtime` and `harness` fixes are reinstalls through `mr install`; `manual`
//! fixes (uninstalls, project edits) are shown for the operator to copy.
use serde_json::{Value, json};

/// Context that turns a remedy into concrete arguments.
pub(crate) struct Context<'a> {
    /// Version of the installed payload (`package.json` of `--source`).
    pub version: Option<&'a str>,
    /// `--user` install: remedies use `--user`, otherwise `--repo <target>`.
    pub user: bool,
    pub target: &'a str,
}

struct Entry {
    title: &'static str,
    why: &'static str,
    doc: &'static str,
    fix: Remedy,
}

enum Remedy {
    /// Reinstall the runtime at the same version.
    Runtime,
    /// Reinstall the single install (catalog in `.claude`, config for OpenCode).
    All,
    /// Reinstall one harness outside `all` (`grok-build`, `codex`).
    Harness,
    /// Shown to the operator, never run by the panel.
    Manual(&'static str),
    /// Informative checks: nothing to fix.
    None,
}

const RUNTIME_DOC: &str = "docs/install.md#verificación";
const SINGLE_DOC: &str = "docs/install.md#instalación-única-para-los-tres-agentes";
const PANEL_DOC: &str = "docs/panel.md#pilotos";

fn entry(id: &str) -> Entry {
    let (title, why, doc, fix) = match id {
        "package-version" => (
            "Versión del paquete",
            "El runtime instalado y su paquete deben ser la misma versión; si no, los agentes cargan skills de otra release.",
            RUNTIME_DOC,
            Remedy::Runtime,
        ),
        "runtime-version" => (
            "Versión del runtime",
            "`mr` y el catálogo que instala tienen que venir de la misma release.",
            RUNTIME_DOC,
            Remedy::Runtime,
        ),
        "runtime-payload" => (
            "Contenido del runtime",
            "Faltan rutas del payload: algún comando o skill no estará disponible.",
            "docs/repair-contract.md#1-ámbito",
            Remedy::Runtime,
        ),
        "runtime-digest" => (
            "Integridad del runtime",
            "Algún fichero del runtime no coincide con su manifiesto: puede ser una edición a mano o un fichero corrupto.",
            "docs/repair-contract.md#mr-diagnose",
            Remedy::Runtime,
        ),
        "skill-catalog" | "skills-registry" => (
            "Catálogo de skills",
            "Cada skill debe declarar su versión y estar en el registro; si no, el enrutado no la encuentra.",
            RUNTIME_DOC,
            Remedy::Runtime,
        ),
        "legacy-runtime-home" => (
            "Runtime antiguo en ~/.machineroom",
            "Un runtime viejo fuera de `~/.local/share/machineroom` puede tapar al actual.",
            RUNTIME_DOC,
            Remedy::Manual(
                "Revisa ~/.machineroom y reinstala con `mr install --harness all --user`.",
            ),
        ),
        "handoffs" => (
            "Traspasos entre fases",
            "`project.yaml` nombra skills que no existen en el catálogo instalado.",
            "docs/plan-execution.md",
            Remedy::Manual("Corrige los `handoffs` de `.machineroom/project.yaml`."),
        ),
        "claude-code-skill-links" | "opencode-skill-links" => (
            "Skills instaladas",
            "Los enlaces de skills del agente deben coincidir con el manifiesto de la instalación.",
            SINGLE_DOC,
            Remedy::All,
        ),
        "grok-build-skill-links" | "codex-skill-links" => (
            "Skills instaladas",
            "Este arnés está fuera de la instalación única; si está instalado, sus enlaces deben coincidir con el manifiesto.",
            "docs/install.md#instalación-de-cada-arnés",
            Remedy::Harness,
        ),
        "claude-code-settings" => (
            "Ajustes de Claude Code",
            "La instalación fusiona sus ajustes en `settings.json` sin pisar los tuyos.",
            SINGLE_DOC,
            Remedy::All,
        ),
        "claude-code-shell-gate" => (
            "Filtro de comandos de Claude Code",
            "El hook `shell-gate` decide qué comandos de shell se permiten, se deniegan o se preguntan.",
            SINGLE_DOC,
            Remedy::All,
        ),
        "claude-code-native-discovery"
        | "grok-build-native-discovery"
        | "opencode-native-discovery"
        | "codex-native-discovery" => (
            "Descubrimiento nativo",
            "El propio binario del agente debe listar las skills instaladas.",
            "docs/harness-setup.md#arneses-y-destinos",
            Remedy::All,
        ),
        "opencode-single-catalog" => (
            "Catálogo único en OpenCode",
            "OpenCode lee las skills de `~/.claude/skills`; sin ese catálogo no tiene skills.",
            "docs/architecture/decisions/ADR-0033-catalogo-unico-en-claude.md",
            Remedy::All,
        ),
        "opencode-mcp" => (
            "Servidor MCP en OpenCode",
            "OpenCode debe apuntar el MCP `machineroom` al runtime activo.",
            SINGLE_DOC,
            Remedy::All,
        ),
        "opencode-source-collision" => (
            "Catálogos duplicados en OpenCode",
            "Dos catálogos registrados hacen que OpenCode cargue skills repetidas.",
            SINGLE_DOC,
            Remedy::All,
        ),
        "discovery-duplicates" => (
            "Skills duplicadas",
            "Un agente que ve la misma skill en dos raíces gasta contexto dos veces.",
            SINGLE_DOC,
            Remedy::Manual(
                "Retira el arnés sobrante con `mr uninstall --harness grok-build --user` o `mr uninstall --harness codex --user`.",
            ),
        ),
        "surface-digest" | "surface-settings" | "surface-duplicates" => (
            "Superficies opcionales",
            "Las superficies instaladas con `mr surface` deben coincidir con su manifiesto.",
            "docs/harness-integration.md#claude-code-contract-surfaces",
            Remedy::Manual("Reinstala la superficie con `mr surface install --surface <nombre>`."),
        ),
        "user-config" => (
            "Configuración del usuario",
            "`mr doctor` comprueba que nada ha cambiado tu configuración mientras se ejecutaba.",
            PANEL_DOC,
            Remedy::None,
        ),
        "grok-tui-project-trust" => (
            "Confianza del proyecto en Grok",
            "Los hooks de proyecto del terminal de Grok Build piden confiar en la carpeta.",
            "docs/harness-setup.md#arneses-y-destinos",
            Remedy::None,
        ),
        id if id.starts_with("cursor-") => (
            "Grok Build (escritorio)",
            "La app de escritorio de Grok Build lee el formato `.cursor`.",
            "docs/harness-setup.md#arneses-y-destinos",
            Remedy::Harness,
        ),
        _ => (
            "Comprobación",
            "Comprobación de `mr doctor`.",
            PANEL_DOC,
            Remedy::None,
        ),
    };
    Entry {
        title,
        why,
        doc,
        fix,
    }
}

/// The harness a check belongs to, from its id prefix.
fn harness_of(id: &str) -> Option<&'static str> {
    ["claude-code", "grok-build", "opencode", "codex", "cursor"]
        .into_iter()
        .find(|harness| id.starts_with(&format!("{harness}-")))
        .map(|harness| {
            if harness == "cursor" {
                "grok-build"
            } else {
                harness
            }
        })
}

fn scope_args(context: &Context) -> Vec<String> {
    if context.user {
        vec!["--user".into()]
    } else {
        vec!["--repo".into(), context.target.into()]
    }
}

fn install(harness: &str, context: &Context, last: &str) -> Vec<String> {
    let mut argv: Vec<String> = ["mr", "install", "--harness", harness]
        .map(String::from)
        .to_vec();
    argv.extend(scope_args(context));
    argv.push(last.into());
    argv
}

fn remedy(id: &str, fix: &Remedy, context: &Context) -> Value {
    match fix {
        Remedy::Runtime => match context.version {
            Some(version) => json!({
                "scope": "runtime",
                "summary": format!("Reinstalar el runtime {version} desde su release verificada."),
                "argv": ["mr", "install", "--version", version],
                "dry_run": ["mr", "install", "--version", version, "--dry-run"],
            }),
            None => json!({
                "scope": "manual",
                "summary": "Reinstala el runtime con `mr install --version <versión>`.",
            }),
        },
        Remedy::All => json!({
            "scope": "harness",
            "summary": "Reinstalar la instalación única (Claude Code, Grok Build y OpenCode).",
            "argv": install("all", context, "--verify"),
            "dry_run": install("all", context, "--dry-run"),
        }),
        Remedy::Harness => {
            let harness = harness_of(id).unwrap_or("all");
            json!({
                "scope": "harness",
                "summary": format!("Reinstalar el arnés {harness}."),
                "argv": install(harness, context, "--verify"),
                "dry_run": install(harness, context, "--dry-run"),
            })
        }
        Remedy::Manual(text) => json!({"scope": "manual", "summary": text}),
        Remedy::None => Value::Null,
    }
}

/// Adds `title`, `why`, `doc` and, when the check does not pass, `fix`.
pub(crate) fn annotate(item: &mut Value, context: &Context) {
    let id = item["id"].as_str().unwrap_or_default().to_owned();
    let entry = entry(&id);
    item["title"] = json!(entry.title);
    item["why"] = json!(entry.why);
    item["doc"] = json!(entry.doc);
    let outcome = item["outcome"].as_str().unwrap_or_default();
    if !matches!(outcome, "pass" | "not_applicable") {
        let fix = remedy(&id, &entry.fix, context);
        if !fix.is_null() {
            item["fix"] = fix;
        }
    }
}

/// Every documented check id, for the contract test.
#[cfg(test)]
pub(crate) const KNOWN: &[&str] = &[
    "package-version",
    "runtime-version",
    "runtime-payload",
    "runtime-digest",
    "skill-catalog",
    "skills-registry",
    "legacy-runtime-home",
    "handoffs",
    "claude-code-skill-links",
    "opencode-skill-links",
    "grok-build-skill-links",
    "codex-skill-links",
    "claude-code-settings",
    "claude-code-shell-gate",
    "claude-code-native-discovery",
    "opencode-single-catalog",
    "opencode-mcp",
    "opencode-source-collision",
    "discovery-duplicates",
    "surface-digest",
    "surface-settings",
    "surface-duplicates",
    "user-config",
    "grok-tui-project-trust",
    "cursor-full-components",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn slug(heading: &str) -> String {
        heading
            .trim()
            .to_lowercase()
            .chars()
            .filter_map(|c| match c {
                ' ' => Some('-'),
                c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_known_check_has_text_and_an_existing_doc_anchor() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for id in KNOWN {
            let entry = entry(id);
            assert_ne!(entry.title, "Comprobación", "{id} has no specific entry");
            assert!(entry.why.len() > 20, "{id}");
            let (path, anchor) = entry.doc.split_once('#').unwrap_or((entry.doc, ""));
            let text = std::fs::read_to_string(root.join(path))
                .unwrap_or_else(|_| panic!("{id}: {path} does not exist"));
            if !anchor.is_empty() {
                let found = text
                    .lines()
                    .filter_map(|line| line.strip_prefix('#'))
                    .map(|line| slug(line.trim_start_matches('#')))
                    .any(|candidate| candidate == anchor);
                assert!(found, "{id}: no heading for #{anchor} in {path}");
            }
        }
    }

    #[test]
    fn failing_checks_get_a_concrete_fix() {
        let context = Context {
            version: Some("12.6.0"),
            user: true,
            target: "/home/op",
        };
        let mut item = json!({"id": "opencode-mcp", "outcome": "fail"});
        annotate(&mut item, &context);
        assert_eq!(
            item["fix"]["argv"],
            json!(["mr", "install", "--harness", "all", "--user", "--verify"])
        );
        assert_eq!(
            item["fix"]["dry_run"],
            json!(["mr", "install", "--harness", "all", "--user", "--dry-run"])
        );
        let mut runtime = json!({"id": "runtime-digest", "outcome": "fail"});
        annotate(&mut runtime, &context);
        assert_eq!(
            runtime["fix"]["argv"],
            json!(["mr", "install", "--version", "12.6.0"])
        );
        let mut grok = json!({"id": "cursor-native-policy", "outcome": "fail"});
        annotate(
            &mut grok,
            &Context {
                user: false,
                ..context
            },
        );
        assert_eq!(
            grok["fix"]["argv"],
            json!([
                "mr",
                "install",
                "--harness",
                "grok-build",
                "--repo",
                "/home/op",
                "--verify"
            ])
        );
    }

    #[test]
    fn passing_and_destructive_checks_get_no_runnable_fix() {
        let context = Context {
            version: Some("12.6.0"),
            user: true,
            target: "/home/op",
        };
        let mut pass = json!({"id": "opencode-mcp", "outcome": "pass"});
        annotate(&mut pass, &context);
        assert!(pass.get("fix").is_none());
        assert_eq!(pass["title"], "Servidor MCP en OpenCode");
        let mut duplicates = json!({"id": "discovery-duplicates", "outcome": "fail"});
        annotate(&mut duplicates, &context);
        assert_eq!(duplicates["fix"]["scope"], "manual");
        assert!(
            duplicates["fix"].get("argv").is_none(),
            "uninstall is never proposed as runnable"
        );
    }

    #[test]
    fn every_runnable_fix_is_accepted_by_the_mr_parser() {
        // `mr install` with --verify, --user or --repo is the harness installer and
        // requires --harness; without them it is the release installer.
        let harness_flags = ["--verify", "--user", "--repo", "--harness"];
        for user in [true, false] {
            let context = Context {
                version: Some("12.6.0"),
                user,
                target: "/home/op",
            };
            for id in KNOWN {
                let mut item = json!({"id": id, "outcome": "fail"});
                annotate(&mut item, &context);
                for key in ["argv", "dry_run"] {
                    let Some(argv) = item["fix"][key].as_array() else {
                        continue;
                    };
                    let argv: Vec<&str> = argv.iter().filter_map(Value::as_str).collect();
                    assert_eq!(&argv[..2], ["mr", "install"], "{id}");
                    if argv.iter().any(|arg| harness_flags.contains(arg)) {
                        assert!(argv.contains(&"--harness"), "{id}: {argv:?}");
                    }
                }
            }
        }
    }
}
