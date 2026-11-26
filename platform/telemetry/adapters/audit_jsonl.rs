//! JSONL audit-log telemetry sink (the IO half of `platform/telemetry`).
//!
//! Adapter laws: bounded operations (single record append, single report
//! write), full error propagation via `Result` (no `unwrap`/`expect`/panic),
//! and zero debug noise. All rendering decisions live in the pure `core/`
//! module and are only orchestrated here.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
use kernel_ir::idl::telemetry::{
    CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution, PaginationState,
    ScreenId, TelemetryError,
};

/// Command label stamped onto check envelopes rendered by this sink.
const CHECK_COMMAND: &str = "lasagna check";

/// Newline-delimited JSON telemetry sink writing to the configured audit log
/// (`.lasagna/audit/events.jsonl` in the default deployment).
#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}

impl JsonlTelemetrySink {
    /// Construct the sink. No IO happens here: parent directories are created
    /// lazily on the first record append so construction stays side-effect
    /// free and bounded.
    pub fn new(audit_log_path: PathBuf) -> Self {
        Self { audit_log_path }
    }

    /// Generate a fresh UUIDv7 trace id (128-bit, time-ordered).
    pub fn new_trace_id() -> [u8; 16] {
        uuid::Uuid::now_v7().into_bytes()
    }

    /// Render the `CheckStateFooter` for emission. The pure renderer lives in
    /// `core/footer.rs`; this adapter surface exists so sinks can route it
    /// (stdout vs stderr per `footer_target_is_stderr`).
    pub fn emit_footer(&self, footer: &CheckStateFooter) -> Result<String, TelemetryError> {
        Ok(crate::core::footer::render_tty_footer(footer))
    }

