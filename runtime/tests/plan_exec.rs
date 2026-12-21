//! M12: `mr run PLAN` executes explicit saved plans on the native route.

use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};

struct Project {
    temp: TempDir,
    repo: PathBuf,
    bin: PathBuf,
}

impl Project {
    fn new(state: bool) -> Self {
        let temp = tempdir().unwrap();
        let repo = temp.path().join("repo");
        let bin = temp.path().join("bin");
        fs::create_dir(&repo).unwrap();
        fs::create_dir(&bin).unwrap();
        git(&repo, &["init", "-q"]);
        fs::write(repo.join("README.md"), "# Consumer\n").unwrap();
        git(&repo, &["add", "README.md"]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        if state {
            let target = repo.join(".machineroom");
            fs::create_dir(&target).unwrap();
            for name in ["project.yaml", "status.yaml"] {
                fs::copy(templates().join(name), target.join(name)).unwrap();
            }
        }
        Self { temp, repo, bin }
    }

    fn head(&self) -> String {
        String::from_utf8(
            Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&self.repo)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim_end()
        .to_owned()
    }

    fn grok(&self, script: &str) -> PathBuf {
        let path = self.bin.join("grok");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    fn plan(&self, routine: &str, tasks: Value, extra: Value) -> PathBuf {
        let mut plan = json!({
            "version": 1,
            "intention": "prepara dos propuestas con pruebas",
            "repo": self.repo,
            "routine": routine,
            "harness": "grok-build",
            "tasks": {
                "schema_version": 1, "plan_id": "cambio-fixture",
                "base_revision": self.head(), "tasks": tasks
            }
        });
        for (key, value) in extra.as_object().unwrap() {
            plan[key] = value.clone();
        }
        let path = self.temp.path().join("plan.json");
        fs::write(&path, serde_json::to_string_pretty(&plan).unwrap()).unwrap();
        path
    }

    fn run(&self, plan: &Path) -> Output {
        self.command(plan).output().unwrap()
    }

    fn command(&self, plan: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
        command
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env("HOME", self.temp.path())
            .env_remove("MR_CORE")
            .env_remove("MR_SOURCE")
            .arg("run")
            .arg(plan);
        command
    }

    fn status(&self) -> Value {
        machineroom_runtime::status(&self.repo).unwrap()
    }

    fn evidence(&self) -> Vec<Value> {
        let dir = self.repo.join(".machineroom/evidence");
        let Ok(entries) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        entries
            .map(|entry| serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap())
            .collect()
    }

    fn worktrees(&self) -> usize {
        String::from_utf8(
            Command::new("git")
                .args(["worktree", "list", "--porcelain"])
                .current_dir(&self.repo)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("worktree "))
        .count()
    }
}

fn templates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("templates/harness")
}

fn git(repo: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=test", "-c", "user.email=test@local"])
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn proposal_script() -> &'static str {
    "#!/bin/sh\n\
prompt=''\n\
while [ \"$#\" -gt 0 ]; do\n\
  case \"$1\" in\n\
    -p) prompt=\"$2\"; shift 2 ;;\n\
    *) shift ;;\n\
  esac\n\
done\n\
file=$(printf '%s\\n' \"$prompt\" | sed -n 's/^Write only these files under the workspace: //p')\n\
[ -n \"$file\" ] || exit 7\n\
printf '%s\\n' '# Propuesta' '' '## Alcance' 'Cubre el cambio solicitado.' '' '## Casos de prueba' 'Se rechaza una entrada vacía.' > \"$file\"\n\
printf '%s\\n' '{\"type\":\"end\",\"stopReason\":\"end_turn\"}'\n"
}

fn specify(id: &str, depends_on: Value, file: &str) -> Value {
    json!({
        "id": id, "phase": "DEFINE", "operation": "specify", "roles": [],
        "depends_on": depends_on, "read_scope": [], "write_scope": [file],
        "artifacts": [file], "acceptance": ["deliverable"], "verification": ["proposal-review"],
        "on_failure": "stop"
    })
}

#[test]
fn native_run_executes_a_two_task_plan_with_receipts_and_resume() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let plan = project.plan(
        "personalizado",
        json!([
            specify("tarea-a", json!([]), "propuesta-a.md"),
            specify("tarea-b", json!(["tarea-a"]), "propuesta-b.md")
        ]),
        json!({}),
    );

    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let summary: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(summary["outcome"], "pass");
    assert_eq!(summary["results"].as_array().unwrap().len(), 2);

    // The reviewed deliverables stay in the isolated worktree, never in the project.
    assert!(!project.repo.join("propuesta-a.md").exists());
    assert!(!project.repo.join("propuesta-b.md").exists());

