//! Run the deterministic operator proposal plan without the legacy interpreter.
use crate::plan_worker::{
    receipts::{self, RunBinding},
    transitions, worktrees,
};
use crate::{Result, native_adapter, registered};
use caseless::Caseless;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

mod exec;
mod state;

const TASK: &str = "preparar-cambio";
const SKILL: &str = "plan-specification";
const PLAN_CHANGED: &str = "el plan guardado o la revisión Git ha cambiado. Genera un plan nuevo.";
const HARNESSES: [&str; 3] = ["grok-build", "codex", "opencode"];
static CANCELLED: AtomicBool = AtomicBool::new(false);

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn canonical(value: &Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.iter().map(canonical).collect()),
        Value::Object(mapping) => {
            let sorted: BTreeMap<_, _> = mapping.iter().collect();
            Value::Object(
                sorted
                    .into_iter()
                    .map(|(key, value)| (key.clone(), canonical(value)))
                    .collect(),
            )
        }
        value => value.clone(),
    }
}

fn normalized_words(text: &str) -> String {
    text.chars()
        .default_case_fold()
        .nfkd()
        .filter(|&ch| canonical_combining_class(ch) == 0)
        .collect()
}

fn reviewed_intent(text: &str) -> bool {
    let normalized = normalized_words(text);
    let words: BTreeSet<&str> = normalized
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .collect();
    let has = |candidates: &[&str]| candidates.iter().any(|token| words.contains(token));
    let prepare = has(&["prepara", "preparar", "planifica", "planificar"])
        && has(&["cambio", "feature", "funcionalidad", "pruebas", "tests"]);
    let diagnose = has(&[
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
    ]);
    let audit = has(&["audita", "auditar", "auditoria", "revisa", "revisar"])
        && has(&["repositorio", "repo", "proyecto"]);
    prepare && !diagnose && !audit
}

struct Reviewed {
    repo: PathBuf,
    base: String,
    id: String,
    document: Value,
    digest: String,
}

impl Reviewed {
    fn build(intention: &str, harness: &str, repo: &Path) -> Result<(Self, Value)> {
        if !reviewed_intent(intention) || !HARNESSES.contains(&harness) {
            return Err(PLAN_CHANGED.into());
        }
        let repo = repo.canonicalize()?;
        let base = git_head(&repo)?;
        let id = format!(
            "cambio-{}",
            &sha(format!("{base}{intention}").as_bytes())[..16]
        );
        let document = json!({
            "schema_version": 1,
            "plan_id": id,
            "base_revision": base,
            "tasks": [{
                "id": TASK, "phase": "DEFINE", "operation": "specify", "roles": [],
                "depends_on": [], "read_scope": ["README.md"], "write_scope": ["propuesta-de-cambio.md"],
                "artifacts": ["propuesta-de-cambio.md"],
                "acceptance": [intention, "Write a Markdown proposal with a title, ## Alcance and ## Casos de prueba, each with substantive content."],
                "verification": ["proposal-review"], "on_failure": "stop"
            }]
        });
        let expected = json!({
            "version": 1, "intention": intention, "repo": repo,
            "routine": "preparar", "harness": harness,
            "skill": SKILL, "operation": "specify", "effect": "write-workspace",
            "approval_required": false,
            "acceptance": "Preparar una especificación con alcance y casos de prueba verificables.",
            "execution": "orchestrator", "tasks": document,
            "effects": ["Crear estado y evidencias en .machineroom/", "Preparar un parche en un árbol de trabajo aislado"]
        });
        let digest = sha(&serde_json::to_vec(&canonical(&document))?);
        Ok((
            Self {
                repo,
                base,
                id,
                document,
                digest,
            },
            expected,
        ))
    }

    fn load(plan: &Value) -> Result<Self> {
        let intention = plan["intention"].as_str().ok_or(PLAN_CHANGED)?;
        let harness = plan["harness"].as_str().ok_or(PLAN_CHANGED)?;
        let repo = Path::new(plan["repo"].as_str().ok_or(PLAN_CHANGED)?);
        let (review, expected) = Self::build(intention, harness, repo)?;
        if canonical(plan) != canonical(&expected) {
            return Err(PLAN_CHANGED.into());
        }
        Ok(review)
    }