    /// Strip ANSI (optional), bound the payload to `max_bytes` (truncating on
    /// a UTF-8 char boundary), and persist the report file.
    ///
    /// * `atomic` → write to `.{name}.{pid}.tmp`, `sync_all`, then `rename`.
    /// * `create_parents` → `create_dir_all` on the parent directory.
    ///
    /// Returns `Ok(true)` when the content was truncated to fit `max_bytes`
    /// (the caller marks the artifact `"truncated": true` and emits the WARN
    /// per the §9.3 sink table), `Ok(false)` when written whole.
    pub fn write_report_atomic(
        path: &Path,
        content: &str,
        strip_ansi: bool,
        atomic: bool,
        create_parents: bool,
        max_bytes: u64,
    ) -> Result<bool, TelemetryError> {
        let mut rendered = if strip_ansi {
            crate::core::footer::strip_ansi_escapes(content)
        } else {
            content.to_string()
        };

        // Size ceiling: truncate cleanly on a char boundary (≤ 3 step-backs
        // for valid UTF-8), flag the truncation, never change the exit code.
        let mut truncated = false;
        if max_bytes > 0 && rendered.len() as u64 > max_bytes {
            let mut cut = if max_bytes > usize::MAX as u64 {
                usize::MAX
            } else {
                max_bytes as usize
            };
            if cut > rendered.len() {
                cut = rendered.len();
            }
            while cut > 0 && !rendered.is_char_boundary(cut) {
                cut -= 1;
            }
            rendered.truncate(cut);
            truncated = true;
        }

        if create_parents {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                }
            }
        }

        if atomic {
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "report".to_string());
            let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
            {
                let mut file = std::fs::File::create(&tmp)
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                file.write_all(rendered.as_bytes())
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                file.sync_all()
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
            }
            if let Err(e) = std::fs::rename(&tmp, path) {
                // Best-effort cleanup of the orphaned temp file; the rename
                // failure itself is the propagated governance fault.
                let _ = std::fs::remove_file(&tmp);
                return Err(TelemetryError::IoFault(e.to_string()));
            }
        } else {
            std::fs::write(path, rendered.as_bytes())
                .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        }

        Ok(truncated)
    }

    /// Resolve the state-footer sink target per §4.0.3: stderr whenever a file
    /// sink is active or the format is `agent-json`/`sarif`; stdout only for
    /// `tty` on stdout.
    pub fn footer_target_is_stderr(format: &str, is_file_sink: bool) -> bool {
        if is_file_sink {
            return true;
        }
        let normalized = format.trim().to_ascii_lowercase();
        normalized == "agent-json" || normalized == "sarif"
    }

    pub fn resolve_pagination(
        page: u32,
        limit: Option<u32>,
        total_pages: u32,
        total_items: u32,
        format: &str,
        is_file_sink: bool,
        cfg: &PaginationConfig,
    ) -> PaginationResolution {
        crate::core::footer::resolve_pagination_policy(
            page,
            limit,
            total_pages,
            total_items,
            format,
            is_file_sink,
            cfg,
        )
    }

    pub fn apply_pagination(state: &mut Option<PaginationState>, res: &PaginationResolution) {
        crate::core::footer::apply_pagination_state(state, res);
    }

    /// Render a `CheckReport` in the requested format (`tty` | `agent-json` |
    /// `sarif`). SARIF receives the report's diagnostic page as its full
    /// (pagination-bypassed) diagnostic set.
    pub fn render_check_output(
        report: &CheckReport,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_hud(report)),
            "agent-json" => {
                let envelope = crate::core::footer::check_report_to_envelope(
                    report,
                    CHECK_COMMAND,
                    screen_id,
                );
                crate::core::footer::render_agent_json(&envelope)
            }
            "sarif" => crate::core::sarif::render_sarif_2_1_0(
                report,
                &report.diagnostics_page.items,
                taxonomies,
            ),
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }

    /// Render a `ScreenPayload` in the requested format (`tty` | `agent-json`).
    /// SARIF is check-only by contract, so requesting it for a non-check
    /// screen is an explicit `NotImplemented` policy refusal.
    pub fn render_screen_output(
        payload: &ScreenPayload<'_>,
        command: &str,
        screen_id: ScreenId,
        format: &str,
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_screen(payload)),
            "agent-json" => {
                let envelope =
                    crate::core::footer::screen_to_envelope(payload, command, screen_id);
                crate::core::footer::render_agent_json(&envelope)
            }
            "sarif" => Err(TelemetryError::NotImplemented),
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }

    /// Render a `LasagnaAgentScreenEnvelope` in the requested format
    /// (`tty` | `agent-json`); SARIF has no envelope projection.
    pub fn render_envelope_output(
        envelope: &LasagnaAgentScreenEnvelope,
        format: &str,
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_envelope(envelope)),
            "agent-json" => crate::core::footer::render_agent_json(envelope),
            "sarif" => Err(TelemetryError::NotImplemented),
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }

    pub fn render_footer(footer_val: &CheckStateFooter) -> String {
        crate::core::footer::render_tty_footer(footer_val)
    }

    /// Serialize one record as a single JSON line and append it to the audit
    /// log (creating parent directories on first use). Bounded: one record,
    /// one open, one write. Errors propagate as `TelemetryError`.
    fn append_jsonl<T: serde::Serialize>(&self, record: &T) -> Result<(), TelemetryError> {
        let mut line = serde_json::to_string(record)
            .map_err(|e| TelemetryError::SerializationFault(e.to_string()))?;
        line.push('\n');

        if let Some(parent) = self.audit_log_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
            }
        }

        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_log_path)
            .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        file.write_all(line.as_bytes())
            .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        Ok(())
    }
}

impl TelemetrySink for JsonlTelemetrySink {
    /// Record a trace span into the audit log. The `TelemetrySink` trait is
    /// fire-and-forget (unit return), so the append result is explicitly
    /// discarded here — audit-log drain integrity is enforced at CLI exit,
    /// and this adapter never panics or prints noise on IO faults.
    fn record_span(&self, span: TraceSpan) {
        let _ = self.append_jsonl(&span);
    }

    /// Record an audit event (non-repudiation ledger row) into the audit log.
    fn record_audit(&self, event: AuditEvent) {
        let _ = self.append_jsonl(&event);
    }
}

fn normalize_format(format: &str) -> String {
    format.trim().to_ascii_lowercase()
}