    let runs: Vec<_> = fs::read_dir(project.repo.join(".machineroom/runs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    assert_eq!(runs.len(), 1);
    let run_dir = &runs[0];
    for name in [
        "tarea-a.patch",
        "tarea-a.manifest.json",
        "tarea-a.policy.json",
        "tarea-b.patch",
        "tarea-b.manifest.json",
        "tarea-b.policy.json",
        "integrated.manifest.json",
    ] {
        assert!(run_dir.join(name).is_file(), "missing {name}");
    }
    let integrated: Value =
        serde_json::from_slice(&fs::read(run_dir.join("integrated.manifest.json")).unwrap())
            .unwrap();
    assert_eq!(integrated["order"], json!(["tarea-a", "tarea-b"]));
    assert_eq!(
        integrated["files"],
        json!(["propuesta-a.md", "propuesta-b.md"])
    );

    let evidence = project.evidence();
    assert_eq!(evidence.len(), 2);
    let mut tasks: Vec<_> = evidence
        .iter()
        .map(|record| record["task_id"].as_str().unwrap().to_owned())
        .collect();
    tasks.sort();
    assert_eq!(tasks, ["tarea-a", "tarea-b"]);
    for record in &evidence {
        assert_eq!(record["schema_version"], 1);
        assert_eq!(record["outcome"], "succeeded");
        assert_eq!(record["plan_id"], "cambio-fixture");
        assert_eq!(record["skill"], "plan-specification");
        assert_eq!(record["artifacts"].as_array().unwrap().len(), 3);
        assert!(
            record["verifications"]
                .as_array()
                .unwrap()
                .iter()
                .any(|check| check["kind"] == "spec_deliverable" && check["ok"] == true)
        );
    }

    let status = project.status();
    assert_eq!(status["phase"], "STATUS");
    assert_eq!(status["tasks"]["tarea-a"]["state"], "succeeded");
    assert_eq!(status["tasks"]["tarea-b"]["state"], "succeeded");
    assert_eq!(
        status["plan_digest"], status["active_plan"]["digest"],
        "the active plan digest binds the project state"
    );
    assert!(
        status["plan_digest"]
            .as_str()
            .is_some_and(|digest| digest.len() == 64)
    );
    assert_eq!(status["task_receipts"].as_object().unwrap().len(), 2);
    assert_eq!(project.worktrees(), 1);

    // A resumed run reuses the receipt-bound evidence instead of invoking the adapter.
    project.grok("#!/bin/sh\nexit 42\n");
    let resumed = project.run(&plan);
    assert_eq!(resumed.status.code(), Some(0), "{resumed:?}");
    let summary: Value = serde_json::from_slice(&resumed.stdout).unwrap();
    assert_eq!(summary["outcome"], "pass");
    assert_eq!(project.evidence().len(), 2);
    assert_eq!(project.worktrees(), 1);
    let status = project.status();
    assert_eq!(status["tasks"]["tarea-a"]["state"], "succeeded");
    assert_eq!(status["tasks"]["tarea-b"]["state"], "succeeded");
}

#[test]
fn unsupported_operation_blocks_with_reason_and_without_effects() {
    let project = Project::new(false);
    project.grok(proposal_script());
    let plan = project.plan(
        "personalizado",
        json!([{
            "id": "validar", "phase": "VALIDATE", "operation": "red_green", "roles": [],
            "depends_on": [], "read_scope": [], "write_scope": ["validacion.md"],
            "artifacts": ["validacion.md"], "acceptance": ["gate"],
            "verification": ["pytest-orchestrator"], "on_failure": "stop"
        }]),
        json!({}),
    );
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.starts_with("blocked: "), "{stderr}");
    assert!(stderr.contains("pytest-orchestrator"), "{stderr}");
    assert!(stderr.contains("retirado en 11.0.0"), "{stderr}");
    assert!(!project.repo.join(".machineroom").exists());
    assert_eq!(project.worktrees(), 1);
}

#[test]
fn routine_plans_that_still_need_the_interpreter_are_blocked_not_delegated() {
    let project = Project::new(false);
    project.grok(proposal_script());
    let plan = project.plan("diagnosticar", Value::Null, json!({}));
    // `mr plan` emits these plans without a task graph; they must not fall back silently.
    let mut document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    document.as_object_mut().unwrap().remove("tasks");
    fs::write(&plan, serde_json::to_string(&document).unwrap()).unwrap();
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("no tiene ejecutor nativo"), "{stderr}");
    assert!(!project.repo.join(".machineroom").exists());
}

#[test]
fn adapter_failure_fails_the_task_without_evidence() {
    let project = Project::new(true);
    project.grok("#!/bin/sh\nexit 42\n");
    let plan = project.plan(
        "personalizado",
        json!([specify("tarea-a", json!([]), "propuesta-a.md")]),
        json!({}),
    );
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(1), "{run:?}");
    let summary: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(summary["outcome"], "failed");
    assert!(project.evidence().is_empty());
    let status = project.status();
    assert_eq!(status["tasks"]["tarea-a"]["state"], "failed");
    assert_eq!(project.worktrees(), 1);
}

