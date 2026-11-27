//! Inline-pragma field scanner shared by this crate's language-specific
//! `extract_inline_pragmas` (the DAG law forbids binding `lang-*` crates
//! together, so each language crate carries the field grammar; only the
//! comment syntax differs per language).

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan};

pub(super) const INVALID_PRAGMA_RULE_ID: &str = "pipeline/invalid-pragma";

/// Parse one comment line's pragma payload. `trimmed` is the full comment
/// line (comment marker included); anything but the stub-horizon and
/// ignore-style pragma shapes yields nothing, malformed shapes yield an
/// `pipeline/invalid-pragma` entry against `fallback_until`.
pub(super) fn scan_pragma_line(
    trimmed: &str,
    span: &LineColSpan,
    fallback_until: &PhaseId,
) -> Vec<InlinePragma> {
    let mut pragmas = Vec::new();
    if let Some(pos) = trimmed.find("stub-until:") {
        let horizon = trimmed[pos + "stub-until:".len()..].trim();
        if phase_like(horizon) {
            pragmas.push(InlinePragma {
                rule_id: "stub-until".to_string(),
                reason: horizon.to_string(),
                until: PhaseId(horizon.to_string()),
                approved_by: None,
                span: span.clone(),
            });
        } else {
            pragmas.push(invalid_pragma(
                fallback_until,
                "stub-until pragma carries a missing or malformed phase horizon",
                span,
            ));
        }
        return pragmas;
    }
    let Some(pos) = trimmed.find("lasagna-ignore:") else {
        return pragmas;
    };
    let marker = trimmed[pos + "lasagna-ignore:".len()..].trim_start();
    let (head, fields_raw) = match marker.find('(') {
        Some(open) => (&marker[..open], marker[open..].trim()),
        None => {
            pragmas.push(invalid_pragma(
                fallback_until,
                "lasagna-ignore pragma is missing its (reason: <text>, until: P<n>) fields",
                span,
            ));
            return pragmas;
        }
    };
    let rule_id = head.trim().to_string();
    if rule_id.is_empty() || rule_id.contains(char::is_whitespace) {
        pragmas.push(invalid_pragma(
            fallback_until,
            "lasagna-ignore pragma carries an empty or malformed rule id",
            span,
        ));
        return pragmas;
    }
    let Some(fields) = fields_raw.strip_prefix('(') else {
        pragmas.push(invalid_pragma(
            fallback_until,
            "lasagna-ignore pragma fields must open with '(' after the rule id",
            span,
        ));
        return pragmas;
    };
    let Some(fields) = fields.strip_suffix(')') else {
        pragmas.push(invalid_pragma(
            fallback_until,
            "lasagna-ignore pragma fields must close with ')'",
            span,
        ));
        return pragmas;
    };
    let mut reason = String::new();
    let mut until = String::new();
    let mut approved_by: Option<String> = None;
    for field in split_pragma_fields(fields) {
        let Some((key, value)) = field.split_once(':') else { continue };
        let key = key.trim();
        let value = value.trim();
        match key {
            "reason" if !value.is_empty() => reason = value.to_string(),
            "until" if phase_like(value) => until = value.to_string(),
            "approved_by" if !value.is_empty() => approved_by = Some(value.to_string()),
            _ => {}
        }
    }
    if reason.is_empty() {
        pragmas.push(invalid_pragma(
            fallback_until,
            "lasagna-ignore pragma is missing a non-empty reason:",
            span,
        ));
        return pragmas;
    }
    if until.is_empty() {
        pragmas.push(invalid_pragma(
            fallback_until,
            "lasagna-ignore pragma is missing a phase-shaped until: (e.g. until: P4)",
            span,
        ));
        return pragmas;
    }
    pragmas.push(InlinePragma {
        rule_id,
        reason,
        until: PhaseId(until),
        approved_by,
        span: span.clone(),
    });
    pragmas
}

fn invalid_pragma(
    fallback_until: &PhaseId,
    reason: &str,
    span: &LineColSpan,
) -> InlinePragma {
    InlinePragma {
        rule_id: INVALID_PRAGMA_RULE_ID.to_string(),
        reason: reason.to_string(),
        until: fallback_until.clone(),
        approved_by: None,
        span: span.clone(),
    }
}

fn phase_like(value: &str) -> bool {
    value.len() >= 2
        && value.starts_with('P')
        && value[1..].chars().all(|c| c.is_ascii_digit())
}

fn split_pragma_fields(fields: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in fields.char_indices() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&fields[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&fields[start..]);
    out
}