    fn task(&self) -> &Value {
        &self.document["tasks"][0]
    }

    fn binding(&self) -> RunBinding<'_> {
        RunBinding {
            repo: &self.repo,
            task: self.task(),
            base_revision: &self.base,
            plan_id: &self.id,
            plan_digest: &self.digest,
        }
    }

    fn filename(&self) -> String {
        format!("{}.md", self.id)
    }

    fn recheck(&self, store: &state::Store) -> Result<()> {
        store.verify_plan(&self.filename(), &self.document)?;
        if git_head(&self.repo)? != self.base {
            return Err(PLAN_CHANGED.into());
        }
        Ok(())
    }

    fn transition(&self, status: Value, action: &str, detail: &str) -> Result<Value> {
        transitions::transition(&json!({
            "status": status, "plan_digest": self.digest, "task": self.task(),
            "state": action, "detail": detail, "updated_at": now()?
        }))
    }
}

pub(crate) fn generate(
    intention: &str,
    harness: Option<&str>,
    repo: &Path,
    out: Option<&Path>,
) -> Result<u8> {
    if !reviewed_intent(intention) {
        return blocked("mr plan requiere una intención inequívoca de preparar un cambio");
    }
    let normalized = normalized_words(intention);
    let mentioned: BTreeSet<_> = normalized
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| matches!(*word, "codex" | "opencode"))
        .collect();
    if harness.is_none() && mentioned.len() > 1 {
        return blocked("Aclara el agente con --harness.");
    }
    let harness = harness
        .or_else(|| mentioned.first().copied())
        .unwrap_or("grok-build");
    if !HARNESSES.contains(&harness) {
        return blocked(&format!(
            "agente no admitido: {harness}. Usa uno de: {}",
            HARNESSES.join(", ")
        ));
    }
    let (_, plan) = Reviewed::build(intention, harness, repo)?;
    let content = serde_json::to_string_pretty(&plan)?;
    if let Some(out) = out {
        let parent = out
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        writeln!(file, "{content}")?;
        file.as_file().sync_all()?;
        file.persist_noclobber(out)?;
        File::open(parent)?.sync_all()?;
    }
    println!("{content}");
    Ok(0)
}

fn git_head(repo: &Path) -> Result<String> {
    let output = worktrees::git(repo)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()?;
    if !output.status.success() {
        return Err("cannot resolve the reviewed Git HEAD".into());
    }
    let head = String::from_utf8(output.stdout)?.trim_end().to_owned();
    if head.len() != 40
        || !head
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("unsupported Git object format for reviewed plan".into());
    }
    Ok(head)
}

fn now() -> Result<String> {
    let raw = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?;
    let mut time = std::mem::MaybeUninit::<libc::tm>::uninit();
    if unsafe { libc::gmtime_r(&raw, time.as_mut_ptr()) }.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let time = unsafe { time.assume_init() };
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        time.tm_year + 1900,
        time.tm_mon + 1,
        time.tm_mday,
        time.tm_hour,
        time.tm_min,
        time.tm_sec
    ))
}

fn run_id() -> Result<String> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    bytes[6] = (bytes[6] & 15) | 64;
    bytes[8] = (bytes[8] & 63) | 128;
    let text = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..]
    ))
}

extern "C" fn cancel(_: libc::c_int) {
    CANCELLED.store(true, Ordering::Relaxed);
}

struct Signals {
    previous: [(libc::c_int, libc::sigaction); 2],
}

impl Signals {
    fn watch() -> Result<Self> {
        CANCELLED.store(false, Ordering::Relaxed);
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = cancel as *const () as usize;
        unsafe { libc::sigemptyset(&mut action.sa_mask) };
        let mut previous: [(libc::c_int, libc::sigaction); 2] = unsafe { std::mem::zeroed() };
        for (index, signal) in [libc::SIGINT, libc::SIGTERM].into_iter().enumerate() {
            if unsafe { libc::sigaction(signal, &action, &mut previous[index].1) } != 0 {
                let error = io::Error::last_os_error();
                for (signal, action) in &previous[..index] {
                    unsafe { libc::sigaction(*signal, action, std::ptr::null_mut()) };
                }
                return Err(error.into());
            }
            previous[index].0 = signal;
        }
        Ok(Self { previous })
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        for (signal, action) in &self.previous {
            unsafe { libc::sigaction(*signal, action, std::ptr::null_mut()) };
        }
    }
}

