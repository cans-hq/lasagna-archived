//! Shared inline-pragma field grammar (P3 WO A1 task 5): the verbatim
//! `pragma_text` scanner previously carried byte-identical by the four
//! `lang-*` crates (the DAG law forbids binding `lang-*` crates
//! together, so each language crate used to carry a private copy). The
//! scanner itself is language-neutral — only the comment syntax differs
//! per language, so each `lang-*` caller passes just its line-comment
//! prefix and keeps ownership of nothing else.
//!
//! This module is I/O-free pure text analysis (plugin-abi contract law).

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{InlinePragma, LineColSpan};

pub const INVALID_PRAGMA_RULE_ID: &str = "pipeline/invalid-pragma";

/// Language-neutral comment-line pragma extraction: every line whose
/// trimmed form starts with `comment_prefix` (e.g. `"//"` for
/// Rust/TypeScript/Go, `"#"` for Python) is scanned for stub-horizon and
/// ignore-style pragmas. Malformed shapes yield `pipeline/invalid-pragma`
/// entries against `fallback_until`.
pub fn extract_inline_pragmas(
    source: &str,
    comment_prefix: &str,
    fallback_until: &PhaseId,
) -> Vec<InlinePragma> {
    let mut pragmas = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with(comment_prefix) {
            continue;
        }
        let span = LineColSpan {
            start_line: (index + 1) as u32,
            start_col: 1,
            end_line: (index + 1) as u32,
            end_col: line.chars().count() as u32 + 1,
        };
        pragmas.extend(scan_pragma_line(trimmed, &span, fallback_until));
    }
    pragmas
}

/// Parse one comment line's pragma payload. `trimmed` is the full comment
/// line (comment marker included); anything but the stub-horizon and
/// ignore-style pragma shapes yields nothing, malformed shapes yield an
/// `pipeline/invalid-pragma` entry against `fallback_until`.
pub fn scan_pragma_line(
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fallback() -> PhaseId {
        PhaseId("P1".to_string())
    }

    #[test]
    fn scans_stub_until_horizon() {
        let pragmas = extract_inline_pragmas("// stub-until: P4\nfn f() {}\n", "//", &fallback());
        assert_eq!(pragmas.len(), 1);
        assert_eq!(pragmas[0].rule_id, "stub-until");
        assert_eq!(pragmas[0].until.0, "P4");
    }

    #[test]
    fn honors_only_the_given_comment_prefix() {
        // Python `#` comments must be skipped when the caller owns `//`.
        let pragmas = extract_inline_pragmas("# stub-until: P4\n// stub-until: P3\n", "//", &fallback());
        assert_eq!(pragmas.len(), 1);
        assert_eq!(pragmas[0].until.0, "P3");
    }

    #[test]
    fn malformed_fields_surface_invalid_pragma() {
        let pragmas = extract_inline_pragmas(
            "// lasagna-ignore: some-rule (until: P3)\n",
            "//",
            &fallback(),
        );
        assert_eq!(pragmas.len(), 1);
        assert_eq!(pragmas[0].rule_id, INVALID_PRAGMA_RULE_ID);
        assert_eq!(pragmas[0].until.0, "P1");
    }

    #[test]
    fn field_split_respects_nested_parens() {
        let pragmas = extract_inline_pragmas(
            "// lasagna-ignore: r (reason: f(a, b), until: P2, approved_by: x)\n",
            "//",
            &fallback(),
        );
        assert_eq!(pragmas.len(), 1);
        assert_eq!(pragmas[0].reason, "f(a, b)");
        assert_eq!(pragmas[0].approved_by.as_deref(), Some("x"));
    }
}
