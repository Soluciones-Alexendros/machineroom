use super::string;
use crate::Result;
use serde_json::{Value, json};

pub(crate) fn activate(request: &Value) -> Result<Value> {
    let mut status = request["status"].clone();
    if status["schema_version"] != 2 || !status["tasks"].is_object() {
        return Err("invalid task status".into());
    }
    let plan = &request["plan"];
    let path = string(plan, "path")?;
    let digest = string(plan, "digest")?;
    let current = &status["active_plan"];
    if !current.is_null() && current.as_object().is_none_or(|value| !value.is_empty()) {
        if current["path"] == path && current["digest"] == digest {
            return Ok(status);
        }
        return Err(
            "another active plan or plan revision exists; close it with `mr plan close`".into(),
        );
    }
    let tasks = request["tasks"].as_array().ok_or("missing plan tasks")?;
    let first = tasks.first().ok_or("missing first plan task")?;
    let mut task_states = serde_json::Map::new();
    for task in tasks {
        let id = string(task, "id")?;
        if !task["depends_on"].is_array() {
            return Err("missing task dependencies".into());
        }
        if task_states
            .insert(
                id.into(),
                json!({"state": "pending", "depends_on": task["depends_on"]}),
            )
            .is_some()
        {
            return Err(format!("duplicate task id: {id}").into());
        }
    }
    status["active_plan"] = json!({
        "plan_id": string(plan, "plan_id")?, "path": path,
        "base_revision": string(plan, "base_revision")?, "digest": digest
    });
    status["plan_digest"] = json!(digest);
    status["tasks"] = Value::Object(task_states);
    status["phase"] = json!(string(first, "phase")?);
    status["state_revision"] = increment(&status["state_revision"])?;
    status["updated_at"] = json!(string(request, "updated_at")?);
    Ok(status)
}

/// Release the active plan. The receipts stay; `closed_plans` keeps its identity and last states.
pub(crate) fn close(mut status: Value, now: &str) -> Result<Value> {
    let mut record = status["active_plan"].take();
    let entry = record
        .as_object_mut()
        .filter(|plan| !plan.is_empty())
        .ok_or("no active plan")?;
    let states: serde_json::Map<String, Value> = status["tasks"]
        .as_object()
        .ok_or("invalid task status")?
        .iter()
        .map(|(id, task)| (id.clone(), task["state"].clone()))
        .collect();
    entry.insert("tasks".into(), Value::Object(states));
    entry.insert("closed_at".into(), json!(now));
    if status["closed_plans"].is_null() {
        status["closed_plans"] = json!([]);
    }
    let closed = status["closed_plans"]
        .as_array_mut()
        .ok_or("invalid closed plan history")?;
    closed.push(record);
    if closed.len() > 50 {
        closed.drain(..closed.len() - 50);
    }
    status["plan_digest"] = json!("");
    status["tasks"] = json!({});
    status["state_revision"] = increment(&status["state_revision"])?;
    status["updated_at"] = json!(now);
    Ok(status)
}

fn increment(value: &Value) -> Result<Value> {
    let count = if value.is_null() {
        0
    } else {
        value.as_u64().ok_or("invalid status counter")?
    };
    Ok(json!(
        count.checked_add(1).ok_or("status counter overflow")?
    ))
}

fn checked_state(request: &Value) -> Result<Value> {
    let value = request["status"].clone();
    if value["schema_version"] != 2 || !value["tasks"].is_object() {
        return Err("invalid task status".into());
    }
    if value["active_plan"]["digest"] != request["plan_digest"]
        || value["plan_digest"] != request["plan_digest"]
    {
        return Err("active plan digest binding mismatch".into());
    }
    Ok(value)
}