fn summary(outcome: &str, result: Option<Value>, code: u8) -> Result<u8> {
    println!(
        "{}",
        json!({"outcome": outcome, "results": result.into_iter().collect::<Vec<_>>()})
    );
    Ok(code)
}

fn blocked(detail: &str) -> Result<u8> {
    eprintln!("blocked: {detail}");
    Ok(3)
}

/// Close the active plan so that the project accepts another one.
pub(crate) fn close(repo: &Path, force: bool) -> Result<u8> {
    let repo = repo.canonicalize()?;
    if !state::ready(&repo)? {
        return blocked("no hay ningún plan activo en este proyecto");
    }
    let store = state::Store::open(&repo)?;
    let Some(_run_lock) = store.run_lock()? else {
        return blocked("ya hay una ejecución del plan en este proyecto");
    };
    let current = store.load()?;
    if current["active_plan"]
        .as_object()
        .is_none_or(serde_json::Map::is_empty)
    {
        return blocked("no hay ningún plan activo en este proyecto");
    }
    // Decide under the status lock: another writer may have moved a task meanwhile.
    let mut unfinished = Vec::new();
    let next = store.update(|status| {
        for (id, task) in status["tasks"].as_object().into_iter().flatten() {
            if task["state"] != "succeeded" {
                let state = task["state"].as_str().unwrap_or("desconocido");
                unfinished.push(format!("{id} ({state})"));
            }
        }
        if !force && !unfinished.is_empty() {
            return Ok(status);
        }
        transitions::close(status, &now()?)
    })?;
    if !force && !unfinished.is_empty() {
        return blocked(&format!(
            "el plan tiene tareas sin completar: {}. Usa --force para cerrarlo igualmente.",
            unfinished.join(", ")
        ));
    }
    let closed = next["closed_plans"].as_array().and_then(|all| all.last());
    println!("{}", json!({"outcome": "closed", "plan": closed}));
    Ok(0)
}

pub(crate) fn execute(plan: &Value) -> Result<u8> {
    let reviewed = Reviewed::load(plan)?;
    let harness = plan["harness"].as_str().ok_or(PLAN_CHANGED)?;
    if harness != "grok-build" {
        return blocked(&format!(
            "adaptador de orquestación no disponible para {harness}"
        ));
    }
    let Some(binary) = native_adapter::resolve() else {
        return blocked("binario de grok-build no disponible");
    };
    if !state::ready(&reviewed.repo)? {
        let result = registered::run_init(&reviewed.repo)?;
        if result["outcome"] != "succeeded" {
            return blocked(
                result["detail"]
                    .as_str()
                    .unwrap_or("no se pudo inicializar el estado con el sandbox"),
            );
        }
    }

    let store = state::Store::open(&reviewed.repo)?;
    let Some(_run_lock) = store.run_lock()? else {
        return blocked("ya hay una ejecución del plan en este proyecto");
    };
    let _signals = Signals::watch()?;
    store.ensure_plan(&reviewed.filename(), &reviewed.document)?;
    let state = store.update(|status| {
        reviewed.recheck(&store)?;
        let status = transitions::activate(&json!({
            "status": status,
            "plan": {
                "plan_id": reviewed.id, "path": format!(".machineroom/plans/{}", reviewed.filename()),
                "base_revision": reviewed.base, "digest": reviewed.digest
            },
            "tasks": reviewed.document["tasks"], "updated_at": now()?
        }))?;
        if matches!(status["tasks"][TASK]["state"].as_str(), Some("running" | "awaiting_agent" | "awaiting_approval")) {
            return reviewed.transition(status, "blocked", "interrupted run; reconcile before retry");
        }
        Ok(status)
    })?;
    match state["tasks"][TASK]["state"].as_str() {
        Some("succeeded") => {
            receipts::resume(&reviewed.binding(), &state)?;
            summary("pass", None, 0)
        }
        Some("failed") => summary("failed", None, 1),
        Some("cancelled") => summary("cancelled", None, 1),
        Some("blocked") => summary("blocked", None, 3),
        Some("pending" | "ready") => execute_task(&reviewed, &store, &binary),
        _ => Err("invalid saved task state".into()),
    }
}

