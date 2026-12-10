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