#[test]
fn cancellation_marks_the_running_task_and_cleans_worktrees() {
    let project = Project::new(true);
    project.grok("#!/bin/sh\nexec /usr/bin/sleep 30\n");
    let plan = project.plan(
        "personalizado",
        json!([specify("tarea-a", json!([]), "propuesta-a.md")]),
        json!({}),
    );
    let mut child = project
        .command(&plan)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let running = project.status()["tasks"]["tarea-a"]["state"] == "running";
        if running {
            break;
        }
        assert!(Instant::now() < deadline, "the task never started");
        thread::sleep(Duration::from_millis(20));
    }
    // The fixture created its own process group; the signal goes to `mr`, which cancels
    // the supervised group and records the terminal state.
    let signal = unsafe { libc::kill(i32::try_from(child.id()).unwrap(), libc::SIGTERM) };
    assert_eq!(signal, 0);
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(1));
    let status = project.status();
    assert_eq!(status["tasks"]["tarea-a"]["state"], "cancelled");
    assert!(project.evidence().is_empty());
    assert_eq!(project.worktrees(), 1);
}

#[test]
fn digest_and_base_revision_tampering_is_rejected_before_any_write() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let tasks = json!([specify("tarea-a", json!([]), "propuesta-a.md")]);
    let plan = project.plan("personalizado", tasks.clone(), json!({}));

    let mut document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    document["plan_digest"] =
        json!("0000000000000000000000000000000000000000000000000000000000000000");
    fs::write(&plan, serde_json::to_string(&document).unwrap()).unwrap();
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(2), "{run:?}");
    assert!(
        String::from_utf8_lossy(&run.stderr)
            .contains("el plan guardado o la revisión Git ha cambiado")
    );
    assert!(!project.repo.join(".machineroom/runs").exists());

    let plan = project.plan("personalizado", tasks, json!({}));
    let first = project.run(&plan);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    git(
        &project.repo,
        &["commit", "-q", "--allow-empty", "-m", "move"],
    );
    let stale = project.run(&plan);
    assert_eq!(stale.status.code(), Some(2), "{stale:?}");
    assert!(
        String::from_utf8_lossy(&stale.stderr)
            .contains("el plan guardado o la revisión Git ha cambiado")
    );
}