pub(crate) fn execute_explicit(plan: &Value) -> Result<u8> {
    exec::execute(plan)
}

fn execute_task(plan: &Reviewed, store: &state::Store, binary: &Path) -> Result<u8> {
    let input = receipts::input_digest(&plan.repo)?;
    let temp = tempfile::Builder::new()
        .prefix("machineroom-orchestration-")
        .tempdir()?;
    let root = temp.path().canonicalize()?;
    let workspace_run = run_id()?;
    let operation_run = run_id()?;
    let name = "preparar-cambio-writer";
    let writer = root.join(name);
    let worktree =
        json!({"repo": plan.repo, "temp_root": root, "name": name, "base_revision": plan.base});
    worktrees::worktree(&worktree, true)?;
    let workspace = Invocation {
        writer: &writer,
        root: &root,
        operation_run: &operation_run,
        workspace_run: &workspace_run,
        input: &input,
    };
    let result = execute_in_worktree(plan, store, binary, &workspace);
    let cleanup = worktrees::worktree(&worktree, false);
    let code = result?;
    cleanup?;
    Ok(code)
}

struct Invocation<'a> {
    writer: &'a Path,
    root: &'a Path,
    operation_run: &'a str,
    workspace_run: &'a str,
    input: &'a str,
}

fn execute_in_worktree(
    plan: &Reviewed,
    store: &state::Store,
    binary: &Path,
    workspace: &Invocation<'_>,
) -> Result<u8> {
    store.update(|status| {
        plan.recheck(store)?;
        plan.transition(status, "running", "")
    })?;
    let operation = native_adapter::execute(
        binary,
        workspace.writer,
        plan.task(),
        &plan.id,
        workspace.workspace_run,
        &CANCELLED,
    );
    let (state, detail) = match operation {
        Ok(operation) if operation.outcome == "succeeded" && !CANCELLED.load(Ordering::Relaxed) => {
            let binding = plan.binding();
            let completed = store.update(|status| {
                plan.recheck(store)?;
                if status["tasks"][TASK]["state"] != "running" || status["plan_digest"] != plan.digest {
                    return Err("task is no longer bound to the reviewed plan".into());
                }
                let timestamp = now()?;
                let proof = receipts::integrate(
                    &binding, workspace.writer, workspace.root, workspace.operation_run,
                    workspace.workspace_run, &timestamp, &operation, workspace.input,
                )?;
                plan.recheck(store)?;
                transitions::complete(&json!({
                    "status": status, "task_id": TASK, "run_id": workspace.operation_run,
                    "plan_id": plan.id, "plan_digest": plan.digest, "output_digest": proof["output_digest"],
                    "skill": SKILL, "tasks": plan.document["tasks"], "updated_at": timestamp
                }))
            });
            match completed {
                Ok(_) => {
                    return summary(
                        "pass",
                        Some(json!({
                            "outcome": "succeeded", "run_id": workspace.operation_run, "detail": operation.detail,
                        })),
                        0,
                    );
                }
                Err(error) => {
                    eprintln!("worktree integration failed: {error}");
                    (
                        "failed",
                        "worktree integration failed; see runner diagnostic".to_owned(),
                    )
                }
            }
        }
        Ok(operation) if operation.outcome == "cancelled" || CANCELLED.load(Ordering::Relaxed) => {
            ("cancelled", operation.detail)
        }
        Ok(operation) if operation.outcome == "blocked" => ("blocked", operation.detail),
        Ok(operation) => ("failed", operation.detail),
        Err(_) => ("failed", "adapter execution failed".to_owned()),
    };
    store.update(|status| plan.transition(status, state, &detail))?;
    summary(
        state,
        Some(json!({"outcome": state, "run_id": "", "detail": detail})),
        if state == "blocked" { 3 } else { 1 },
    )
}
