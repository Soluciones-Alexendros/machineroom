//! Execute an explicit saved plan on the native route, without the Python executor.
//!
//! The reviewed `preparar` plan keeps its stricter reconstruction path in
//! [`super::execute`]; this module covers explicit multi-task plans whose tasks only
//! use operations and verifications that the native core can execute and prove.
use super::{
    CANCELLED, PLAN_CHANGED, Signals, blocked, canonical, git_head, now, run_id, sha, state,
};
use crate::plan_worker::{
    evidence,
    receipts::{self, RunBinding},
    transitions, worktrees,
};
use crate::{Result, native_adapter, registered};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const PHASES: [&str; 6] = [
    "DEFINE",
    "SCHEMAS",
    "IMPLEMENT",
    "VALIDATE",
    "INTEGRATE",
    "STATUS",
];

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| format!("plan task missing or invalid {key}").into())
}

fn strings(value: &Value, key: &str) -> Result<Vec<String>> {
    let mut result = Vec::new();
    for item in value[key]
        .as_array()
        .ok_or_else(|| format!("plan task missing or invalid {key}"))?
    {
        result.push(
            item.as_str()
                .ok_or_else(|| format!("plan task has a non-string {key} entry"))?
                .to_owned(),
        );
    }
    Ok(result)
}

fn slug(value: &str) -> bool {
    !value.is_empty()
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn scoped(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".." | ".git"))
}