pub(crate) fn transition(request: &Value) -> Result<Value> {
    let mut status = checked_state(request)?;
    let task = &request["task"];
    let id = string(task, "id")?;
    let action = string(request, "state")?;
    let now = string(request, "updated_at")?;
    let previous = status["tasks"][id]["state"]
        .as_str()
        .ok_or("task has no current state")?;
    let running = matches!(previous, "running" | "awaiting_agent" | "awaiting_approval");
    match action {
        "running" => {
            let dependencies = task["depends_on"]
                .as_array()
                .ok_or("missing task dependencies")?;
            if dependencies.iter().any(|dep| {
                dep.as_str()
                    .is_none_or(|dep| status["tasks"][dep]["state"] != "succeeded")
            }) {
                return Err(format!("task dependencies not succeeded: {id}").into());
            }
            if !matches!(previous, "pending" | "ready") {
                return Err(format!("task {id} cannot start from {previous}").into());
            }
            status["tasks"][id]["attempts"] = increment(&status["tasks"][id]["attempts"])?;
            status["phase"] = json!(string(task, "phase")?);
            status["updated_at"] = json!(now);
        }
        "awaiting_agent" | "awaiting_approval" => {
            if previous != "running" {
                return Err(format!("task {id} must be running before {action}").into());
            }
        }
        "failed" | "cancelled" | "blocked" => {
            if !running {
                let reason = if action == "failed" {
                    "fail".to_owned()
                } else {
                    format!("transition to {action}")
                };
                return Err(format!("task {id} cannot {reason} from {previous}").into());
            }
            let detail: String = string(request, "detail")?.chars().take(500).collect();
            status["tasks"][id]["detail"] = json!(detail);
        }
        "ready" => {
            if !matches!(previous, "failed" | "blocked" | "cancelled") {
                return Err(format!("task {id} cannot retry from {previous}").into());
            }
        }
        _ => return Err("unsupported task transition".into()),
    }
    status["tasks"][id]["state"] = json!(action);
    status["tasks"][id]["updated_at"] = json!(now);
    status["state_revision"] = increment(&status["state_revision"])?;
    Ok(status)
}

pub(crate) fn complete(request: &Value) -> Result<Value> {
    let mut status = checked_state(request)?;
    let id = string(request, "task_id")?;
    let now = string(request, "updated_at")?;
    let run_id = string(request, "run_id")?;
    let output = string(request, "output_digest")?;
    let plan = string(request, "plan_id")?;
    let plan_digest = string(request, "plan_digest")?;
    let skill = string(request, "skill")?;
    let tasks = request["tasks"].as_array().ok_or("missing task order")?;
    let task = tasks
        .iter()
        .find(|task| task["id"] == id)
        .ok_or("completed task is not in plan")?;
    let phase = string(task, "phase")?;
    let key = format!("{id}:{run_id}");
    if status["task_receipts"].is_null() {
        status["task_receipts"] = json!({});
    } else if !status["task_receipts"].is_object() {
        return Err("invalid task receipts".into());
    }
    if !status["task_receipts"][&key].is_null() {
        return Ok(status);
    }
    if status["tasks"][id]["state"] != "running" {
        return Err(format!(
            "task {id} cannot complete from {}",
            status["tasks"][id]["state"]
        )
        .into());
    }
    status["tasks"][id]["state"] = json!("succeeded");
    status["tasks"][id]["updated_at"] = json!(now);
    status["tasks"][id]["completed_at"] = json!(now);
    status["tasks"][id]["run_id"] = json!(run_id);
    status["tasks"][id]["output_digest"] = json!(output);
    status["task_receipts"][key] = json!({
        "plan_id": plan, "plan_digest": plan_digest, "output_digest": output, "at": now
    });
    let revision = increment(&status["state_revision"])?;
    status["state_revision"] = revision.clone();
    status["advance"] = increment(&status["advance"])?;
    status["last_skill"] = json!(skill);
    status["updated_at"] = json!(now);
    status["phase"] = tasks
        .iter()
        .find(|task| {
            task["id"]
                .as_str()
                .is_some_and(|id| status["tasks"][id]["state"] != "succeeded")
        })
        .map_or_else(|| json!("STATUS"), |task| task["phase"].clone());
    let history = status["history"]
        .as_array_mut()
        .ok_or("invalid status history")?;
    history.push(json!({
        "phase": phase, "task_id": id, "plan_id": plan, "run_id": run_id,
        "state_revision": revision, "at": now, "evidence_ok": true
    }));
    if history.len() > 50 {
        history.drain(..history.len() - 50);
    }
    Ok(status)
}
