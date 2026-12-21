//! Hybrid skill router: lexical intent plus repository context.
//!
//! The router is deterministic and offline. It reads the installed catalog
//! (`skills/*/SKILL.md`) and, when present, the development intent map. It
//! never selects the first catalog entry by default: a request without any
//! lexical or contextual signal abstains with `out_of_scope`.
use crate::Result;
use caseless::Caseless;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

const STOPWORDS: &[&str] = &[
    "de", "del", "el", "la", "las", "los", "en", "con", "un", "una", "uno", "y", "o", "que", "qué",
    "a", "al", "mi", "mis", "tu", "tus", "su", "sus", "por", "para", "es", "son", "the", "of",
    "and", "or", "to", "in", "on", "with", "for", "my", "this", "that", "is", "are", "a", "an",
];

const ROUTINES: &[(&str, &str)] = &[
    ("self_audit", "project-machineroom"),
    ("repo_scan", "project-status"),
    ("specify", "plan-specification"),
];

pub struct Options {
    /// Project whose state feeds the context boosts (`--context`).
    pub repo: PathBuf,
    /// Root that holds the skill catalog (`skills/` + `package.json`). `None` means
    /// the project itself, as in a machineroom checkout.
    pub catalog: Option<PathBuf>,
    pub context: bool,
    pub top: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            repo: PathBuf::from("."),
            catalog: None,
            context: false,
            top: 3,
        }
    }
}

fn normalized(text: &str) -> String {
    text.chars()
        .default_case_fold()
        .nfkd()
        .filter(|&ch| canonical_combining_class(ch) == 0)
        .collect()
}

fn tokenize(text: &str) -> Vec<String> {
    normalized(text)
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

fn query_tokens(text: &str) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .filter(|token| !STOPWORDS.contains(&token.as_str()))
        .collect()
}

fn triggers(root: &Path) -> BTreeMap<String, Vec<String>> {
    let path = root.join("tools/skill-router/intent-map.yaml");
    let mut result: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Ok(bytes) = std::fs::read(path) else {
        return result;
    };
    let Ok(data) = yaml_serde::from_slice::<Value>(&bytes) else {
        return result;
    };
    for intent in data["intents"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, value)| value)
    {
        let patterns: Vec<String> = intent["patterns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(normalized)
            .collect();
        for skill in intent["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            result
                .entry(skill.to_owned())
                .or_default()
                .extend(patterns.iter().cloned());
        }
    }
    result
}

pub(crate) fn routine_skill(id: &str) -> Option<&'static str> {
    ROUTINES
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, skill)| *skill)
}

pub(crate) fn routine(text: &str) -> Option<&'static str> {
    let words: BTreeSet<String> = tokenize(text).into_iter().collect();
    let has = |candidates: &[&str]| candidates.iter().any(|token| words.contains(*token));
    if has(&[
        "instalar",
        "instalacion",
        "diagnostica",
        "diagnosticar",
        "diagnostico",
    ]) && has(&[
        "agente",
        "grok",
        "codex",
        "opencode",
        "habilidades",
        "skills",
        "machineroom",
    ]) {
        return Some("self_audit");
    }
    if has(&["audita", "auditar", "auditoria", "revisa", "revisar"])
        && has(&["repositorio", "repo", "proyecto"])
    {
        return Some("repo_scan");
    }
    if has(&["prepara", "preparar", "planifica", "planificar"])
        && has(&["cambio", "feature", "funcionalidad", "pruebas", "tests"])
    {
        return Some("specify");
    }
    None
}

fn negative_targets(description: &str) -> BTreeSet<String> {
    let mut targets = BTreeSet::new();
    for marker in ["→", "->"] {
        let mut rest = description;
        while let Some((_, tail)) = rest.split_once(marker) {
            let name: String = tail
                .trim_start()
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                .collect();
            if !name.is_empty() {
                targets.insert(name);
            }
            rest = tail;
        }
    }
    targets
}

/// Weighted term frequency over the skill document, length-normalized.
fn term_score(document: &[String], query: &[String]) -> f64 {
    let mut frequencies: BTreeMap<&str, usize> = BTreeMap::new();
    for token in document {
        *frequencies.entry(token.as_str()).or_default() += 1;
    }
    let mut query_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for token in query {
        *query_counts.entry(token.as_str()).or_default() += 1;
    }
    let mut score = 0.0;
    for (token, count) in frequencies {
        if let Some(query_count) = query_counts.get(token) {
            let qf = *query_count as f64;
            score += count as f64 * (1.0 + (1.0 + qf).ln()) * 1.5;
        }
    }
    if document.is_empty() {
        return 0.0;
    }
    score / ((document.len() as f64).sqrt() + 1.0)
}