fn hex40(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn hex64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

struct Plan {
    repo: PathBuf,
    harness: String,
    document: Value,
    id: String,
    base: String,
    digest: String,
    tasks: Vec<Value>,
}

struct Workspace {
    root: PathBuf,
    staging: PathBuf,
}

impl Plan {
    fn load(plan: &Value) -> Result<Self> {
        let repo = Path::new(plan["repo"].as_str().ok_or(PLAN_CHANGED)?);
        if !repo.is_absolute() {
            return Err(PLAN_CHANGED.into());
        }
        let harness = plan["harness"].as_str().ok_or(PLAN_CHANGED)?.to_owned();
        let document = plan["tasks"].clone();
        if document["schema_version"] != 1 {
            return Err("unsupported saved plan schema_version".into());
        }
        let id = document["plan_id"]
            .as_str()
            .filter(|id| slug(id))
            .ok_or("invalid plan_id")?
            .to_owned();
        let base = document["base_revision"]
            .as_str()
            .filter(|revision| hex40(revision))
            .ok_or("invalid plan base_revision")?
            .to_owned();
        let tasks = document["tasks"]
            .as_array()
            .filter(|tasks| !tasks.is_empty())
            .ok_or("a saved plan needs at least one task")?
            .clone();
        let mut ids = BTreeSet::new();
        for task in &tasks {
            let task_id = text(task, "id")?;
            if !slug(task_id) {
                return Err(format!("invalid task id: {task_id:?}").into());
            }
            if !ids.insert(task_id.to_owned()) {
                return Err(format!("duplicate task id: {task_id}").into());
            }
            let phase = text(task, "phase")?;
            if !PHASES.contains(&phase) {
                return Err(format!("invalid task phase: {phase}").into());
            }
            let operation = text(task, "operation")?;
            if operation.is_empty()
                || !operation
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                return Err(format!("invalid task operation: {operation:?}").into());
            }
            for key in ["read_scope", "write_scope"] {
                for path in strings(task, key)? {
                    if !scoped(&path) {
                        return Err(format!("task {task_id}: invalid {key} path: {path:?}").into());
                    }
                }
            }
            if strings(task, "verification")?.is_empty() {
                return Err(format!("task {task_id}: verification list is empty").into());
            }
            if !matches!(text(task, "on_failure")?, "stop" | "continue-independent") {
                return Err(format!("task {task_id}: invalid on_failure policy").into());
            }
        }
        for task in &tasks {
            for dep in strings(task, "depends_on")? {
                if !ids.contains(&dep) {
                    return Err(format!("{}: unknown dependency: {dep}", text(task, "id")?).into());
                }
            }
        }
        let digest = sha(&serde_json::to_vec(&canonical(&document))?);
        match plan.get("plan_digest") {
            None | Some(Value::Null) => {}
            Some(Value::String(expected)) if hex64(expected) && expected == &digest => {}
            Some(_) => return Err(PLAN_CHANGED.into()),
        }
        let plan = Self {
            repo: repo.canonicalize()?,
            harness,
            document,
            id,
            base,
            digest,
            tasks,
        };
        if git_head(&plan.repo)? != plan.base {
            return Err(PLAN_CHANGED.into());
        }
        plan.waves()?;
        Ok(plan)
    }

    fn filename(&self) -> String {
        format!("{}.md", self.id)
    }

    fn task(&self, id: &str) -> Result<&Value> {
        self.tasks
            .iter()
            .find(|task| task["id"] == id)
            .ok_or_else(|| format!("unknown task: {id}").into())
    }

    fn binding<'a>(&'a self, task: &'a Value) -> RunBinding<'a> {
        RunBinding {
            repo: &self.repo,
            task,
            base_revision: &self.base,
            plan_id: &self.id,
            plan_digest: &self.digest,
        }
    }

    fn waves(&self) -> Result<Vec<Vec<String>>> {
        let mut pending: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for task in &self.tasks {
            let id = text(task, "id")?.to_owned();
            pending.insert(id, strings(task, "depends_on")?.into_iter().collect());
        }
        let mut done = BTreeSet::new();
        let mut waves = Vec::new();
        while !pending.is_empty() {
            let ready: Vec<String> = pending
                .iter()
                .filter(|(_, dependencies)| dependencies.is_subset(&done))
                .map(|(id, _)| id.clone())
                .collect();
            if ready.is_empty() {
                return Err("dependency cycle in active plan".into());
            }
            for id in &ready {
                pending.remove(id);
                done.insert(id.clone());
            }
            waves.push(ready);
        }
        Ok(waves)
    }

    fn recheck(&self, store: &state::Store) -> Result<()> {
        store.verify_plan(&self.filename(), &self.document)?;
        if git_head(&self.repo)? != self.base {
            return Err(PLAN_CHANGED.into());
        }
        Ok(())
    }

    fn transition(&self, status: Value, task: &Value, action: &str, detail: &str) -> Result<Value> {
        transitions::transition(&json!({
            "status": status, "plan_digest": self.digest, "task": task,
            "state": action, "detail": detail, "updated_at": now()?
        }))
    }

    fn activate(&self, status: Value) -> Result<Value> {
        self.recheck_status()?;
        let mut status = transitions::activate(&json!({
            "status": status,
            "plan": {
                "plan_id": self.id, "path": format!(".machineroom/plans/{}", self.filename()),
                "base_revision": self.base, "digest": self.digest
            },
            "tasks": self.tasks, "updated_at": now()?
        }))?;
        for task in &self.tasks {
            let id = text(task, "id")?;
            if matches!(
                status["tasks"][id]["state"].as_str(),
                Some("running" | "awaiting_agent" | "awaiting_approval")
            ) {
                status = self.transition(
                    status,
                    task,
                    "blocked",
                    "interrupted run; reconcile before retry",
                )?;
            }
        }
        Ok(status)
    }

    fn recheck_status(&self) -> Result<()> {
        if git_head(&self.repo)? != self.base {
            return Err(PLAN_CHANGED.into());
        }
        Ok(())
    }
}

fn stop(detail: &str) -> Result<Option<u8>> {
    blocked(detail).map(Some)
}

