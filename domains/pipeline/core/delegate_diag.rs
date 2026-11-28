// lasagna-ignore: ctx-bpe/token-budget (reason: delegate diagnostics core module behind the frozen pipeline layout; split blocked until P4, until: P4, approved_by: p3-remediation)
//! Structured compiler-delegate output parsing (P3 WO A1 task 5): the
//! L4 delegate runner used to collapse every failing delegate into one
//! coarse `COMPILER_DELEGATE_FAULT` on `spec.cwd` — no file, no span, no
//! code. This module parses the mainstream delegates' own structured
//! output (cargo's `--message-format=json` rustc diagnostics, `tsc`
//! positions, `go vet` positions, staticcheck's `-f json`, mypy's
//! `file:line: level:` lines, ruff's `file:line:col: CODE msg`) into
//! per-location entries the pipeline maps to real `Diagnostic`s. Pure
//! text analysis only (the adapters own all I/O).

/// Maximum structured entries surfaced per failing delegate run: enough
/// for every mainstream compiler's error head, bounded for chatty ones.
const MAX_ENTRIES: usize = 40;

/// Message cap per entry — long rendered rustc diagnostics keep their
/// head, not their tail.
const MAX_MESSAGE_CHARS: usize = 600;

/// One structured delegate diagnostic: a real location plus the
/// compiler's own classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegateDiagEntry {
    /// Path as the delegate printed it (relative to the spec cwd).
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub is_error: bool,
    /// Compiler diagnostic code (`E0308`, `TS2322`, `F401`, `SA1000`...).
    pub code: String,
    pub message: String,
}

/// Parse a failing delegate's stdout/stderr into structured entries,
/// keyed by the delegate program. Cargo and staticcheck emit JSON lines;
/// tsc, go, mypy and ruff emit position-annotated text. Whichever stream
/// yields entries wins (delegates pick one); an unrecognized program
/// yields nothing and the caller keeps its coarse fallback.
pub fn parse_delegate_diagnostics(
    program: &str,
    stdout: &[u8],
    stderr: &[u8],
) -> Vec<DelegateDiagEntry> {
    let stdout_text = String::from_utf8_lossy(stdout);
    let stderr_text = String::from_utf8_lossy(stderr);
    let mut entries = match program {
        "cargo" => parse_cargo_json(&stdout_text).or_else(|| parse_cargo_json(&stderr_text)),
        "staticcheck" => parse_staticcheck_json(&stdout_text).or_else(|| parse_staticcheck_json(&stderr_text)),
        "tsc" => parse_tsc_text(&stdout_text).or_else(|| parse_tsc_text(&stderr_text)),
        "go" => parse_go_text(&stderr_text).or_else(|| parse_go_text(&stdout_text)),
        "mypy" => parse_mypy_text(&stdout_text).or_else(|| parse_mypy_text(&stderr_text)),
        "ruff" => parse_ruff_text(&stdout_text).or_else(|| parse_ruff_text(&stderr_text)),
        _ => None,
    }
    .unwrap_or_default();
    if entries.len() > MAX_ENTRIES {
        entries.truncate(MAX_ENTRIES);
    }
    for entry in &mut entries {
        if entry.message.chars().count() > MAX_MESSAGE_CHARS {
            entry.message = truncate_chars_head(&entry.message, MAX_MESSAGE_CHARS);
        }
    }
    entries
}

fn truncate_chars_head(text: &str, max_chars: usize) -> String {
    let head: String = text.chars().take(max_chars).collect();
    format!("{head}…")
}

fn capped(s: &str) -> String {
    s.trim().to_string()
}

