use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{AuditEvent, CheckStateFooter, TelemetrySink, TraceSpan};

pub use crate::core::footer::{
    apply_pagination_state, check_report_to_envelope, render_agent_json, render_tty_footer,
    render_tty_hud, render_tty_screen, resolve_pagination_policy, screen_to_envelope,
    status_for_exit_code, strip_ansi_escapes, PaginationResolution, ScreenPayload, TelemetryError,
};
pub use crate::core::sarif::render_sarif_2_1_0;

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