fn preflight(plan: &Plan) -> Result<Option<u8>> {
    if plan.harness != "grok-build" {
        return stop(&format!(
            "adaptador de orquestación no disponible para {}",
            plan.harness
        ));
    }
    if native_adapter::resolve().is_none() {
        return stop("binario de grok-build no disponible");
    }
    for task in &plan.tasks {
        let id = text(task, "id")?;
        let operation = text(task, "operation")?;
        let (_, spec) = match evidence::resolve_operation(operation) {
            Ok(spec) => spec,
            Err(_) => {
                return stop(&format!(
                    "la operación {operation} de la tarea {id} no está registrada en el catálogo nativo"
                ));
            }
        };
        let effect = spec["effect"].as_str().unwrap_or_default();
        if !matches!(effect, "read" | "write-workspace") {
            return stop(&format!(
                "la operación {operation} ({effect}) no se ejecuta en la ruta nativa de planes"
            ));
        }
        if spec["approval_required"] != false {
            return stop(&format!(
                "la operación {operation} requiere aprobación del operador; no está disponible en la ruta nativa de planes"
            ));
        }
        if spec["snapshot_required"] == true {
            return stop(&format!(
                "la operación {operation} exige snapshot del host; no está disponible en la ruta nativa de planes"
            ));
        }
        let phase = text(task, "phase")?;
        if !spec["completion_phases"]
            .as_array()
            .is_some_and(|phases| phases.iter().any(|entry| entry == phase))
        {
            return stop(&format!(
                "la operación {operation} no puede completar la fase {phase} en la ruta nativa de planes"
            ));
        }
        if strings(task, "write_scope")?.is_empty() {
            return stop(&format!(
                "la tarea {id} no declara write_scope; las tareas de solo lectura no tienen ruta nativa"
            ));
        }
        let mut proved = BTreeSet::new();
        for identifier in strings(task, "verification")? {
            if !receipts::supported_verification(&identifier) {
                return stop(&format!(
                    "la verificación {identifier} de la tarea {id} requiere el ejecutor Python, retirado en 11.0.0"
                ));
            }
            let proves: &[&str] = match identifier.as_str() {
                "proposal-review" => &["spec_deliverable"],
                _ => &["staged_paths"],
            };
            proved.extend(proves.iter().copied());
        }
        for required in spec["required_verifications"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !proved.contains(required) {
                return stop(&format!(
                    "la verificación requerida {required} de la operación {operation} no está disponible en la ruta nativa"
                ));
            }
        }
    }
    Ok(None)
}

fn create_worktree(plan: &Plan, workspace: &Workspace, name: &str) -> Result<PathBuf> {
    worktrees::worktree(
        &json!({
            "repo": plan.repo, "temp_root": workspace.root,
            "name": name, "base_revision": plan.base
        }),
        true,
    )?;
    Ok(workspace.root.join(name))
}

fn remove_worktree(plan: &Plan, workspace: &Workspace, name: &str) -> Result<()> {
    worktrees::worktree(
        &json!({"repo": plan.repo, "temp_root": workspace.root, "name": name}),
        false,
    )
    .map(|_| ())
}

fn replay(
    plan: &Plan,
    workspace: &Workspace,
    name: &str,
    seal_task: &str,
    accepted: &[Value],
) -> Result<()> {
    if accepted.is_empty() {
        return Ok(());
    }
    worktrees::replay_accepted(&json!({
        "temp_root": workspace.root, "name": name, "base_revision": plan.base,
        "accepted": accepted, "seal_task": seal_task
    }))
    .map(|_| ())
}

fn write_integrated(
    plan: &Plan,
    workspace_run: &str,
    accepted: &[Value],
    staging: &Path,
) -> Result<()> {
    let mut files: Vec<Value> = Vec::new();
    let mut sha256 = serde_json::Map::new();
    let mut order = Vec::new();
    for item in accepted {
        order.push(item["manifest"]["task_id"].clone());
        for file in item["manifest"]["files"].as_array().into_iter().flatten() {
            if !files.contains(file) {
                files.push(file.clone());
            }
        }
        for (key, value) in item["manifest"]["sha256"].as_object().into_iter().flatten() {
            sha256.insert(key.clone(), value.clone());
        }
    }
    receipts::write_integrated(
        &plan.repo,
        workspace_run,
        &json!({
            "schema_version": 1,
            "run_id": workspace_run, "base_revision": plan.base, "order": order,
            "files": files, "sha256": sha256, "staging_digest": receipts::staging_digest(staging)?
        }),
    )
}

#[allow(clippy::too_many_arguments)]
fn run_task(
    plan: &Plan,
    store: &state::Store,
    binary: &Path,
    workspace: &Workspace,
    task: &Value,
    accepted: &mut Vec<Value>,
    workspace_run: &str,
) -> Result<Value> {
    let id = text(task, "id")?;
    store.update(|status| plan.transition(status, task, "running", ""))?;
    let writer_name = format!("{id}-writer");
    let writer = create_worktree(plan, workspace, &writer_name)?;
    let result = execute_task(
        plan,
        store,
        binary,
        workspace,
        task,
        &writer,
        &writer_name,
        accepted,
        workspace_run,
    );
    remove_worktree(plan, workspace, &writer_name)?;
    result
}

