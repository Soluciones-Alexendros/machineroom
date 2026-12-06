#!/usr/bin/env python3
"""Verify that real clients read project state via mr-mcp over stdio."""

from __future__ import annotations

import argparse
import json
import os
import queue
import signal
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from time import monotonic
from typing import Any

TOOL = "mr_status"
GROK_TOOL = "mr__status"
DISCOVERY_ID = "call_machineroom_discover"
CALL_ID = "call_machineroom_status"
STATE = {"phase": "VALIDATE", "state_revision": 12345}


class FixtureModel(BaseHTTPRequestHandler):
    """Request exactly one read-only tool and echo no state of our own."""

    protocol_version = "HTTP/1.1"

    def log_message(self, _format: str, *args: Any) -> None:
        pass

    def do_POST(self) -> None:
        if self.path != "/v1/chat/completions":
            self.send_error(404)
            return
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        response, finish = _fixture_turn(request)

        chunks = [
            {
                "id": "chatcmpl-machineroom-fixture",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": request["model"],
                "choices": [{"index": 0, "delta": delta, "finish_reason": reason}],
            }
            for delta, reason in (({"role": "assistant"}, None), (response, None), ({}, finish))
        ]
        body = "".join(f"data: {json.dumps(chunk)}\n\n" for chunk in chunks) + "data: [DONE]\n\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body.encode())))
        self.end_headers()
        self.wfile.write(body.encode())


def _fixture_turn(request: dict[str, Any]) -> tuple[dict[str, Any], str]:
    tools = {tool["function"]["name"] for tool in request.get("tools") or []}
    returned = {message.get("tool_call_id") for message in request["messages"] if message.get("role") == "tool"}
    arguments: dict[str, Any]
    if not returned and TOOL in tools:
        name, call_id, arguments = TOOL, CALL_ID, {}
    elif not returned and "GetMcpTools" in tools:
        name, call_id, arguments = "GetMcpTools", DISCOVERY_ID, {"server": "mr", "toolName": "status"}
    elif returned == {DISCOVERY_ID} and "CallMcpTool" in tools:
        name, call_id, arguments = (
            "CallMcpTool",
            CALL_ID,
            {"server": "mr", "toolName": "status", "arguments": {}, "description": "Read the fixture project state"},
        )
    else:
        return {"content": "Fixture turn complete."}, "stop"
    call = {
        "index": 0,
        "id": call_id,
        "type": "function",
        "function": {"name": name, "arguments": json.dumps(arguments)},
    }
    return {"tool_calls": [call]}, "tool_calls"


def _config(binary: Path, repo: Path, port: int) -> dict[str, Any]:
    return {
        "mcp": {"servers": {"mr": {"type": "local", "command": [str(binary), "--repo", str(repo)], "codemode": False}}},
        "providers": {
            "fixture": {
                "env": ["MR_FIXTURE_TOKEN"],
                "package": "@opencode/ai/providers/openai-compatible",
                "settings": {"baseURL": f"http://127.0.0.1:{port}/v1"},
                "models": {
                    "probe": {
                        "modelID": "status-fixture",
                        "capabilities": {"tools": True, "input": ["text"], "output": ["text"]},
                        "limit": {"context": 32768, "output": 8192},
                    },
                },
            },
        },
        "permissions": [
            {"action": "*", "resource": "*", "effect": "deny"},
            {"action": TOOL, "resource": "*", "effect": "allow"},
        ],
    }


def _isolated_env(home: Path) -> dict[str, str]:
    home.mkdir()
    runtime = home / "run"
    runtime.mkdir(mode=0o700)
    return {
        "HOME": str(home),
        "PATH": os.environ["PATH"],
        "XDG_CACHE_HOME": str(home / "cache"),
        "XDG_CONFIG_HOME": str(home / "config"),
        "XDG_DATA_HOME": str(home / "data"),
        "XDG_RUNTIME_DIR": str(runtime),
        "XDG_STATE_HOME": str(home / "state"),
        "MR_FIXTURE_TOKEN": "fixture-only",
        "OPENCODE_DISABLE_AUTOUPDATE": "true",
        "OPENCODE_DISABLE_MODELS_FETCH": "true",
        "OPENCODE_DISABLE_SHARE": "true",
    }