/// cargo/rustc `--message-format=json`: one JSON object per line; the
/// `compiler-message` reasons carry the diagnostic (level, code, spans).
fn parse_cargo_json(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            // Non-JSON stdout (compiler crashed early): not structured.
            if !out.is_empty() {
                continue;
            }
            return None;
        };
        if value.get("reason").and_then(|r| r.as_str()) != Some("compiler-message") {
            continue;
        }
        let Some(message) = value.get("message") else { continue };
        let level = message
            .get("level")
            .and_then(|l| l.as_str())
            .unwrap_or("error");
        let is_error = level == "error"
            || level == "error: internal compiler error"
            || level == "fatal error";
        let code = message
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(|c| c.as_str())
            .unwrap_or_default()
            .to_string();
        let rendered = message
            .get("rendered")
            .and_then(|r| r.as_str())
            .map(capped)
            .unwrap_or_else(|| {
                message
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(capped)
                    .unwrap_or_default()
            });
        let span = message
            .get("spans")
            .and_then(|spans| spans.as_array())
            .and_then(|spans| {
                spans.iter().find(|span| {
                    span.get("file_name").and_then(|f| f.as_str()).is_some_and(|f| {
                        !f.is_empty() && f.ends_with(".rs")
                    })
                })
            });
        let (file, line, col) = match span {
            Some(span) => (
                span.get("file_name")
                    .and_then(|f| f.as_str())
                    .unwrap_or_default()
                    .to_string(),
                span.get("line_start").and_then(|l| l.as_u64()).unwrap_or(0) as u32,
                span.get("column_start").and_then(|c| c.as_u64()).unwrap_or(0) as u32,
            ),
            None => continue,
        };
        out.push(DelegateDiagEntry {
            file,
            line,
            col,
            is_error,
            code,
            message: rendered,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// staticcheck `-f json`: one object per line with explicit
/// file/line/column/code/severity fields.
fn parse_staticcheck_json(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            if !out.is_empty() {
                continue;
            }
            return None;
        };
        let Some(file) = value.get("file").and_then(|f| f.as_str()) else {
            continue;
        };
        if file.is_empty() {
            continue;
        }
        out.push(DelegateDiagEntry {
            file: file.to_string(),
            line: value.get("line").and_then(|l| l.as_u64()).unwrap_or(0) as u32,
            col: value.get("column").and_then(|c| c.as_u64()).unwrap_or(0) as u32,
            is_error: value
                .get("severity")
                .and_then(|s| s.as_str())
                .map(|s| s == "error" || s.is_empty())
                .unwrap_or(true),
            code: value
                .get("code")
                .and_then(|c| c.as_str())
                .unwrap_or_default()
                .to_string(),
            message: value
                .get("message")
                .and_then(|m| m.as_str())
                .map(capped)
                .unwrap_or_default(),
        });
    }
    (!out.is_empty()).then_some(out)
}

/// tsc: `src/foo.ts(12,5): error TS2322: message`.
fn parse_tsc_text(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((file_part, rest)) = line.split_once('(') else { continue };
        let file = file_part.trim();
        if file.is_empty() || file.contains(' ') || !file.ends_with(".ts") && !file.ends_with(".tsx") {
            continue;
        }
        let Some(close) = rest.find(')') else { continue };
        let positions = &rest[..close];
        let Some((line_no, col)) = positions.split_once(',') else { continue };
        let (Ok(line_no), Ok(col)) = (line_no.trim().parse::<u32>(), col.trim().parse::<u32>())
        else {
            continue;
        };
        // `): error TS2322: message` — level and code ride the first
        // `: `-terminated segment after the closing paren.
        let tail = rest[close + 1..]
            .trim()
            .trim_start_matches(':')
            .trim();
        let Some(idx) = tail.find(": ") else { continue };
        let level_and_code = tail[..idx].trim();
        let message = &tail[idx + 2..];
        let mut words = level_and_code.split_whitespace();
        let Some(level) = words.next() else { continue };
        if level != "error" && level != "warning" {
            continue;
        }
        let code = words.next().unwrap_or_default();
        out.push(DelegateDiagEntry {
            file: file.to_string(),
            line: line_no,
            col,
            is_error: level == "error",
            code: code.to_string(),
            message: capped(message),
        });
    }
    (!out.is_empty()).then_some(out)
}

/// go vet / go build: `./pkg/file.go:12:3: message` (column optional).
fn parse_go_text(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let mut parts = trimmed.splitn(2, ".go:");
        let Some(file) = parts.next() else { continue };
        if file.is_empty() || file.contains(' ') {
            continue;
        }
        let file = format!("{file}.go");
        let Some(rest) = parts.next() else { continue };
        let mut numbers = rest.splitn(2, ':');
        let Some(Ok(line_no)) = numbers.next().map(|n| n.trim().parse::<u32>()) else {
            continue;
        };
        let tail = numbers.next().unwrap_or_default();
        let (col, message) = match tail.find(':') {
            Some(idx) => {
                let col = tail[..idx].trim().parse::<u32>().unwrap_or(0);
                (col, &tail[idx + 1..])
            }
            None => (0, tail),
        };
        if message.trim().is_empty() {
            continue;
        }
        out.push(DelegateDiagEntry {
            file,
            line: line_no,
            col,
            is_error: !trimmed.contains(": warning:"),
            code: String::new(),
            message: capped(message),
        });
    }
    (!out.is_empty()).then_some(out)
}

