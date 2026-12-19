use super::{Bundle, push_artifact, push_loss};
use crate::Result;
use std::fs;
use std::path::Path;

const SOURCE: &str = "docs/contracts/execution-contract.md";
const CURSOR_DESCRIPTION: &str = "Enforce machineroom execution contract in Cursor — mutations only through tools/execution and run_registered, evidence-bound gates, and explicit operator consent for host-mutating skills";

pub fn render(root: &Path, bundle: &mut Bundle) -> Result<()> {
    let mut body = fs::read_to_string(root.join(SOURCE))?;
    if body.starts_with("---\n") {
        return Err(format!("{SOURCE} must not carry client frontmatter").into());
    }
    if !body.ends_with('\n') {
        body.push('\n');
    }
    let cursor =
        format!("---\ndescription: {CURSOR_DESCRIPTION}\nalwaysApply: true\n---\n\n{body}");
    push_artifact(
        bundle,
        ".cursor/rules/machineroom.mdc",
        cursor.into_bytes(),
        "cursor",
        "rules",
    );
    push_artifact(
        bundle,
        ".claude/rules/machineroom.md",
        body.clone().into_bytes(),
        "claude-code",
        "rules",
    );
    push_artifact(
        bundle,
        ".grok/rules/machineroom.md",
        body.clone().into_bytes(),
        "grok-tui",
        "rules",
    );
    push_artifact(
        bundle,
        "rendered/claude-code/rules/machineroom.md",
        body.clone().into_bytes(),
        "claude-code",
        "rules",
    );
    push_artifact(
        bundle,
        "rendered/grok-tui/rules/machineroom.md",
        body.clone().into_bytes(),
        "grok-tui",
        "rules",
    );
    push_artifact(
        bundle,
        "rendered/grok-agents-window/rules/machineroom.md",
        body.clone().into_bytes(),
        "grok-agents-window",
        "rules",
    );
    push_artifact(
        bundle,
        "rendered/cursor/rules/machineroom.mdc",
        format!("---\ndescription: {CURSOR_DESCRIPTION}\nalwaysApply: true\n---\n\n{body}")
            .into_bytes(),
        "cursor",
        "rules",
    );
    push_loss(
        bundle,
        "codex",
        "rules",
        "alwaysApply",
        "Codex has no versioned always-on rule file; the contract stays in AGENTS.md pointers",
    );
    push_loss(
        bundle,
        "opencode",
        "rules",
        "alwaysApply",
        "OpenCode has no versioned always-on rule file in this repository",
    );
    Ok(())
}