/// True when `phrase` appears in `haystack` as whole tokens (both are
/// space-joined token lists), so `esta` never matches inside `estado`.
fn contains_phrase(haystack: &str, phrase: &str) -> bool {
    !phrase.is_empty() && format!(" {haystack} ").contains(&format!(" {phrase} "))
}

/// Exact trigger and keyword boosts; Spanish requests depend on these.
///
/// A trigger counts only when its whole phrase appears in the request. A
/// partial word overlap used to score like a full match, so generic verbs
/// (`revisa`, `estado`) pulled unrelated requests toward one skill.
fn boost_score(query: &[String], triggers: &[String], keywords: &[String]) -> f64 {
    let joined = query.join(" ");
    let mut score = 0.0;
    for trigger in triggers {
        let phrase = query_tokens(trigger).join(" ");
        if contains_phrase(&joined, &phrase) {
            score += 5.0;
        }
    }
    for keyword in keywords {
        let phrase = query_tokens(keyword).join(" ");
        if contains_phrase(&joined, &phrase) {
            score += 2.0;
        }
    }
    score
}

fn lexical(description: &str, triggers: &[String], keywords: &[String], query: &[String]) -> f64 {
    let document = tokenize(&format!(
        "{description} {} {}",
        keywords.join(" "),
        triggers.join(" ")
    ));
    term_score(&document, query) + boost_score(query, triggers, keywords)
}

fn modified_paths(repo: &Path) -> Vec<String> {
    // `-z` keeps names verbatim; without it git quotes spaces and non-ASCII.
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["status", "--porcelain", "-z"])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut entries = text.split_terminator('\0');
    let mut paths = Vec::new();
    while let Some(entry) = entries.next() {
        let (Some(state), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        // A rename or copy is followed by its original path.
        if state.contains(['R', 'C']) {
            entries.next();
        }
        paths.push(path.to_owned());
    }
    paths
}

fn phase(repo: &Path) -> Option<String> {
    // YAML with comments when hand-written, JSON when the native writer saved it.
    let bytes = std::fs::read(repo.join(".machineroom/status.yaml")).ok()?;
    let status: Value = yaml_serde::from_slice(&bytes).ok()?;
    status["phase"].as_str().map(str::to_owned)
}

fn context_boosts(repo: &Path) -> (BTreeMap<String, f64>, Vec<String>) {
    let mut boosts: BTreeMap<String, f64> = BTreeMap::new();
    let mut signals = Vec::new();
    let add = |boosts: &mut BTreeMap<String, f64>, name: &str, score: f64| {
        *boosts.entry(name.to_owned()).or_default() += score;
    };
    for path in modified_paths(repo) {
        signals.push(format!("git:{path}"));
        if path.starts_with("skills/")
            || path.starts_with(".cursor/")
            || path.starts_with("tools/execution/")
        {
            add(&mut boosts, "project-machineroom", 4.0);
        }
        if path.starts_with("runtime/") || path == "Cargo.lock" {
            add(&mut boosts, "role-linux", 3.0);
            add(&mut boosts, "project-machineroom", 2.0);
        }
        if path.starts_with(".github/workflows/") || path.starts_with("release") {
            add(&mut boosts, "project-status", 3.0);
        }
        if path.starts_with("docs/") {
            add(&mut boosts, "project-architecture", 2.0);
        }
        if path.starts_with("tests/") || path.contains("/tests/") || path.contains("_test.") {
            add(&mut boosts, "plan-testing", 3.0);
        }
        if path.starts_with("web/") {
            add(&mut boosts, "web-compliance", 2.0);
        }
    }
    if repo.join(".machineroom/project.yaml").is_file()
        || repo.join("config/project.yaml").is_file()
    {
        signals.push("state:project.yaml".into());
        if repo.join(".machineroom/status.yaml").is_file() {
            add(&mut boosts, "project-status", 1.0);
        }
    }
    if let Some(phase) = phase(repo) {
        signals.push(format!("phase:{phase}"));
        match phase.as_str() {
            "DEFINE" => add(&mut boosts, "plan-specification", 3.0),
            "VALIDATE" => add(&mut boosts, "plan-testing", 3.0),
            "INTEGRATE" | "STATUS" => add(&mut boosts, "project-status", 3.0),
            _ => {}
        }
    }
    if repo.join("specs").is_dir() || repo.join("tasks").is_dir() {
        signals.push("state:specs-or-tasks".into());
        add(&mut boosts, "plan-specification", 1.0);
    }
    (boosts, signals)
}