#[test]
fn reviewed_preparar_plan_keeps_its_reconstruction_check_and_mr_core_is_rejected() {
    let project = Project::new(false);
    let plan = project.temp.path().join("reviewed.json");
    let generated = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args([
            "plan",
            "prepara un cambio con pruebas",
            "--repo",
            project.repo.to_str().unwrap(),
            "--out",
            plan.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(generated.status.success(), "{generated:?}");

    let mut document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    document["tasks"]["tasks"][0]["write_scope"] = json!(["foreign.txt"]);
    fs::write(&plan, serde_json::to_string(&document).unwrap()).unwrap();
    let rejected = project.run(&plan);
    assert_eq!(rejected.status.code(), Some(2), "{rejected:?}");
    assert!(
        String::from_utf8_lossy(&rejected.stderr)
            .contains("el plan guardado o la revisión Git ha cambiado")
    );
    assert!(!project.repo.join(".machineroom").exists());

    // `MR_CORE` is retired in 11.0.0: defining it is a usage error, never a Python fallback.
    let mut command = project.command(&plan);
    command.env("MR_CORE", "py");
    let retired = command.output().unwrap();
    assert_eq!(retired.status.code(), Some(2), "{retired:?}");
    assert!(
        String::from_utf8_lossy(&retired.stderr).contains("MR_CORE was retired in 11.0.0"),
        "{}",
        String::from_utf8_lossy(&retired.stderr)
    );
}

/// Fake agent: fails for files named `falla-*`, otherwise writes a valid proposal.
fn selective_script() -> String {
    proposal_script().replace(
        "[ -n \"$file\" ] || exit 7\n",
        "[ -n \"$file\" ] || exit 7\ncase \"$file\" in falla-*) exit 42 ;; esac\n",
    )
}

fn independent(id: &str, depends_on: Value, file: &str) -> Value {
    let mut task = specify(id, depends_on, file);
    task["on_failure"] = json!("continue-independent");
    task
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn summary(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"))
}

fn integrated(project: &Project) -> Vec<Value> {
    fs::read_dir(project.repo.join(".machineroom/runs"))
        .unwrap()
        .filter_map(|entry| fs::read(entry.unwrap().path().join("integrated.manifest.json")).ok())
        .map(|bytes| serde_json::from_slice(&bytes).unwrap())
        .collect()
}

#[test]
fn a_failed_task_skips_its_dependents_and_keeps_independent_work() {
    let project = Project::new(true);
    project.grok(&selective_script());
    let plan = project.plan(
        "personalizado",
        json!([
            independent("tarea-a", json!([]), "falla-a.md"),
            independent("tarea-b", json!(["tarea-a"]), "propuesta-b.md"),
            independent("tarea-c", json!([]), "propuesta-c.md"),
            independent("tarea-d", json!(["tarea-c"]), "propuesta-d.md")
        ]),
        json!({}),
    );
    // The second run starts from the saved states and must reach the same verdict.
    for _ in 0..2 {
        let run = project.run(&plan);
        assert_eq!(run.status.code(), Some(1), "{run:?}");
        let report = summary(&run);
        assert_eq!(report["outcome"], "failed");
        let outcomes: Vec<_> = report["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["task_id"].clone(), row["outcome"].clone()))
            .collect();
        assert_eq!(
            json!(outcomes),
            json!([
                ["tarea-a", "failed"],
                ["tarea-c", "succeeded"],
                ["tarea-b", "blocked"],
                ["tarea-d", "succeeded"]
            ])
        );
        let status = project.status();
        assert_eq!(status["tasks"]["tarea-b"]["state"], "pending");
        assert_eq!(status["tasks"]["tarea-d"]["state"], "succeeded");
        assert_eq!(project.worktrees(), 1);
    }
}

#[test]
fn stop_policy_ends_the_plan_at_the_first_failure() {
    let project = Project::new(true);
    project.grok(&selective_script());
    let plan = project.plan(
        "personalizado",
        json!([
            specify("tarea-a", json!([]), "falla-a.md"),
            specify("tarea-c", json!([]), "propuesta-c.md")
        ]),
        json!({}),
    );
    for _ in 0..2 {
        let run = project.run(&plan);
        assert_eq!(run.status.code(), Some(1), "{run:?}");
        assert_eq!(summary(&run)["results"].as_array().unwrap().len(), 1);
        assert_eq!(project.status()["tasks"]["tarea-c"]["state"], "pending");
    }
}

#[test]
fn a_task_that_cannot_be_recorded_never_reaches_the_integrated_manifest() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let state = project.repo.join(".machineroom/status.yaml");
    // Completion rejects this field after the patch was verified.
    let text = fs::read_to_string(&state).unwrap() + "task_receipts: []\n";
    fs::write(&state, text).unwrap();
    let plan = project.plan(
        "personalizado",
        json!([independent("tarea-a", json!([]), "propuesta-a.md")]),
        json!({}),
    );
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(1), "{run:?}");
    assert!(stderr(&run).contains("invalid task receipts"), "{run:?}");
    assert_eq!(project.status()["tasks"]["tarea-a"]["state"], "failed");
    assert_eq!(integrated(&project), Vec::<Value>::new());
    assert_eq!(project.worktrees(), 1);
}

#[test]
fn an_agent_that_leaves_its_scope_or_an_empty_file_fails_the_task() {
    for (script, expected) in [
        (
            proposal_script().replace("> \"$file\"", "> \"$file\"; echo x > extra.txt"),
            "approved write_scope",
        ),
        (
            proposal_script().replace("'## Casos de prueba'", "'## Otra cosa'"),
            "proposal-review requires",
        ),
        (
            proposal_script().replace("> \"$file\"", "| cat > /dev/null"),
            "approved write_scope",
        ),
    ] {
        let project = Project::new(true);
        project.grok(&script);
        let plan = project.plan(
            "personalizado",
            json!([specify("tarea-a", json!([]), "propuesta-a.md")]),
            json!({}),
        );
        let run = project.run(&plan);
        assert_eq!(run.status.code(), Some(1), "{run:?}");
        assert!(stderr(&run).contains(expected), "{expected}: {run:?}");
        assert!(project.evidence().is_empty());
        assert_eq!(project.worktrees(), 1);
    }
}

fn set(value: &mut Value, pointer: &str, new: Value) {
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("{pointer}")) = new;
}

#[test]
fn resume_rejects_any_evidence_that_is_not_the_recorded_one() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let plan = project.plan(
        "personalizado",
        json!([specify("tarea-a", json!([]), "propuesta-a.md")]),
        json!({}),
    );
    assert_eq!(project.run(&plan).status.code(), Some(0));
    let run_id = project.status()["tasks"]["tarea-a"]["run_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let evidence_path = project
        .repo
        .join(format!(".machineroom/evidence/{run_id}.json"));
    let status_path = project.repo.join(".machineroom/status.yaml");
    let evidence_bytes = fs::read(&evidence_path).unwrap();
    let status_bytes = fs::read(&status_path).unwrap();
    let evidence: Value = serde_json::from_slice(&evidence_bytes).unwrap();
    let status = project.status();

    let edits: Vec<(&str, Value, &str)> = vec![
        ("/outcome", json!("failed"), "inconsistent receipt"),
        ("/target", json!("/elsewhere"), "inconsistent receipt"),
        ("/plan_id", json!("otro"), "inconsistent receipt"),
        ("/input_digest", json!("short"), "inconsistent receipt"),
        (
            "/output_digest",
            json!("0".repeat(64)),
            "inconsistent receipt",
        ),
        (
            "/skill",
            json!("role-back"),
            "does not match operation skill",
        ),
        ("/verifications", json!([]), "verifications required"),
        ("/verifications/0/ok", json!(true), "succeeded"),
        ("/artifacts", json!([]), "expected a receipt-bound patch"),
        (
            "/artifacts/0/path",
            json!("README.md"),
            "invalid receipt-bound evidence artifact",
        ),
        (
            "/artifacts/0/path",
            evidence["artifacts"][1]["path"].clone(),
            "duplicate receipt-bound",
        ),
        (
            "/artifacts/0/sha256",
            json!("0".repeat(64)),
            "artifact content mismatch",
        ),
    ];
    for (pointer, value, expected) in edits {
        let mut changed = evidence.clone();
        set(&mut changed, pointer, value);
        fs::write(&evidence_path, changed.to_string()).unwrap();
        let run = project.run(&plan);
        let text = format!("{}{}", stderr(&run), String::from_utf8_lossy(&run.stdout));
        assert!(text.contains(expected), "{pointer}: {run:?}");
        let code = if expected == "succeeded" { 0 } else { 2 };
        assert_eq!(run.status.code(), Some(code), "{pointer}: {run:?}");
        assert_eq!(project.worktrees(), 1, "{pointer}: leaked a worktree");
    }
    fs::remove_file(&evidence_path).unwrap();
    assert!(stderr(&project.run(&plan)).contains("missing receipt-bound evidence"));
    fs::write(&evidence_path, &evidence_bytes).unwrap();

    for (value, expected) in [
        (json!("../../etc/passwd"), "invalid stored evidence run ID"),
        (
            json!("00000000-0000-4000-8000-000000000000"),
            "missing receipt-bound evidence",
        ),
    ] {
        let mut changed = status.clone();
        set(&mut changed, "/tasks/tarea-a/run_id", value);
        fs::write(&status_path, changed.to_string()).unwrap();
        let run = project.run(&plan);
        assert!(stderr(&run).contains(expected), "{run:?}");
    }
    fs::write(&status_path, &status_bytes).unwrap();

    // The files behind the receipt are bound too.
    for index in 0..3 {
        let file = project
            .repo
            .join(evidence["artifacts"][index]["path"].as_str().unwrap());
        let original = fs::read(&file).unwrap();
        fs::write(&file, b"altered").unwrap();
        let run = project.run(&plan);
        assert_eq!(run.status.code(), Some(2), "{run:?}");
        assert!(
            stderr(&run).contains("artifact content mismatch"),
            "{run:?}"
        );
        fs::write(&file, original).unwrap();
    }
    assert_eq!(project.run(&plan).status.code(), Some(0));
    assert_eq!(project.worktrees(), 1);
}

#[test]
fn malformed_plans_are_rejected_before_any_write() {
    let project = Project::new(false);
    project.grok(proposal_script());
    let base = json!([specify("tarea-a", json!([]), "a.md")]);
    let cases = [
        ("/schema_version", json!(2), "unsupported saved plan"),
        ("/plan_id", json!("Mal Id"), "invalid plan_id"),
        (
            "/base_revision",
            json!("main"),
            "invalid plan base_revision",
        ),
        ("/base_revision", json!("0".repeat(40)), "ha cambiado"),
        ("/tasks", json!([]), "at least one task"),
        ("/tasks/0/id", json!("../x"), "invalid task id"),
        ("/tasks/0/id", json!(7), "missing or invalid id"),
        ("/tasks/0/phase", json!("LATER"), "invalid task phase"),
        (
            "/tasks/0/operation",
            json!("rm -rf"),
            "invalid task operation",
        ),
        (
            "/tasks/0/write_scope",
            json!(["../a"]),
            "invalid write_scope path",
        ),
        (
            "/tasks/0/write_scope",
            json!([".git/config"]),
            "invalid write_scope path",
        ),
        (
            "/tasks/0/read_scope",
            json!(["/etc"]),
            "invalid read_scope path",
        ),
        ("/tasks/0/read_scope", json!([1]), "non-string read_scope"),
        (
            "/tasks/0/verification",
            json!([]),
            "verification list is empty",
        ),
        ("/tasks/0/on_failure", json!("retry"), "invalid on_failure"),
        ("/tasks/0/depends_on", json!(["otra"]), "unknown dependency"),
        (
            "/tasks/0/depends_on",
            json!(["tarea-a"]),
            "dependency cycle",
        ),
        ("/tasks", json!([base[0], base[0]]), "duplicate task id"),
    ];
    for (pointer, value, expected) in cases {
        let path = project.plan("personalizado", base.clone(), json!({}));
        let mut plan: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        set(&mut plan["tasks"], pointer, value);
        fs::write(&path, plan.to_string()).unwrap();
        let run = project.run(&path);
        assert_eq!(run.status.code(), Some(2), "{pointer}: {run:?}");
        assert!(stderr(&run).contains(expected), "{pointer}: {run:?}");
    }
    assert!(!project.repo.join(".machineroom").exists());
}

#[test]
fn preflight_blocks_what_the_native_route_cannot_prove() {
    let project = Project::new(false);
    project.grok(proposal_script());
    let cases = [
        ("/operation", json!("desconocida"), "no está registrada"),
        ("/phase", json!("VALIDATE"), "no puede completar la fase"),
        ("/write_scope", json!([]), "no declara write_scope"),
        (
            "/verification",
            json!(["staged-paths"]),
            "verificación requerida",
        ),
    ];
    for (pointer, value, expected) in cases {
        let mut task = specify("tarea-a", json!([]), "a.md");
        set(&mut task, pointer, value);
        let run = project.run(&project.plan("personalizado", json!([task]), json!({})));
        assert_eq!(run.status.code(), Some(3), "{pointer}: {run:?}");
        assert!(stderr(&run).contains(expected), "{pointer}: {run:?}");
    }
    let tasks = json!([specify("tarea-a", json!([]), "a.md")]);
    let run = project.run(&project.plan("x", tasks.clone(), json!({"harness": "codex"})));
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    assert!(stderr(&run).contains("no disponible para codex"));
    fs::remove_file(project.bin.join("grok")).unwrap();
    let run = project.run(&project.plan("x", tasks, json!({})));
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    assert!(stderr(&run).contains("binario de grok-build no disponible"));
    assert!(!project.repo.join(".machineroom").exists());
}

fn reviewed(project: &Project) -> PathBuf {
    let path = project.temp.path().join("reviewed.json");
    let _ = fs::remove_file(&path);
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["plan", "prepara un cambio con pruebas", "--repo"])
        .arg(&project.repo)
        .arg("--out")
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    path
}