def _opencode(repo: Path, binary: Path, env: dict[str, str], port: int) -> str:
    (repo / "opencode.json").write_text(json.dumps(_config(binary, repo, port)), encoding="utf-8")
    with subprocess.Popen(
        ["opencode", "--standalone", "run", "--format", "json", "-m", "fixture/probe", "Read Machineroom status."],
        cwd=repo,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as client:
        try:
            stdout, stderr = client.communicate(timeout=45)
        except subprocess.TimeoutExpired:
            os.killpg(client.pid, signal.SIGKILL)
            client.communicate()
            raise
        if client.returncode:
            raise RuntimeError(f"OpenCode exited {client.returncode}: {stderr.strip()}")
    events = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    calls = [event["part"] for event in events if event["type"] == "tool_use"]
    if len(calls) != 1 or calls[0]["tool"] != TOOL or calls[0]["id"] != CALL_ID:
        raise ValueError(f"expected exactly one {TOOL} tool call")
    result = calls[0]["state"]
    if result["status"] != "completed":
        raise ValueError(f"{TOOL} did not complete successfully")
    return str(result["output"])


class GrokSession:
    def __init__(self, process: subprocess.Popen[str]) -> None:
        self.process = process
        self.inbox: queue.Queue[str] = queue.Queue()
        self.deadline = monotonic() + 45
        self.status: str | None = None
        self.messages = 0
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        assert self.process.stdout is not None
        for line in self.process.stdout:
            self.inbox.put(line)
        self.inbox.put("")

    def _send(self, payload: dict[str, Any]) -> None:
        assert self.process.stdin is not None
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **payload}) + "\n")
        self.process.stdin.flush()

    def call(self, method: str, params: dict[str, Any]) -> dict[str, Any]:
        self.messages += 1
        self._send({"id": self.messages, "method": method, "params": params})
        while monotonic() < self.deadline:
            try:
                line = self.inbox.get(timeout=max(0.0, self.deadline - monotonic()))
            except queue.Empty as exc:
                raise TimeoutError(f"Grok did not finish {method}") from exc
            if not line:
                raise RuntimeError(f"Grok exited while handling {method}")
            event = json.loads(line)
            if "method" in event:
                self._handle(event)
            elif event.get("id") == self.messages:
                if "error" in event:
                    raise RuntimeError(f"Grok {method}: {event['error']}")
                return dict(event["result"])
        raise TimeoutError(f"Grok did not finish {method}")

    def _handle(self, event: dict[str, Any]) -> None:
        method, params = event["method"], event.get("params", {})
        if method == "session/request_permission":
            tool = params["toolCall"]
            options = params["options"]
            if tool["toolCallId"] != CALL_ID or tool["rawInput"]["tool_name"] != GROK_TOOL:
                raise ValueError("Grok requested permission for a tool other than Machineroom status")
            allow = next((option["optionId"] for option in options if option["kind"] == "allow_once"), None)
            if allow is None:
                raise ValueError("Grok did not offer single-use approval for status")
            outcome = {"outcome": "selected", "optionId": allow}
            self._send({"id": event["id"], "result": {"outcome": outcome}})
        elif method == "session/update":
            update = params.get("update", {})
            if update.get("status") == "completed" and update.get("toolCallId") == CALL_ID:
                output = update["rawOutput"]
                if output["type"] != "MCP" or output["server_name"] != "mr" or output["tool_name"] != "status":
                    raise ValueError("Grok completed an unexpected tool")
                if self.status is not None:
                    raise ValueError("Grok completed more than one status call")
                self.status = str(output["output"]["OkayOutput"])
        elif "id" in event:
            self._send({"id": event["id"], "error": {"code": -32601, "message": "Method not supported by the fixture"}})


def _grok(repo: Path, binary: Path, env: dict[str, str], port: int) -> str:
    home = Path(env["HOME"]) / ".grok"
    home.mkdir()
    model_url = f"http://127.0.0.1:{port}"
    (home / "config.toml").write_text(
        "\n".join(
            [
                "[models]",
                'default = "machineroom-fixture"',
                "[model.machineroom-fixture]",
                'model = "status-fixture"',
                f'base_url = "{model_url}/v1"',
                'env_key = "XAI_API_KEY"',
                'api_backend = "chat_completions"',
                "context_window = 32768",
                "max_completion_tokens = 4096",
            ]
        )
        + "\n",
        encoding="utf-8",
    )
    args = [
        "grok",
        "agent",
        "--no-leader",
        "--xai-api-base-url",
        model_url,
        "--cli-chat-proxy-base-url",
        model_url,
        "-m",
        "machineroom-fixture",
        "stdio",
    ]
    with subprocess.Popen(
        args,
        cwd=repo,
        env={**env, "GROK_HOME": str(home), "XAI_API_KEY": "xai-machineroom-fixture-only"},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as process:
        try:
            session = GrokSession(process)
            initialized = session.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            methods = {method["id"] for method in initialized["authMethods"]}
            if "xai.api_key" not in methods:
                raise RuntimeError("Grok did not offer API-key authentication for the fixture endpoint")
            session.call("authenticate", {"methodId": "xai.api_key", "_meta": {"headless": True}})
            mcp = {"name": "mr", "command": str(binary), "args": ["--repo", str(repo)], "env": []}
            opened = session.call("session/new", {"cwd": str(repo), "mcpServers": [mcp]})
            prompt = [{"type": "text", "text": "Read Machineroom status."}]
            turn = session.call("session/prompt", {"sessionId": opened["sessionId"], "prompt": prompt})
            if turn["stopReason"] != "end_turn" or session.status is None:
                raise ValueError("Grok did not complete the MCP status call")
            return session.status
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGKILL)


def check_status(client: str, binary: Path) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="mr-opencode-mcp-") as directory:
        root = Path(directory)
        env = _isolated_env(root / "home")
        repo = root / "repo"
        repo.mkdir()
        subprocess.run(["git", "init", "-q"], cwd=repo, env=env, check=True, timeout=10)
        state = repo / ".machineroom"
        state.mkdir()
        (state / "status.yaml").write_text(json.dumps(STATE), encoding="utf-8")
        with ThreadingHTTPServer(("127.0.0.1", 0), FixtureModel) as server:
            model = threading.Thread(target=server.serve_forever)
            model.start()
            try:
                run = _opencode if client == "opencode" else _grok
                output = run(repo, binary, env, server.server_port)
            finally:
                server.shutdown()
                model.join()
        actual = json.loads(output)
        if any(actual.get(key) != value for key, value in STATE.items()):
            raise ValueError(f"{client} did not return the seeded project state")
        return {"outcome": "pass", "client": client, **STATE}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", choices=("opencode", "grok-build"), required=True)
    parser.add_argument("--mr-mcp", type=Path, required=True)
    args = parser.parse_args()
    try:
        report = check_status(args.client, args.mr_mcp.resolve(strict=True))
    except (KeyError, OSError, RuntimeError, TypeError, ValueError, subprocess.SubprocessError) as exc:
        print(json.dumps({"outcome": "fail", "client": args.client, "detail": str(exc)}))
        raise SystemExit(1) from exc
    print(json.dumps(report))


if __name__ == "__main__":
    main()