/// mypy: `pkg/module.py:12: error: message`.
fn parse_mypy_text(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        // mypy lines are `file:line: level: message`; skip its banners.
        let Some((head, tail)) = line.split_once(".py:") else { continue };
        if head.is_empty() || head.contains(' ') {
            continue;
        }
        let mut numbers = tail.splitn(2, ':');
        let Some(Ok(line_no)) = numbers.next().map(|n| n.trim().parse::<u32>()) else {
            continue;
        };
        let rest = numbers.next().unwrap_or_default();
        let (level, message) = match rest.find(": ") {
            Some(idx) => (rest[..idx].trim(), &rest[idx + 2..]),
            None => continue,
        };
        if !matches!(level, "error" | "warning" | "note") {
            continue;
        }
        out.push(DelegateDiagEntry {
            file: format!("{head}.py"),
            line: line_no,
            col: 0,
            is_error: level == "error",
            code: String::new(),
            message: capped(message),
        });
    }
    (!out.is_empty()).then_some(out)
}

/// ruff: `path/to/file.py:81:1: F401 [*] message`.
fn parse_ruff_text(text: &str) -> Option<Vec<DelegateDiagEntry>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((head, tail)) = line.split_once(".py:") else { continue };
        if head.is_empty() || head.contains(' ') {
            continue;
        }
        let mut numbers = tail.splitn(2, ':');
        let Some(Ok(line_no)) = numbers.next().map(|n| n.trim().parse::<u32>()) else {
            continue;
        };
        let rest = numbers.next().unwrap_or_default();
        let mut rest_parts = rest.splitn(2, ':');
        let Some(Ok(col)) = rest_parts.next().map(|c| c.trim().parse::<u32>()) else {
            continue;
        };
        let tail = rest_parts.next().unwrap_or_default();
        let code = tail.split_whitespace().next().unwrap_or_default().to_string();
        let message = tail
            .strip_prefix(&code)
            .unwrap_or(tail)
            .trim_start_matches("[*]")
            .trim();
        if message.is_empty() {
            continue;
        }
        out.push(DelegateDiagEntry {
            file: format!("{head}.py"),
            line: line_no,
            col,
            is_error: true,
            code,
            message: capped(message),
        });
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_json_lines_parse_to_spans() {
        let stdout = concat!(
            r#"{"reason":"compiler-message","message":{"level":"error","code":{"code":"E0308"},"message":"mismatched types","rendered":"error[E0308]: mismatched types\n","spans":[{"file_name":"src/lib.rs","line_start":27,"column_start":9}]}}"#,
            "\n",
            r#"{"reason":"build-script-executed","message":null}"#,
            "\n",
        );
        let entries = parse_delegate_diagnostics("cargo", stdout.as_bytes(), b"");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file, "src/lib.rs");
        assert_eq!(entries[0].line, 27);
        assert_eq!(entries[0].col, 9);
        assert_eq!(entries[0].code, "E0308");
        assert!(entries[0].is_error);
    }

    #[test]
    fn tsc_positions_parse() {
        let stdout = "src/foo.ts(12,5): error TS2322: Type 'number' is not assignable to type 'string'.\n";
        let entries = parse_delegate_diagnostics("tsc", stdout.as_bytes(), b"");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file, "src/foo.ts");
        assert_eq!(entries[0].line, 12);
        assert_eq!(entries[0].col, 5);
        assert_eq!(entries[0].code, "TS2322");
    }

    #[test]
    fn go_positions_parse_with_column() {
        let stderr = "./pkg/file.go:12:3: undefined: Foo\n# pkg/bar\n./pkg/bar.go:4:1: missing return\n";
        let entries = parse_delegate_diagnostics("go", b"", stderr.as_bytes());
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file, "./pkg/file.go");
        assert_eq!(entries[0].line, 12);
        assert_eq!(entries[0].col, 3);
        assert!(entries[0].message.contains("undefined"));
    }

    #[test]
    fn mypy_lines_parse() {
        let stdout = "pkg/module.py:12: error: Incompatible types (found \"int\", expected \"str\")\n";
        let entries = parse_delegate_diagnostics("mypy", stdout.as_bytes(), b"");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file, "pkg/module.py");
        assert_eq!(entries[0].line, 12);
        assert!(entries[0].is_error);
    }

    #[test]
    fn staticcheck_json_parses() {
        let stdout = r#"{"code":"SA1000","severity":"","file":"pkg/file.go","line":3,"column":1,"message":"invalid comparison"}"#;
        let entries = parse_delegate_diagnostics("staticcheck", stdout.as_bytes(), b"");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].code, "SA1000");
        assert_eq!(entries[0].file, "pkg/file.go");
    }

    #[test]
    fn unknown_programs_yield_nothing() {
        assert!(parse_delegate_diagnostics("nonesuch", b"boom", b"").is_empty());
    }

    #[test]
    fn ruff_positions_parse() {
        let stdout = "scripts/bad.py:81:1: F401 [*] 'os' imported but unused\n";
        let entries = parse_delegate_diagnostics("ruff", stdout.as_bytes(), b"");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].code, "F401");
        assert_eq!(entries[0].line, 81);
        assert_eq!(entries[0].col, 1);
    }
}
