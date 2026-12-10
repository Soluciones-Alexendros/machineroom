use super::{artifact_records, string};
use crate::{Result, registered::REGISTRY};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Resolve an operation and its owning tool from the execution registry.
pub(crate) fn resolve_operation(operation: &str) -> Result<(Value, Value)> {
    let registry: Value = yaml_serde::from_str(REGISTRY)?;
    registry["tools"]
        .as_array()
        .ok_or("invalid execution registry")?
        .iter()
        .filter_map(|tool| Some((tool, tool["operations"].as_array()?)))
        .flat_map(|(tool, operations)| operations.iter().map(move |spec| (tool, spec)))
        .find(|(_, spec)| spec["id"] == operation)
        .map(|(tool, spec)| (tool.clone(), spec.clone()))
        .ok_or_else(|| format!("unknown execution operation: {operation}").into())
}

pub(crate) fn validate_completion(request: &Value) -> Result<Value> {
    let phase = string(request, "phase")?;
    let operation = string(request, "operation_id")?;
    let (tool, spec) = resolve_operation(operation)
        .map_err(|_| format!("evidence operation {operation:?} cannot complete phase {phase}"))?;
    if !spec["completion_phases"]
        .as_array()
        .is_some_and(|phases| phases.iter().any(|entry| entry == phase))
    {
        return Err(
            format!("evidence operation {operation:?} cannot complete phase {phase}").into(),
        );
    }

    if request["skill"] != tool["skill"] {
        return Err(format!(
            "evidence skill {} does not match operation skill {}",
            request["skill"], tool["skill"]
        )
        .into());
    }

    let verifications = request["verifications"]
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or("evidence verifications required and non-empty for complete")?;
    let passed: BTreeSet<_> = verifications
        .iter()
        .filter(|entry| entry["ok"] == true)
        .filter_map(|entry| entry["kind"].as_str())
        .collect();
    let missing: BTreeSet<_> = spec["required_verifications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|kind| !passed.contains(kind))
        .collect();
    if !missing.is_empty() {
        return Err(format!("evidence missing required verifications: {missing:?}").into());
    }
    Ok(Value::Null)
}

pub(super) fn artifact_digest(request: &Value) -> Result<Value> {
    let records = artifact_records(request)?;
    Ok(Value::String(artifact_records_digest(&records)?))
}

pub(crate) fn artifact_records_digest(records: &Value) -> Result<String> {
    let items = records
        .as_array()
        .ok_or("evidence records must be a list")?;
    let sorted_keys: Vec<_> = items
        .iter()
        .map(|record| {
            record
                .as_object()
                .map(|entry| entry.iter().collect::<BTreeMap<_, _>>())
                .ok_or("evidence record must be an object")
        })
        .collect::<std::result::Result<_, _>>()?;
    canonical_digest(&serde_json::to_string(&sorted_keys)?)
}

pub(super) fn canonical_digest(json: &str) -> Result<String> {
    // Historical receipts hash Python's compact JSON with ensure_ascii=True.
    let mut ascii = String::with_capacity(json.len());
    for ch in json.chars() {
        if ch < '\u{7f}' {
            ascii.push(ch);
        } else {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(ascii, "\\u{unit:04x}")?;
            }
        }
    }
    Ok(format!("{:x}", Sha256::digest(ascii)))
}
