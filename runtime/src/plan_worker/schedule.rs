use super::{admit, outcome, string, tasks};
use crate::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};

fn receive(input: &mut impl BufRead) -> Result<Value> {
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        return Err("plan executor closed the scheduler stream".into());
    }
    if line.len() as u64 > super::MAX_REQUEST {
        return Err("scheduler response exceeds input limit".into());
    }
    Ok(serde_json::from_str(&line)?)
}

fn send(output: &mut impl Write, message: &Value) -> Result<()> {
    writeln!(output, "{message}")?;
    output.flush()?;
    Ok(())
}

pub(super) fn run() -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    coordinate(&mut input, &mut output)
}

fn coordinate(input: &mut impl BufRead, output: &mut impl Write) -> Result<()> {
    let mut request = receive(input)?;
    tasks(&request)?;
    let policy: BTreeMap<String, bool> = request["tasks"]
        .as_array()
        .ok_or("missing scheduler tasks")?
        .iter()
        .map(|task| {
            let id = string(task, "id")?.to_owned();
            let stop = match string(task, "on_failure")? {
                "stop" => true,
                "continue-independent" => false,
                _ => return Err("invalid task failure policy".into()),
            };
            Ok((id, stop))
        })
        .collect::<Result<_>>()?;
    let mut running = BTreeSet::new();
    let mut stopped = false;
    loop {
        if !stopped {
            send(output, &json!({"event": "snapshot"}))?;
            let reply = receive(input)?;
            if reply["cancelled"] == true {
                stopped = true;
            } else {
                request["states"] = reply["states"].clone();
                request["running"] = json!(running);
                let admitted = admit(&request)?;
                let ids = admitted.as_array().ok_or("invalid admitted task list")?;
                if !ids.is_empty() {
                    send(output, &json!({"event": "launch", "ids": admitted}))?;
                    if receive(input)?["accepted"] != true {
                        return Err("executor declined admitted tasks".into());
                    }
                    for id in ids {
                        running.insert(id.as_str().ok_or("invalid admitted task id")?.to_owned());
                    }
                }
            }
        }
        if running.is_empty() {
            break;
        }
        send(output, &json!({"event": "wait"}))?;
        let completed = receive(input)?;
        let results = completed
            .as_array()
            .filter(|results| !results.is_empty())
            .ok_or("missing completed tasks")?;
        for result in results {
            let id = string(result, "id")?;
            if !running.remove(id) {
                return Err(format!("completion for a task that was not running: {id}").into());
            }
            if string(result, "outcome")? != "succeeded" && policy[id] {
                stopped = true;
            }
        }
    }
    send(output, &json!({"event": "snapshot"}))?;
    let final_state = receive(input)?;
    let states = final_state["states"]
        .as_object()
        .ok_or("missing final task states")?;
    let states: Vec<_> = states.values().collect();
    let verdict = outcome(&json!({"states": states, "cancelled": final_state["cancelled"]}))?;
    send(output, &json!({"event": "finished", "outcome": verdict}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn stopped_scheduler_drains_running_tasks_and_does_not_launch_more() {
        let messages = [
            json!({"tasks": [
                {"id": "a", "depends_on": [], "on_failure": "stop"},
                {"id": "b", "depends_on": [], "on_failure": "continue-independent"},
                {"id": "c", "depends_on": [], "on_failure": "stop"}
            ], "max_parallel": 2}),
            json!({"states": {"a": "pending", "b": "pending", "c": "pending"}, "cancelled": false}),
            json!({"accepted": true}),
            json!([{"id": "a", "outcome": "failed"}]),
            json!([{"id": "b", "outcome": "succeeded"}]),
            json!({"states": {"a": "failed", "b": "succeeded", "c": "pending"}, "cancelled": false}),
        ];
        let bytes = messages
            .iter()
            .map(|message| format!("{message}\n"))
            .collect::<String>();
        let mut output = Vec::new();
        coordinate(&mut Cursor::new(bytes), &mut output).unwrap();
        let events: Vec<Value> = BufRead::lines(Cursor::new(output))
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(
            events,
            vec![
                json!({"event": "snapshot"}),
                json!({"event": "launch", "ids": ["a", "b"]}),
                json!({"event": "wait"}),
                json!({"event": "wait"}),
                json!({"event": "snapshot"}),
                json!({"event": "finished", "outcome": "failed"}),
            ]
        );
    }

    fn session(messages: &[Value]) -> (Result<()>, Vec<Value>) {
        let bytes = messages
            .iter()
            .map(|message| format!("{message}\n"))
            .collect::<String>();
        let mut output = Vec::new();
        let result = coordinate(&mut Cursor::new(bytes), &mut output);
        let events = BufRead::lines(Cursor::new(output))
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        (result, events)
    }

    #[test]
    fn cancelled_scheduler_launches_nothing() {
        let plan = json!({
            "tasks": [{"id": "a", "depends_on": [], "on_failure": "stop"}], "max_parallel": 1
        });
        let (result, events) = session(&[
            plan,
            json!({"cancelled": true}),
            json!({"states": {"a": "pending"}, "cancelled": true}),
        ]);
        result.unwrap();
        assert_eq!(
            events,
            vec![
                json!({"event": "snapshot"}),
                json!({"event": "snapshot"}),
                json!({"event": "finished", "outcome": "cancelled"}),
            ]
        );
    }

    #[test]
    fn protocol_violations_end_the_scheduler() {
        let plan = json!({
            "tasks": [{"id": "a", "depends_on": [], "on_failure": "stop"}], "max_parallel": 1
        });
        let mut policy = plan.clone();
        policy["tasks"][0]["on_failure"] = json!("retry");
        let states = json!({"states": {"a": "pending"}, "cancelled": false});
        let accepted = json!({"accepted": true});
        for (messages, expected) in [
            (vec![], "closed the scheduler stream"),
            (vec![policy], "invalid task failure policy"),
            (vec![plan.clone()], "closed the scheduler stream"),
            (
                vec![plan.clone(), states.clone(), json!({"accepted": false})],
                "declined",
            ),
            (
                vec![plan.clone(), states.clone(), accepted.clone(), json!([])],
                "missing completed tasks",
            ),
            (
                vec![
                    plan.clone(),
                    states.clone(),
                    accepted.clone(),
                    json!([{"id": "b", "outcome": "succeeded"}]),
                ],
                "was not running",
            ),
            (
                vec![
                    plan.clone(),
                    states.clone(),
                    accepted.clone(),
                    json!([{"id": "a", "outcome": "failed"}]),
                    json!({}),
                ],
                "missing final task states",
            ),
        ] {
            let error = session(&messages).0.unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }
}