pub fn route(text: &str, options: &Options) -> Result<Value> {
    let repo = options.repo.canonicalize()?;
    let catalog = match &options.catalog {
        Some(path) => path.canonicalize()?,
        None => repo.clone(),
    };
    let index = crate::catalog::index(&catalog)?;
    let intent = triggers(&catalog);
    let query = query_tokens(text);
    let mut results = Vec::new();
    let mut matched: BTreeMap<String, f64> = BTreeMap::new();
    for skill in index["skills"].as_array().into_iter().flatten() {
        let name = skill["name"].as_str().unwrap_or_default().to_owned();
        let description = skill["description"].as_str().unwrap_or_default();
        let empty = Vec::new();
        let skill_triggers = skill["triggers"]
            .as_array()
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_else(|| intent.get(&name).cloned().unwrap_or(empty.clone()));
        let keywords: Vec<String> = skill["keywords"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(normalized)
            .collect();
        let score = lexical(description, &skill_triggers, &keywords, &query);
        if score > 0.0 {
            matched.insert(name.clone(), score);
        }
        results.push((name, description.to_owned(), score));
    }
    let (boosts, signals) = if options.context {
        context_boosts(&repo)
    } else {
        (BTreeMap::new(), Vec::new())
    };
    let mut rows = Vec::new();
    for (name, description, lexical_score) in results {
        let negative = negative_targets(&description)
            .iter()
            .any(|target| matched.contains_key(target));
        let penalty = if negative { 3.0 } else { 0.0 };
        let context = boosts.get(&name).copied().unwrap_or(0.0);
        let score = (lexical_score - penalty) + context;
        if score <= 0.0 {
            continue;
        }
        let kind = if context > 0.0 && lexical_score > 0.0 {
            "lexical+context"
        } else if context > 0.0 {
            "context"
        } else {
            "lexical"
        };
        rows.push(json!({
            "name": name,
            "score": (score * 100.0).round() / 100.0,
            "score_kind": kind,
            "entry": format!("skills/{name}/SKILL.md")
        }));
    }
    rows.sort_by(|left, right| {
        right["score"]
            .as_f64()
            .partial_cmp(&left["score"].as_f64())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left["name"].as_str().cmp(&right["name"].as_str()))
    });
    rows.truncate(options.top.max(1));
    if let Some(routine) = routine(text)
        && let Some(skill) = routine_skill(routine)
    {
        rows.insert(
            0,
            json!({
                "name": skill, "score": 1.0, "score_kind": "routine",
                "entry": format!("skills/{skill}/SKILL.md")
            }),
        );
        rows.truncate(options.top.max(1));
    }
    let outcome = if rows.is_empty() {
        "out_of_scope"
    } else {
        "pass"
    };
    Ok(json!({
        "outcome": outcome,
        "abstain": rows.is_empty(),
        "reason": if rows.is_empty() { "no lexical or contextual signal" } else { "" },
        "score_kind": "lexical_not_probabilistic",
        "results": rows,
        "signals": signals
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }

    fn first(text: &str, context: bool) -> Value {
        let report = route(
            text,
            &Options {
                repo: root(),
                catalog: None,
                context,
                top: 5,
            },
        )
        .unwrap();
        report["results"]
            .as_array()
            .and_then(|rows| rows.first())
            .cloned()
            .unwrap_or(Value::Null)
    }

    #[test]
    fn routes_spanish_maintenance_request() {
        let top = first("limpia mi sistema Arch y revisa paquetes huérfanos", false);
        assert_eq!(top["name"], "local-maintenance", "{top}");
    }

    #[test]
    fn routes_host_hardening_to_security() {
        let top = first("hardening del host y revisión de auditd", false);
        assert_eq!(top["name"], "local-security", "{top}");
    }

    #[test]
    fn routes_repository_audit_routine() {
        let top = first("audita el repositorio", false);
        assert_eq!(top["name"], "project-status", "{top}");
        assert_eq!(top["score_kind"], "routine");
    }

    #[test]
    fn trigger_needs_the_whole_phrase() {
        assert!(contains_phrase(
            "hay inyeccion sql esta consulta",
            "inyeccion sql"
        ));
        assert!(!contains_phrase(
            "hay inyeccion sql esta consulta",
            "estado"
        ));
        assert!(!contains_phrase("esta consulta", ""));
        let query = query_tokens("hay inyección SQL en esta consulta");
        assert_eq!(boost_score(&query, &["estado del repo".into()], &[]), 0.0);
        assert_eq!(boost_score(&query, &["inyección sql".into()], &[]), 5.0);
    }

    #[test]
    fn routes_spanish_requests_across_the_catalog() {
        for (text, expected) in [
            ("hay inyección sql en esta consulta", "web-owasp"),
            ("mejora el INP de la home", "web-performance"),
            ("revisa la configuración de sshd", "local-security"),
            (
                "dibuja el mapa de módulos y detecta acoplamiento",
                "project-architecture",
            ),
            ("genera un paquete flatpak de la app", "role-linux"),
            (
                "¿está terminado el proyecto según el DoD?",
                "project-definition-of-done",
            ),
            (
                "sigue en modo autónomo hasta cerrar el plan",
                "plan-agentic-loop",
            ),
            (
                "audita los tokens de diseño y la tipografía",
                "web-design-system-audit",
            ),
        ] {
            let top = first(text, false);
            assert_eq!(top["name"], expected, "{text}: {top}");
        }
    }

    #[test]
    fn abstains_outside_the_catalog() {
        let report = route(
            "previsión meteorológica para mañana",
            &Options {
                repo: root(),
                catalog: None,
                context: false,
                top: 3,
            },
        )
        .unwrap();
        assert_eq!(report["outcome"], "out_of_scope", "{report}");
        assert_eq!(report["abstain"], true);
    }

    #[test]
    fn phase_is_read_from_every_form_the_status_file_takes() {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join(".machineroom");
        std::fs::create_dir(&state).unwrap();
        let template =
            std::fs::read_to_string(root().join("templates/harness/status.yaml")).unwrap();
        // The native writer persists JSON, a YAML subset.
        for text in [
            template.as_str(),
            "phase: DEFINE\n",
            "phase: 'DEFINE'\n",
            "{\n  \"advance\": 1,\n  \"phase\": \"DEFINE\"\n}\n",
        ] {
            std::fs::write(state.join("status.yaml"), text).unwrap();
            assert_eq!(phase(temp.path()).as_deref(), Some("DEFINE"), "{text}");
        }
        std::fs::write(state.join("status.yaml"), "a: [").unwrap();
        assert_eq!(phase(temp.path()), None);
    }

    #[test]
    fn each_phase_boosts_its_skill() {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join(".machineroom");
        std::fs::create_dir(&state).unwrap();
        std::fs::write(state.join("project.yaml"), "name: demo\n").unwrap();
        for (phase, skill, boost) in [
            ("DEFINE", "plan-specification", 3.0),
            ("VALIDATE", "plan-testing", 3.0),
            ("INTEGRATE", "project-status", 4.0),
            ("IMPLEMENT", "project-status", 1.0),
        ] {
            std::fs::write(state.join("status.yaml"), format!("phase: {phase}\n")).unwrap();
            let (boosts, signals) = context_boosts(temp.path());
            assert_eq!(boosts.get(skill), Some(&boost), "{phase}");
            assert!(signals.contains(&format!("phase:{phase}")));
        }
    }

    #[test]
    fn changed_files_boost_their_skill_even_with_unusual_names() {
        let temp = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@local"])
                .args(args)
                .current_dir(temp.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        assert!(modified_paths(temp.path()).is_empty());
        git(&["init", "-q"]);
        std::fs::write(temp.path().join("old.txt"), "contenido\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "base"]);
        for name in [
            "docs/guía nueva.md",
            "web/a.ts",
            "tests/a.py",
            "runtime/x.rs",
            "skills/a",
        ] {
            let path = temp.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        std::fs::create_dir_all(temp.path().join(".github/workflows")).unwrap();
        git(&["mv", "old.txt", ".github/workflows/ci.yml"]);
        git(&["add", "."]);
        std::fs::create_dir(temp.path().join("tasks")).unwrap();
        let (boosts, signals) = context_boosts(temp.path());
        assert!(
            signals.contains(&"git:docs/guía nueva.md".to_owned()),
            "{signals:?}"
        );
        assert!(
            signals.contains(&"git:.github/workflows/ci.yml".to_owned()),
            "{signals:?}"
        );
        assert!(
            !signals.iter().any(|signal| signal.contains("old.txt")),
            "{signals:?}"
        );
        for (skill, score) in [
            ("project-architecture", 2.0),
            ("web-compliance", 2.0),
            ("plan-testing", 3.0),
            ("role-linux", 3.0),
            ("project-machineroom", 6.0),
            ("project-status", 3.0),
            ("plan-specification", 1.0),
        ] {
            assert_eq!(boosts.get(skill), Some(&score), "{skill}: {boosts:?}");
        }
    }
}
