use crate::Result;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod evidence;
mod handlers;

pub(super) const APPROVAL_ENV: &str = "MR_OPERATOR_APPROVAL";
/// Operator-owned secret, created 0600 under `$XDG_CONFIG_HOME/machineroom/`. The
/// approval token is HMAC-SHA256(key, plan_digest), so a published digest is never consent.
const APPROVAL_KEY_FILE: &str = "machineroom/approval.key";
const APPROVAL_KEY_MIN_BYTES: usize = 32;
const APPROVAL_KEY_MAX_BYTES: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    System,
    UserCache,
    SnapshotStore,
    GitRepository,
    PublicationDestination,
}

impl Scope {
    pub(super) fn classify(operation: &str, profile: &str, effect: &str) -> Result<Self> {
        match (profile, effect, operation) {
            ("operator-host", "write-workspace", "create_snapshot") => Ok(Self::SnapshotStore),
            ("operator-host", "write-workspace", "hygiene") => Ok(Self::GitRepository),
            ("operator-host", "mutate-host", "clean_userspace_caches") => Ok(Self::UserCache),
            ("operator-host", "mutate-host", _) => Ok(Self::System),
            ("operator-external", "communicate-external", "publish") => {
                Ok(Self::PublicationDestination)
            }
            ("", "read", "validate_snapshot") => Ok(Self::SnapshotStore),
            _ => Err("operation has no matching operator profile".into()),
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::System => "local-system",
            Self::UserCache => "user-cache",
            Self::SnapshotStore => "snapshot-store",
            Self::GitRepository => "git-repository",
            Self::PublicationDestination => "publication-destination",
        }
    }

    fn verify_target(self) -> &'static str {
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

fn context(operation: &str) -> Result<(Value, Value)> {
    let registry: Value = yaml_serde::from_str(super::REGISTRY)?;
    if registry["schema_version"] != 2 {
        return Err("native execution requires registry v2".into());
    }
    for tool in registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?
    {
        for spec in tool["operations"].as_array().into_iter().flatten() {
            if spec["id"] == operation {
                return Ok((tool.clone(), spec.clone()));
            }
        }
    }
    Err("unknown registered operation".into())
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
        "approval_env": APPROVAL_ENV,
        "requirements": {
            "approval": "explicit-plan-digest",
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
    if !handlers::available(operation) {
        checks.push(
            handlers::unavailable_reason(operation).unwrap_or(
                "No native handler is registered for this operation; run stays blocked.",
            ),
        );
    }
    report["required_checks"] = json!(checks);
    let digest = Sha256::digest(serde_json::to_vec(&report)?);
    report["policy_digest"] = json!(format!("{digest:x}"));
    report["outcome"] = json!("blocked");
    report["executor_available"] = json!(handlers::available(operation));
    // Outside the policy digest: it describes this host's setup, not the policy.
    report["approval_key"] = json!(approval_key_status());
    Ok(report)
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

fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn plan_digest(
    operation: &str,
    target: &Path,
    params: &Value,
    effect: &str,
    scope: Scope,
    timeout: u64,
) -> Result<String> {
    let payload = canonical(&json!({
        "operation_id": operation,
        "target": target,
        "params": params,
        "effect": effect,
        "scope": scope.id(),
        "timeout": timeout,
        "executor": "mr-native-operator",
        "schema_version": 1,
    }));
    Ok(sha(serde_json::to_vec(&payload)?))
}

fn uuid() -> Result<String> {
    use std::io::Read as _;
    let mut bytes = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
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

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn insufficient(token: &str) -> bool {
    matches!(
        token.trim().to_ascii_lowercase().as_str(),
        "" | "true" | "1" | "yes" | "approved" | "approved=true" | "confirm_send" | "confirm-send"
    )
}

fn approval_key_path() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?).join(".config"),
    };
    Ok(base.join(APPROVAL_KEY_FILE))
}

/// Read the operator key. Missing is `None`; a symlink, a non-regular file, a file
/// another user owns, group/world access or fewer than 32 bytes is an error, so no
/// approval can be verified against it. Opened once with `O_NOFOLLOW` and checked
/// through the same descriptor, so the file cannot be swapped between check and read.
fn read_approval_key(path: &Path) -> Result<Option<Vec<u8>>> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
            return Err(format!("approval key must not be a symlink: {}", path.display()).into());
        }
        Err(error) => return Err(error.into()),
    };
    let info = file.metadata()?;
    // SAFETY: geteuid has no preconditions and cannot fail.
    let owner = unsafe { libc::geteuid() };
    if !info.is_file() || info.mode() & 0o077 != 0 || info.uid() != owner {
        return Err(format!(
            "approval key must be a regular file you own with mode 0600: {}",
            path.display()
        )
        .into());
    }
    let key = crate::read_bounded(file, APPROVAL_KEY_MAX_BYTES)?;
    if key.len() < APPROVAL_KEY_MIN_BYTES {
        return Err("approval key is too short (32 bytes minimum)".into());
    }
    Ok(Some(key))
}