#[test]
fn reviewed_plan_runs_once_and_then_resumes_from_its_receipt() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let plan = reviewed(&project);
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let report = summary(&run);
    assert_eq!(report["outcome"], "pass");
    let evidence = project.evidence();
    assert_eq!(evidence.len(), 1);
    assert_eq!(evidence[0]["run_id"], report["results"][0]["run_id"]);
    assert_eq!(evidence[0]["artifacts"].as_array().unwrap().len(), 4);
    assert!(!project.repo.join("propuesta-de-cambio.md").exists());
    assert_eq!(project.worktrees(), 1);

    project.grok("#!/bin/sh\nexit 42\n");
    let resumed = project.run(&plan);
    assert_eq!(resumed.status.code(), Some(0), "{resumed:?}");
    assert_eq!(summary(&resumed), json!({"outcome": "pass", "results": []}));

    let patch = evidence[0]["artifacts"][0]["path"].as_str().unwrap();
    fs::write(project.repo.join(patch), b"altered").unwrap();
    let altered = project.run(&plan);
    assert_eq!(altered.status.code(), Some(2), "{altered:?}");
    assert!(stderr(&altered).contains("artifact content mismatch"));
}

#[test]
fn reviewed_plan_records_each_failure_and_repeats_its_verdict() {
    let bad = proposal_script().replace("'## Alcance'", "'## Otra'");
    let cancelled = "#!/bin/sh\nprintf '%s\\n' '{\"type\":\"end\",\"stopReason\":\"cancelled\"}'\n";
    for (script, state) in [
        ("#!/bin/sh\nexit 42\n", "failed"),
        (bad.as_str(), "failed"),
        (cancelled, "cancelled"),
    ] {
        let project = Project::new(true);
        project.grok(script);
        let plan = reviewed(&project);
        for _ in 0..2 {
            let run = project.run(&plan);
            assert_eq!(run.status.code(), Some(1), "{run:?}");
            assert_eq!(summary(&run)["outcome"], state, "{run:?}");
            assert_eq!(project.status()["tasks"]["preparar-cambio"]["state"], state);
            assert!(project.evidence().is_empty());
            assert_eq!(project.worktrees(), 1);
        }
    }
}

