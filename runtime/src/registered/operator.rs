use crate::Result;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

enum Scope {
    System,
    UserCache,
    SnapshotStore,
    GitRepository,
    PublicationDestination,
}

impl Scope {
    fn classify(operation: &str, profile: &str, effect: &str) -> Result<Self> {
        match (profile, effect, operation) {
            ("operator-host", "write-workspace", "create_snapshot") => Ok(Self::SnapshotStore),
            ("operator-host", "write-workspace", "hygiene") => Ok(Self::GitRepository),
            ("operator-host", "mutate-host", "clean_userspace_caches") => Ok(Self::UserCache),
            ("operator-host", "mutate-host", _) => Ok(Self::System),
            ("operator-external", "communicate-external", "publish") => {
                Ok(Self::PublicationDestination)
            }
            _ => Err("operation has no matching operator profile".into()),
        }
    }

    fn id(&self) -> &'static str {
        match self {
            Self::System => "local-system",
            Self::UserCache => "user-cache",
            Self::SnapshotStore => "snapshot-store",
            Self::GitRepository => "git-repository",
            Self::PublicationDestination => "publication-destination",
        }
    }

    fn verify_target(&self) -> &'static str {
        match self {
            Self::System => {
                "Bind the host identity and the exact filesystem paths or system services to the approval."
            }
            Self::UserCache => {
                "Bind the account identity and its resolved cache directory to the approval."
            }
            Self::SnapshotStore => {
                "Bind the snapshot sources and the designated store, then verify the completed snapshot."
            }
            Self::GitRepository => {
                "Bind the repository identity and the exact refs or worktrees authorized for the operation."
            }
            Self::PublicationDestination => {
                "Bind the authorized destination and the exact artifact digest to the approval."
            }
        }
    }
}

pub(super) fn preflight(operation: &str, profile: &str, spec: &Value) -> Result<Value> {
    if spec["id"] != operation || spec["approval_required"] != true {
        return Err("operator policy requires a matching operation and explicit approval".into());
    }
    let effect = spec["effect"].as_str().ok_or("missing operator effect")?;
    let scope = Scope::classify(operation, profile, effect)?;
    let snapshot = match spec.get("snapshot_required") {
        Some(Value::Bool(true)) => "verified-existing",
        None | Some(Value::Bool(false)) if matches!(scope, Scope::SnapshotStore) => {
            "create-verified"
        }
        None | Some(Value::Bool(false)) => "not-required",
        _ => return Err("invalid snapshot requirement in operator policy".into()),
    };
    let recovery = match spec["recovery_required"].as_bool() {
        Some(true) => "verified-plan",
        Some(false) => "not-required",
        None => return Err("invalid recovery requirement in operator policy".into()),
    };
    let timeout = match spec.get("timeout_seconds") {
        Some(value) => value
            .as_u64()
            .filter(|seconds| *seconds > 0)
            .ok_or("invalid timeout in operator policy")?,
        None => 60,
    };

    // This fingerprint identifies the declaration. Execution approval still needs
    // a trusted operator decision bound to the concrete target and effects.
    let mut report = json!({
        "schema_version": 1,
        "operation_id": operation,
        "effect": effect,
        "profile": profile,
        "scope": scope.id(),
        "timeout_seconds": timeout,
        "requirements": {
            "approval": "unverified",
            "snapshot": snapshot,
            "recovery": recovery,
            "destination": "explicit-and-verified",
        },
    });
    if matches!(scope, Scope::PublicationDestination) {
        report["requirements"]["artifact"] = json!("verified-digest");
    }
    let mut checks = vec![scope.verify_target()];
    if snapshot == "verified-existing" {
        checks
            .push("Verify that the snapshot belongs to the target and covers the planned changes.");
    }
    if recovery == "verified-plan" {
        checks.push("Verify the recovery plan against the approved target before execution.");
    }
    report["required_checks"] = json!(checks);
    let digest = Sha256::digest(serde_json::to_vec(&report)?);
    report["policy_digest"] = json!(format!("{digest:x}"));
    report["outcome"] = json!("blocked");
    report["executor_available"] = json!(false);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_entry_cannot_disable_operator_approval() {
        let invalid = json!({
            "id": "install", "effect": "mutate-host", "approval_required": false,
            "snapshot_required": true, "recovery_required": true,
        });
        assert!(preflight("install", "operator-host", &invalid).is_err());
    }

    #[test]
    fn invalid_registry_requirements_fail_closed() {
        let mut spec = json!({
            "id": "publish", "effect": "communicate-external", "approval_required": true,
            "snapshot_required": "yes", "recovery_required": false,
        });
        assert!(preflight("publish", "operator-external", &spec).is_err());
        spec["snapshot_required"] = json!(false);
        assert!(preflight("publish", "operator-host", &spec).is_err());
        assert!(preflight("publish", "operator-external", &spec).is_ok());
    }
}
