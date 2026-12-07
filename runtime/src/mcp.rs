use crate::{Result, doctor_fast, registered, router, status, validate_release};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;

const MAX_FRAME: u64 = 128 * 1024;
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

#[derive(Clone)]
pub struct Tools {
    pub project: PathBuf,
    pub runtime: Option<PathBuf>,
    pub release: Option<PathBuf>,
    pub allow_init: bool,
    pub allow_workspace: bool,
    pub allow_toolchain: bool,
}

fn tool(name: &str, description: &str) -> Value {
    json!({
        "name": name, "description": description,
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        "annotations": {"readOnlyHint": true}
    })
}

impl Tools {
    fn registered_operations(&self) -> Result<Vec<&'static str>> {
        let mut operations = Vec::new();
        if self.allow_init {
            operations.push("init");
        }
        if self.allow_workspace {
            operations.extend(registered::artifact_operations()?);
        }
        if self.allow_toolchain {
            operations.extend(registered::toolchain_operations()?);
        }
        Ok(operations)
    }

    fn list(&self) -> Value {
        let mut tools = vec![
            tool(
                "status",
                "Read state for the configured Machineroom project",
            ),
            json!({
                "name": "route_context",
                "description": "Select skills and roles from the request plus repository context",
                "inputSchema": {"type": "object", "properties": {
                    "text": {"type": "string"},
                    "top": {"type": "integer", "minimum": 1, "maximum": 18}
                }, "required": ["text"], "additionalProperties": false},
                "annotations": {"readOnlyHint": true}
            }),
        ];
        if self.runtime.is_some() {
            tools.push(tool("doctor", "Verify the installed runtime digest"));
        }
        if self.release.is_some() {
            tools.push(tool("validate", "Verify a release against its inventory"));
        }
        if let Ok(operations) = self.registered_operations()
            && !operations.is_empty()
        {
            tools.push(json!({
                "name": "run_registered", "description": "Run an enabled operation in the project sandbox",
                "inputSchema": {"type": "object", "properties": {
                    "operation": {"type": "string", "enum": operations},
                    "params": {"type": "object", "properties": {"name": {"type":"string"}, "content": {"type":"string"}},
                               "required": ["name", "content"], "additionalProperties": false}
                }, "required": ["operation"], "additionalProperties": false},
                "annotations": {"readOnlyHint": false, "destructiveHint": false,
                                "idempotentHint": !self.allow_workspace && !self.allow_toolchain}
            }));
        }
        json!({"tools": tools})
    }

    fn call(&self, name: &str, arguments: Option<&Value>) -> Option<Result<Value>> {
        match name {
            "status" => Some(status(&self.project)),
            "doctor" => self.runtime.as_deref().map(doctor_fast),
            "validate" => self.release.as_deref().map(validate_release),
            "route_context" => Some(route_context(&self.project, arguments)),
            _ => None,
        }
    }
}

fn route_context(project: &std::path::Path, arguments: Option<&Value>) -> Result<Value> {
    let args = arguments
        .and_then(Value::as_object)
        .ok_or("route_context requires arguments")?;
    if args.keys().any(|key| key != "text" && key != "top") {
        return Err("invalid route_context arguments".into());
    }
    let text = args
        .get("text")
        .and_then(Value::as_str)
        .ok_or("route_context requires text")?;
    let top = args.get("top").and_then(Value::as_u64).unwrap_or(3) as usize;
    router::route(
        text,
        &router::Options {
            repo: project.to_path_buf(),
            context: true,
            top,
        },
    )
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

#[derive(Default)]
enum Session {
    #[default]
    New,
    AwaitingReady,
    Ready,
}

impl Session {
    fn respond(&mut self, message: Value, tools: &Tools) -> Option<Value> {
        let id = message.get("id").unwrap_or(&Value::Null);
        let method = message["method"].as_str();
        if message["jsonrpc"] != "2.0" || method.is_none() {
            return Some(error(id, -32600, "Invalid Request"));
        }
        if message.get("id").is_none() {
            if method == Some("notifications/initialized") && matches!(self, Self::AwaitingReady) {
                *self = Self::Ready;
            }
            return None;
        }
        if !id.is_string() && id.as_i64().is_none() {
            return Some(error(&Value::Null, -32600, "Invalid Request ID"));
        }
        let params = &message["params"];
        let result = match method.unwrap() {
            "initialize" if matches!(self, Self::New) => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocolVersion"));
                };
                *self = Self::AwaitingReady;
                let protocol = PROTOCOLS
                    .iter()
                    .find(|p| **p == version)
                    .unwrap_or(&PROTOCOLS[0]);
                json!({
                    "protocolVersion": protocol,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "machineroom", "version": env!("CARGO_PKG_VERSION")}
                })
            }
            "ping" => json!({}),
            _ if !matches!(self, Self::Ready) => {
                return Some(error(id, -32002, "MCP session is not ready"));
            }
            "tools/list" => tools.list(),
            "tools/call" => {
                let Some(name) = params["name"].as_str() else {
                    return Some(error(id, -32602, "Missing tool name"));
                };
                let arguments = params.get("arguments");
                let outcome = if name == "run_registered"
                    && (tools.allow_init || tools.allow_workspace || tools.allow_toolchain)
                {
                    let Some(args) = arguments.and_then(Value::as_object) else {
                        return Some(error(id, -32602, "Expected registered operation arguments"));
                    };
                    let Some(operation) = args.get("operation").and_then(Value::as_str) else {
                        return Some(error(id, -32602, "Missing registered operation"));
                    };
                    if args.keys().any(|key| key != "operation" && key != "params")
                        || !tools
                            .registered_operations()
                            .is_ok_and(|operations| operations.contains(&operation))
                        || (!args.contains_key("params")
                            && matches!(
                                registered::profile(operation),
                                Ok(Some(registered::Profile::Artifact))
                            ))
                    {
                        return Some(error(
                            id,
                            -32602,
                            "Registered operation is disabled or arguments are invalid",
                        ));
                    }
                    registered::run(
                        operation,
                        &tools.project,
                        args.get("params").unwrap_or(&json!({})),
                    )
                } else if name == "route_context" {
                    match route_context(&tools.project, arguments) {
                        Ok(value) => Ok(value),
                        Err(detail) => return Some(error(id, -32602, &detail.to_string())),
                    }
                } else {
                    if arguments.is_some_and(|args| !args.as_object().is_some_and(|o| o.is_empty()))
                    {
                        return Some(error(id, -32602, "This tool takes no arguments"));
                    }
                    let Some(outcome) = tools.call(name, arguments) else {
                        return Some(error(id, -32602, "Unknown tool"));
                    };
                    outcome
                };
                match outcome {
                    Ok(value) => json!({
                        "content": [{"type": "text", "text": value.to_string()}],
                        "isError": value["outcome"] == "blocked",
                        "structuredContent": value,
                    }),
                    Err(detail) => json!({
                        "content": [{"type": "text", "text": detail.to_string()}], "isError": true
                    }),
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

pub fn serve(input: impl Read, mut output: impl Write, tools: &Tools) -> Result<()> {
    let mut input = BufReader::new(input);
    let mut session = Session::default();
    let mut frame = Vec::new();
    loop {
        frame.clear();
        let count = (&mut input)
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut frame)?;
        if count == 0 {
            return Ok(());
        }
        if count as u64 > MAX_FRAME {
            return Err("MCP frame exceeds size limit".into());
        }
        let response = match serde_json::from_slice(&frame) {
            Ok(message) => session.respond(message, tools),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}