#[allow(clippy::too_many_arguments)]
fn execute_task(
    plan: &Plan,
    store: &state::Store,
    binary: &Path,
    workspace: &Workspace,
    task: &Value,
    writer: &Path,
    writer_name: &str,
    accepted: &mut Vec<Value>,
    workspace_run: &str,
) -> Result<Value> {
    let id = text(task, "id")?;
    let operation_run = run_id()?;
    let input = receipts::input_digest(&plan.repo)?;
    let prepared = replay(plan, workspace, writer_name, id, accepted);
    let operation = match prepared {
        Ok(()) => {
            native_adapter::execute(binary, writer, task, &plan.id, &operation_run, &CANCELLED)
        }
        Err(error) => {
            let detail = format!("worktree preparation failed: {error}");
            store.update(|status| plan.transition(status, task, "failed", &detail))?;
            return Ok(json!({"task_id": id, "outcome": "failed", "run_id": "", "detail": detail}));
        }
    };
    let operation = match operation {
        Ok(operation) => operation,
        Err(error) => {
            let detail = format!("adapter execution failed: {error}");
            store.update(|status| plan.transition(status, task, "failed", &detail))?;
            return Ok(json!({"task_id": id, "outcome": "failed", "run_id": "", "detail": detail}));
        }
    };
    if operation.outcome != "succeeded" || CANCELLED.load(Ordering::Relaxed) {
        let state = if operation.outcome == "blocked" {
            "blocked"
        } else if operation.outcome == "cancelled" || CANCELLED.load(Ordering::Relaxed) {
            "cancelled"
        } else {
            "failed"
        };
        let detail = operation.detail.clone();
        store.update(|status| plan.transition(status, task, state, &detail))?;
        return Ok(json!({"task_id": id, "outcome": state, "run_id": "", "detail": detail}));
    }

    let candidate_name = format!("{id}.candidate");
    let candidate = create_worktree(plan, workspace, &candidate_name)?;
    let integrated = (|| {
        replay(plan, workspace, &candidate_name, id, accepted)?;
        store.update(|status| {
            plan.recheck(store)?;
            if status["tasks"][id]["state"] != "running" || status["plan_digest"] != plan.digest {
                return Err("task is no longer bound to the reviewed plan".into());
            }
            let timestamp = now()?;
            let binding = plan.binding(task);
            let integration = receipts::integrate_task(
                &binding,
                writer,
                &candidate,
                &workspace.root,
                &operation_run,
                workspace_run,
                &timestamp,
                &operation,
                &input,
            )?;
            // A rejected completion must not leave the patch in staging or in `accepted`.
            let completed = transitions::complete(&json!({
                "status": status, "task_id": id, "run_id": operation_run,
                "plan_id": plan.id, "plan_digest": plan.digest,
                "output_digest": integration.receipt["output_digest"],
                "skill": integration.receipt["skill"],
                "tasks": plan.document["tasks"], "updated_at": timestamp
            }))?;
            receipts::integrate_staging(
                &workspace.staging,
                &integration.patch,
                &integration.manifest,
                &plan.base,
            )?;
            accepted.push(json!({
                "patch": integration.patch, "manifest": integration.manifest
            }));
            write_integrated(plan, workspace_run, accepted, &workspace.staging)?;
            Ok(completed)
        })
    })();
    let cleanup = remove_worktree(plan, workspace, &candidate_name);
    let result = match integrated {
        Ok(_) => Ok(json!({
            "task_id": id, "outcome": "succeeded",
            "run_id": operation_run, "detail": operation.detail
        })),
        Err(error) => {
            let detail = format!("worktree integration failed: {error}");
            eprintln!("{detail}");
            store.update(|status| plan.transition(status, task, "failed", &detail))?;
            Ok(json!({"task_id": id, "outcome": "failed", "run_id": "", "detail": detail}))
        }
    };
    cleanup?;
    result
}