fn load_approval_key() -> Result<Option<Vec<u8>>> {
    read_approval_key(&approval_key_path()?)
}

/// Setup state of the operator key, without revealing it: `configured`, `missing` or
/// `unusable`. Reported by `mr plan-operation` so the operator can fix it beforehand.
fn approval_key_status() -> &'static str {
    match load_approval_key() {
        Ok(Some(_)) => "configured",
        Ok(None) => "missing",
        Err(_) => "unusable",
    }
}

/// HMAC-SHA256 (RFC 2104) over `sha2`, lowercase hex.
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> String {
    let mut block = [0u8; 64];
    if key.len() > block.len() {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner_pad: Vec<u8> = block.iter().map(|byte| byte ^ 0x36).collect();
    let outer_pad: Vec<u8> = block.iter().map(|byte| byte ^ 0x5c).collect();
    let inner = Sha256::new()
        .chain_update(&inner_pad)
        .chain_update(message)
        .finalize();
    format!(
        "{:x}",
        Sha256::new()
            .chain_update(&outer_pad)
            .chain_update(inner)
            .finalize()
    )
}

/// True when `token` is the HMAC of this plan digest under the operator key.
fn consent(token: &str, digest: &str, key: &[u8]) -> bool {
    let expected = hmac_sha256(key, digest.as_bytes());
    let token = token.trim().as_bytes();
    token.len() == expected.len()
        && token
            .iter()
            .zip(expected.as_bytes())
            .fold(0u8, |acc, (left, right)| acc | (left ^ right))
            == 0
}

fn approval(operation: &str, digest: &str) -> Result<Option<String>> {
    match std::env::var(APPROVAL_ENV) {
        Ok(token) if insufficient(&token) => Ok(Some(format!(
            "operator approval required: {APPROVAL_ENV} must be the operator approval token"
        ))),
        Ok(token) => match load_approval_key() {
            Ok(Some(key)) if consent(&token, digest, &key) => Ok(None),
            Ok(Some(_)) => Ok(Some(
                "operator approval token does not match the execution plan".into(),
            )),
            Ok(None) => Ok(Some(format!(
                "operator approval key is not configured: create {} (mode 0600, 32+ random bytes)",
                approval_key_path()?.display()
            ))),
            Err(error) => Ok(Some(format!("operator approval key unusable: {error}"))),
        },
        Err(std::env::VarError::NotPresent) if io::stdin().is_terminal() => {
            use std::io::Write as _;
            eprint!(
                "APPROVAL REQUIRED\n  operation: {operation}\n  digest: {digest}\nType the operation id to approve: "
            );
            io::stderr().flush()?;
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            if line.trim() == operation {
                Ok(None)
            } else {
                Ok(Some("mismatched interactive confirmation".into()))
            }
        }
        Err(std::env::VarError::NotPresent) => Ok(Some(format!(
            "operator approval required: an interactive operator confirmation, or {APPROVAL_ENV} set to the operator approval token"
        ))),
        Err(_) => Ok(Some("operator approval token is not valid UTF-8".into())),
    }
}

fn blocked(
    operation: &str,
    profile: &str,
    effect: &str,
    scope: Scope,
    digest: &str,
    detail: impl Into<String>,
) -> Value {
    json!({
        "schema_version": 1,
        "outcome": "blocked",
        "operation_id": operation,
        "effect": effect,
        "profile": if profile.is_empty() { json!(null) } else { json!(profile) },
        "scope": scope.id(),
        "plan_digest": digest,
        "executor_available": handlers::available(operation),
        "approval_env": APPROVAL_ENV,
        "detail": detail.into(),
    })
}

pub(super) fn run(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    if !params.is_object() {
        return Err("operator parameters must be an object".into());
    }
    let (_tool, spec) = context(operation)?;
    let profile = spec["sandbox"]["profile"].as_str().unwrap_or_default();
    let effect = spec["effect"].as_str().ok_or("missing operator effect")?;
    let approval_required = spec["approval_required"] == true;
    let read_only = effect == "read";
    if !read_only
        && (profile != "operator-host" && profile != "operator-external" || !approval_required)
    {
        return Err("operation has no approval-bound operator profile".into());
    }
    let scope = Scope::classify(operation, profile, effect)?;
    let repo = repo.canonicalize()?;
    if !repo.is_dir() {
        return Err("operation target must be a directory".into());
    }
    let timeout = match spec.get("timeout_seconds") {
        Some(value) => value.as_u64().filter(|seconds| *seconds > 0),
        None => Some(60),
    }
    .ok_or("invalid timeout in operator policy")?;
    let digest = plan_digest(operation, &repo, params, effect, scope, timeout)?;

    if approval_required && let Some(detail) = approval(operation, &digest)? {
        return Ok(blocked(operation, profile, effect, scope, &digest, detail));
    }
    if !handlers::available(operation) {
        return Ok(blocked(
            operation,
            profile,
            effect,
            scope,
            &digest,
            handlers::unavailable_reason(operation)
                .unwrap_or("no native host handler is registered for this operation"),
        ));
    }
    if spec["snapshot_required"] == true && operation != "create_snapshot" {
        let Some(snapshot) = params["snapshot_id"]
            .as_str()
            .filter(|text| !text.is_empty())
        else {
            return Ok(blocked(
                operation,
                profile,
                effect,
                scope,
                &digest,
                "snapshot_id required: create and verify a snapshot before this host mutation",
            ));
        };
        if let Err(error) = handlers::verify_snapshot(snapshot, params) {
            return Ok(blocked(
                operation,
                profile,
                effect,
                scope,
                &digest,
                format!("snapshot_id does not identify a verified snapshot: {error}"),
            ));
        }
    }

    let run_id = uuid()?;
    // Native handlers perform local filesystem work only. `publish` is the
    // sole networked path and the registry declares it communicate-external;
    // no other handler opens a socket or spawns a remote client.
    let output = match handlers::execute(operation, &repo, params, scope, timeout) {
        Ok(output) => output,
        Err(error) => {
            return Ok(blocked(
                operation,
                profile,
                effect,
                scope,
                &digest,
                error.to_string(),
            ));
        }
    };
    let evidence = evidence::write(evidence::WriteRequest {
        repo: &repo,
        operation,
        profile,
        effect,
        scope,
        run_id: &run_id,
        plan_digest: &digest,
        params,
        output: &output,
        completed_at: timestamp(),
    })?;
    let mut result = json!({
        "schema_version": 1,
        "outcome": "succeeded",
        "operation_id": operation,
        "effect": effect,
        "scope": scope.id(),
        "run_id": run_id,
        "plan_digest": digest,
        "evidence": evidence,
        "result": output.result,
    });
    if let Some(snapshot) = output.snapshot_id {
        result["snapshot_id"] = json!(snapshot);
    }
    Ok(result)
}

pub(super) fn verify(operation: &str, repo: &Path, params: &Value) -> Result<Value> {
    let repo = repo.canonicalize()?;
    let (_, spec) = context(operation)?;
    let profile = spec["sandbox"]["profile"].as_str().unwrap_or_default();
    let effect = spec["effect"].as_str().ok_or("missing operator effect")?;
    if effect != "read" && profile != "operator-host" && profile != "operator-external" {
        return Err("operation does not use an operator profile".into());
    }
    let run_id = params
        .as_object()
        .filter(|args| args.len() == 1)
        .and_then(|args| args.get("run_id"))
        .and_then(Value::as_str)
        .filter(|value| crate::plan_worker::receipts::uuid(value))
        .ok_or("expected only run_id for operator evidence review")?;
    let evidence = evidence::read(&repo, run_id)?;
    evidence::verify(&repo, operation, &evidence)?;
    Ok(json!({
        "outcome": "verified",
        "authorized": false,
        "operation_id": operation,
        "repo": repo,
        "run_id": run_id,
        "evidence": format!(".machineroom/evidence/{run_id}.json"),
        "target": evidence["target"],
        "plan_digest": evidence["plan_digest"],
        "input_digest": evidence["input_digest"],
        "output_digest": evidence["output_digest"],
        "artifacts": evidence["artifacts"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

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

    #[test]
    fn scope_classification_covers_host_and_publication_profiles() {
        assert_eq!(
            Scope::classify("create_snapshot", "operator-host", "write-workspace").unwrap(),
            Scope::SnapshotStore
        );
        assert_eq!(
            Scope::classify("clean_userspace_caches", "operator-host", "mutate-host").unwrap(),
            Scope::UserCache
        );
        assert_eq!(
            Scope::classify("hygiene", "operator-host", "write-workspace").unwrap(),
            Scope::GitRepository
        );
        assert_eq!(
            Scope::classify("publish", "operator-external", "communicate-external").unwrap(),
            Scope::PublicationDestination
        );
        assert!(Scope::classify("init", "workspace-init", "write-workspace").is_err());
    }

    #[test]
    fn hmac_matches_rfc_4231_vector() {
        assert_eq!(
            hmac_sha256(&[0x0b; 20], b"Hi There"),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn a_published_digest_is_never_consent() {
        let key = [7u8; 32];
        let digest = "a".repeat(64);
        assert!(!consent(&digest, &digest, &key));
        assert!(!consent(&hmac_sha256(&key, b"other-plan"), &digest, &key));
        assert!(!consent(
            &hmac_sha256(&[8u8; 32], digest.as_bytes()),
            &digest,
            &key
        ));
        assert!(consent(
            &hmac_sha256(&key, digest.as_bytes()),
            &digest,
            &key
        ));
    }

    fn key_file(dir: &Path, body: &[u8], mode: u32) -> std::path::PathBuf {
        let path = dir.join("approval.key");
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn approval_key_must_be_private_long_and_not_a_link() {
        let temp = tempfile::tempdir().unwrap();
        assert!(
            read_approval_key(&temp.path().join("absent"))
                .unwrap()
                .is_none()
        );

        let good = key_file(temp.path(), &[1u8; 32], 0o600);
        assert_eq!(read_approval_key(&good).unwrap().unwrap(), vec![1u8; 32]);

        fs::set_permissions(&good, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(
            read_approval_key(&good).is_err(),
            "group-readable key accepted"
        );

        fs::set_permissions(&good, fs::Permissions::from_mode(0o600)).unwrap();
        let link = temp.path().join("link.key");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        let error = read_approval_key(&link).unwrap_err().to_string();
        assert!(error.contains("symlink"), "{error}");

        let short_dir = temp.path().join("short");
        fs::create_dir(&short_dir).unwrap();
        let short = key_file(&short_dir, b"too-short", 0o600);
        assert!(read_approval_key(&short).is_err(), "short key accepted");

        let long_dir = temp.path().join("long");
        fs::create_dir(&long_dir).unwrap();
        let long = key_file(&long_dir, &[2u8; 4097], 0o600);
        let error = read_approval_key(&long).unwrap_err().to_string();
        assert!(error.contains("exceeds 4096 bytes"), "{error}");

        let directory = temp.path().join("not-a-file");
        fs::create_dir(&directory).unwrap();
        assert!(
            read_approval_key(&directory).is_err(),
            "directory accepted as approval key"
        );
    }

    #[test]
    fn weak_approval_tokens_are_never_consent() {
        for token in ["", "true", "1", "yes", "approved", "confirm_send"] {
            assert!(insufficient(token), "{token:?} must not approve");
        }
        assert!(!insufficient("a-plan-digest"));
    }
}