#[test]
fn reviewed_plan_blocks_an_interrupted_or_concurrent_run() {
    let project = Project::new(true);
    project.grok("#!/bin/sh\nexec /usr/bin/sleep 30\n");
    let plan = reviewed(&project);
    let mut child = project
        .command(&plan)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while project.status()["tasks"]["preparar-cambio"]["state"] != "running" {
        assert!(Instant::now() < deadline, "the task never started");
        thread::sleep(Duration::from_millis(20));
    }
    let concurrent = project.run(&plan);
    assert_eq!(concurrent.status.code(), Some(3), "{concurrent:?}");
    assert!(stderr(&concurrent).contains("ya hay una ejecución"));

    // A killed run cannot record its end; the next one refuses to guess.
    child.kill().unwrap();
    child.wait().unwrap();
    let next = project.run(&plan);
    assert_eq!(next.status.code(), Some(3), "{next:?}");
    assert_eq!(summary(&next)["outcome"], "blocked");
    assert!(
        project.status()["tasks"]["preparar-cambio"]["detail"]
            .as_str()
            .unwrap()
            .contains("interrupted run")
    );
}

#[test]
fn reviewed_plan_needs_its_agent_and_its_saved_document() {
    let project = Project::new(true);
    let plan = reviewed(&project);
    let missing = project.run(&plan);
    assert_eq!(missing.status.code(), Some(3), "{missing:?}");
    assert!(stderr(&missing).contains("binario de grok-build no disponible"));

    project.grok(proposal_script());
    let document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    let id = document["tasks"]["plan_id"].as_str().unwrap();
    let plans = project.repo.join(".machineroom/plans");
    fs::create_dir(&plans).unwrap();
    let saved = plans.join(format!("{id}.md"));
    for (text, expected) in [
        ("# Propuesta\n", "plan existente distinto"),
        ("```yaml aw-plan\na: 1\n", "unterminated"),
        (
            "```yaml aw-plan\na: 1\n```\n```yaml aw-plan\na: 1\n```\n",
            "exactly one",
        ),
    ] {
        fs::write(&saved, text).unwrap();
        let run = project.run(&plan);
        assert_eq!(run.status.code(), Some(2), "{run:?}");
        assert!(stderr(&run).contains(expected), "{run:?}");
    }
    let mut codex = document;
    codex["harness"] = json!("codex");
    fs::write(&plan, codex.to_string()).unwrap();
    let run = project.run(&plan);
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    assert!(stderr(&run).contains("no disponible para codex"));
}