/// Run every admissible task in dependency order; the caller owns the staging worktree.
fn run_waves(
    plan: &Plan,
    store: &state::Store,
    binary: &Path,
    workspace: &Workspace,
    workspace_run: &str,
) -> Result<Vec<Value>> {
    let mut accepted = Vec::new();
    let mut results = Vec::new();
    'waves: for wave in plan.waves()? {
        for id in &wave {
            if CANCELLED.load(Ordering::Relaxed) {
                break 'waves;
            }
            let current = store.load()?;
            let task = plan.task(id)?;
            match current["tasks"][id.as_str()]["state"].as_str() {
                Some("succeeded") => {
                    let binding = plan.binding(task);
                    let (patch, manifest) = receipts::resume_task(&binding, &current)?;
                    receipts::integrate_staging(&workspace.staging, &patch, &manifest, &plan.base)?;
                    accepted.push(json!({"patch": patch, "manifest": manifest}));
                    write_integrated(plan, workspace_run, &accepted, &workspace.staging)?;
                    results.push(json!({
                        "task_id": id, "outcome": "succeeded",
                        "run_id": current["tasks"][id.as_str()]["run_id"],
                        "detail": "resumed receipt-bound evidence"
                    }));
                }
                Some("pending" | "ready") => {
                    if let Some(dependency) = strings(task, "depends_on")?
                        .into_iter()
                        .find(|dep| current["tasks"][dep.as_str()]["state"] != "succeeded")
                    {
                        results.push(json!({
                            "task_id": id, "outcome": "blocked", "run_id": "",
                            "detail": format!("dependency not succeeded: {dependency}")
                        }));
                        continue;
                    }
                    let result = run_task(
                        plan,
                        store,
                        binary,
                        workspace,
                        task,
                        &mut accepted,
                        workspace_run,
                    )?;
                    let outcome = result["outcome"].as_str().unwrap_or("failed").to_owned();
                    let halt = outcome != "succeeded" && task["on_failure"] == "stop";
                    results.push(result);
                    if halt {
                        break 'waves;
                    }
                }
                Some("failed" | "cancelled" | "blocked") => {
                    results.push(json!({
                        "task_id": id, "outcome": current["tasks"][id.as_str()]["state"],
                        "run_id": current["tasks"][id.as_str()]["run_id"],
                        "detail": current["tasks"][id.as_str()]["detail"]
                    }));
                    if task["on_failure"] == "stop" {
                        break 'waves;
                    }
                }
                _ => return Err("invalid saved task state".into()),
            }
        }
    }
    Ok(results)
}

pub(crate) fn execute(plan: &Value) -> Result<u8> {
    if plan["tasks"].is_null() || !plan["tasks"].is_object() {
        return blocked(&format!(
            "la rutina {} no tiene ejecutor nativo; el ejecutor Python se retiró en 11.0.0 (ADR-0025)",
            plan["routine"].as_str().unwrap_or("desconocida")
        ));
    }
    let plan = Plan::load(plan)?;
    if let Some(code) = preflight(&plan)? {
        return Ok(code);
    }
    let Some(binary) = native_adapter::resolve() else {
        return blocked("binario de grok-build no disponible");
    };
    if !state::ready(&plan.repo)? {
        let result = registered::run_init(&plan.repo)?;
        if result["outcome"] != "succeeded" {
            return blocked(
                result["detail"]
                    .as_str()
                    .unwrap_or("no se pudo inicializar el estado con el sandbox"),
            );
        }
    }

    let store = state::Store::open(&plan.repo)?;
    let Some(_run_lock) = store.run_lock()? else {
        return blocked("ya hay una ejecución del plan en este proyecto");
    };
    let _signals = Signals::watch()?;
    store.ensure_plan(&plan.filename(), &plan.document)?;
    store.update(|status| plan.activate(status))?;

    let workspace_run = run_id()?;
    let temp = tempfile::Builder::new()
        .prefix("machineroom-orchestration-")
        .tempdir()?;
    let root = temp.path().canonicalize()?;
    let workspace = Workspace {
        root: root.clone(),
        staging: root.join("staging"),
    };
    create_worktree(&plan, &workspace, "staging")?;
    let results = run_waves(&plan, &store, &binary, &workspace, &workspace_run);
    let cleanup = remove_worktree(&plan, &workspace, "staging");
    let results = results?;
    cleanup?;

    let final_status = store.load()?;
    let states: Vec<&str> = plan
        .tasks
        .iter()
        .map(|task| {
            final_status["tasks"][text(task, "id").unwrap_or_default()]["state"]
                .as_str()
                .unwrap_or("blocked")
        })
        .collect();
    let outcome = if states.contains(&"failed") {
        "failed"
    } else if CANCELLED.load(Ordering::Relaxed) || states.contains(&"cancelled") {
        "cancelled"
    } else if states.iter().all(|state| *state == "succeeded") {
        "pass"
    } else {
        "blocked"
    };
    println!("{}", json!({"outcome": outcome, "results": results}));
    Ok(match outcome {
        "pass" => 0,
        "blocked" => 3,
        _ => 1,
    })
}
