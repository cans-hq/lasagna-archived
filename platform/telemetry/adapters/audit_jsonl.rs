use std::path::{Path, PathBuf};

use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::telemetry::{
    AuditEvent, CheckReport, CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution,
    PaginationState, ScreenId, ScreenPayload, TelemetryError, TelemetrySink, TraceSpan,
};

use crate::core::{footer, sarif};

#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}

impl JsonlTelemetrySink {
    pub fn new(audit_log_path: PathBuf) -> Self {
        Self { audit_log_path }
    }

    pub fn new_trace_id() -> [u8; 16] {
        *uuid::Uuid::now_v7().as_bytes()
    }

    pub fn emit_footer(&self, _footer: &CheckStateFooter) -> Result<String, TelemetryError> {
        Err(TelemetryError::NotImplemented)
    }

    pub fn write_report_atomic(
        _path: &Path,
        _content: &str,
        _strip_ansi: bool,
        _atomic: bool,
        _create_parents: bool,
        _max_bytes: u64,
    ) -> Result<bool, TelemetryError> {
        todo!("strip ANSI, bound size, and atomically persist report file")
    }

    pub fn footer_target_is_stderr(format: &str, is_file_sink: bool) -> bool {
        is_file_sink || format == "agent-json" || format == "sarif"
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
        footer::resolve_pagination_policy(page, limit, total_pages, total_items, format, is_file_sink, cfg)
    }

    pub fn apply_pagination(state: &mut Option<PaginationState>, res: &PaginationResolution) {
        footer::apply_pagination_state(state, res);
    }

    pub fn render_check_output(
        report: &CheckReport,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        match format {
            "agent-json" => {
                let env = footer::check_report_to_envelope(report, "lasagna check", screen_id);
                footer::render_agent_json(&env)
            }
            "sarif" => sarif::render_sarif_2_1_0(report, &report.diagnostics_page.items, taxonomies),
            _ => Ok(footer::render_tty_hud(report)),
        }
    }

    pub fn render_screen_output(
        payload: &ScreenPayload<'_>,
        command: &str,
        screen_id: ScreenId,
        format: &str,
    ) -> Result<String, TelemetryError> {
        match format {
            "agent-json" => {
                let env = footer::screen_to_envelope(payload, command, screen_id);
                footer::render_agent_json(&env)
            }
            _ => Ok(footer::render_tty_screen(payload)),
        }
    }

    pub fn render_envelope_output(
        envelope: &LasagnaAgentScreenEnvelope,
        format: &str,
    ) -> Result<String, TelemetryError> {
        match format {
            "agent-json" => footer::render_agent_json(envelope),
            _ => Ok(footer::render_tty_envelope(envelope)),
        }
    }

    pub fn render_footer(footer_val: &CheckStateFooter) -> String {
        footer::render_tty_footer(footer_val)
    }

    fn append_jsonl<T: serde::Serialize>(&self, _record: &T) {
        todo!("append serialized record to JSONL audit log")
    }
}

impl TelemetrySink for JsonlTelemetrySink {
    fn record_span(&self, _span: TraceSpan) {
        todo!("record trace span into audit sink")
    }

    fn record_audit(&self, _event: AuditEvent) {
        todo!("record audit event into audit sink")
    }
}