#[test]
fn plan_command_explains_why_it_cannot_generate_a_plan() {
    let project = Project::new(false);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mr"))
            .arg("plan")
            .args(args)
            .current_dir(&project.repo)
            .output()
            .unwrap()
    };
    let vague = run(&["hola"]);
    assert_eq!(vague.status.code(), Some(3), "{vague:?}");
    let both = run(&["prepara un cambio para codex y opencode"]);
    assert_eq!(both.status.code(), Some(3), "{both:?}");
    assert!(stderr(&both).contains("--harness"));
    let named = run(&["prepara un cambio para opencode"]);
    assert_eq!(summary(&named)["harness"], "opencode");
    let unknown = run(&["prepara un cambio", "--harness", "claude-code"]);
    assert_ne!(unknown.status.code(), Some(0), "{unknown:?}");
    assert!(stderr(&unknown).contains("claude-code"), "{unknown:?}");
    assert!(!stderr(&unknown).contains("ha cambiado"), "{unknown:?}");
    for args in [
        &["prepara un cambio", "--repo"][..],
        &["prepara un cambio", "--otra", "x"],
        &["prepara un cambio", "--repo", ".", "--repo", "."],
        &[],
    ] {
        assert_eq!(run(args).status.code(), Some(2), "{args:?}");
    }
    assert_eq!(run(&["--help"]).status.code(), Some(0));
    // An existing file is never replaced.
    let out = project.temp.path().join("out.json");
    fs::write(&out, "mine").unwrap();
    let taken = run(&["prepara un cambio", "--out", out.to_str().unwrap()]);
    assert_eq!(taken.status.code(), Some(2), "{taken:?}");
    assert_eq!(fs::read_to_string(&out).unwrap(), "mine");
}

fn close(project: &Project, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["plan", "close", "--repo"])
        .arg(&project.repo)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn closing_a_finished_plan_lets_the_project_run_another() {
    let project = Project::new(true);
    project.grok(proposal_script());
    let status_path = project.repo.join(".machineroom/status.yaml");
    let before = fs::read(&status_path).unwrap();
    let none = close(&project, &[]);
    assert_eq!(none.status.code(), Some(3), "{none:?}");
    assert!(stderr(&none).contains("ningún plan activo"));
    assert_eq!(fs::read(&status_path).unwrap(), before);

    let tasks = json!([specify("tarea-a", json!([]), "propuesta-a.md")]);
    assert_eq!(
        project
            .run(&project.plan("x", tasks, json!({})))
            .status
            .code(),
        Some(0)
    );
    let second = reviewed(&project);
    let refused = project.run(&second);
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    assert!(stderr(&refused).contains("mr plan close"), "{refused:?}");

    let closed = close(&project, &[]);
    assert_eq!(closed.status.code(), Some(0), "{closed:?}");
    assert_eq!(summary(&closed)["plan"]["plan_id"], "cambio-fixture");
    let status = project.status();
    assert!(status["active_plan"].is_null());
    assert_eq!(status["tasks"], json!({}));
    assert_eq!(
        status["closed_plans"][0]["tasks"],
        json!({"tarea-a": "succeeded"})
    );
    // Closing discards no proof of the finished work.
    assert_eq!(status["task_receipts"].as_object().unwrap().len(), 1);
    assert_eq!(project.evidence().len(), 1);
    let dry = promote(&project, &[]);
    assert_eq!(dry.status.code(), Some(0), "{dry:?}");

    let run = project.run(&second);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    assert_eq!(project.evidence().len(), 2);
    assert_eq!(close(&project, &[]).status.code(), Some(0));
    assert_eq!(
        project.status()["closed_plans"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn closing_an_unfinished_plan_needs_force_and_no_live_run() {
    let project = Project::new(true);
    project.grok("#!/bin/sh\nexec /usr/bin/sleep 30\n");
    let plan = reviewed(&project);
    let mut child = project
        .command(&plan)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while project.status()["tasks"]["preparar-cambio"]["state"] != "running" {
        assert!(Instant::now() < deadline, "the task never started");
        thread::sleep(Duration::from_millis(20));
    }
    let live = close(&project, &["--force"]);
    assert_eq!(live.status.code(), Some(3), "{live:?}");
    assert!(stderr(&live).contains("ya hay una ejecución"));
    let signal = unsafe { libc::kill(i32::try_from(child.id()).unwrap(), libc::SIGTERM) };
    assert_eq!(signal, 0);
    child.wait().unwrap();

    let before = project.status();
    let unfinished = close(&project, &[]);
    assert_eq!(unfinished.status.code(), Some(3), "{unfinished:?}");
    assert!(stderr(&unfinished).contains("preparar-cambio (cancelled)"));
    assert_eq!(project.status(), before);
    assert_eq!(close(&project, &["--force"]).status.code(), Some(0));

    // The same plan can start over once closed.
    project.grok(proposal_script());
    let again = project.run(&plan);
    assert_eq!(again.status.code(), Some(0), "{again:?}");
    for args in [
        &["--repo", "."][..],
        &["--force", "--force"],
        &["--otra"],
        &["--repo"],
    ] {
        assert_eq!(close(&project, args).status.code(), Some(2), "{args:?}");
    }
    assert_eq!(close(&project, &["--help"]).status.code(), Some(0));
}

#[test]
fn closing_never_creates_project_state() {
    let project = Project::new(false);
    assert_eq!(close(&project, &[]).status.code(), Some(3));
    assert!(!project.repo.join(".machineroom").exists());
}

fn promote(project: &Project, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mr"))
        .args(["promote", "--repo"])
        .arg(&project.repo)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn every_kind_of_finished_run_can_be_promoted() {
    let explicit = Project::new(true);
    explicit.grok(proposal_script());
    let plan = explicit.plan(
        "x",
        json!([
            specify("tarea-a", json!([]), "propuesta-a.md"),
            specify("tarea-b", json!(["tarea-a"]), "propuesta-b.md"),
        ]),
        json!({}),
    );
    let prepared = Project::new(true);
    prepared.grok(proposal_script());
    let saved = reviewed(&prepared);
    for (project, plan, files) in [
        (&explicit, &plan, &["propuesta-a.md", "propuesta-b.md"][..]),
        (&prepared, &saved, &["propuesta-de-cambio.md"][..]),
    ] {
        let run = project.run(plan);
        assert_eq!(run.status.code(), Some(0), "{run:?}");
        assert_eq!(integrated(project)[0]["schema_version"], 1);
        let dry = promote(project, &[]);
        assert_eq!(dry.status.code(), Some(0), "{dry:?}");
        assert!(files.iter().all(|file| !project.repo.join(file).exists()));
        let applied = promote(project, &["--apply"]);
        assert_eq!(applied.status.code(), Some(0), "{applied:?}");
        assert!(files.iter().all(|file| project.repo.join(file).is_file()));
    }
}

#[test]
fn promote_reads_runs_saved_without_a_schema_version_but_no_other_version() {
    let project = Project::new(true);
    project.grok(proposal_script());
    assert_eq!(project.run(&reviewed(&project)).status.code(), Some(0));
    let path = fs::read_dir(project.repo.join(".machineroom/runs"))
        .unwrap()
        .map(|entry| entry.unwrap().path().join("integrated.manifest.json"))
        .find(|path| path.is_file())
        .unwrap();
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["schema_version"] = json!(2);
    fs::write(&path, manifest.to_string()).unwrap();
    assert!(stderr(&promote(&project, &[])).contains("unsupported integrated manifest schema"));
    manifest.as_object_mut().unwrap().remove("schema_version");
    fs::write(&path, manifest.to_string()).unwrap();
    let dry = promote(&project, &[]);
    assert_eq!(dry.status.code(), Some(0), "{dry:?}");
}
