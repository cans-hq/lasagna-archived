use std::path::{Path, PathBuf};

use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
use kernel_ir::idl::telemetry::{
    CheckStateFooter, LasagnaAgentScreenEnvelope, PaginationResolution, PaginationState,
    ScreenId, TelemetryError,
};

#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}

impl JsonlTelemetrySink {
    pub fn new(_audit_log_path: PathBuf) -> Self {
        todo!("construct JsonlTelemetrySink")
    }

    pub fn new_trace_id() -> [u8; 16] {
        todo!("generate UUIDv7 trace_id")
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

    pub fn footer_target_is_stderr(_format: &str, _is_file_sink: bool) -> bool {
        todo!("resolve footer sink target")
    }

    pub fn resolve_pagination(
        _page: u32,
        _limit: Option<u32>,
        _total_pages: u32,
        _total_items: u32,
        _format: &str,
        _is_file_sink: bool,
        _cfg: &PaginationConfig,
    ) -> PaginationResolution {
        todo!("resolve pagination policy")
    }

    pub fn apply_pagination(_state: &mut Option<PaginationState>, _res: &PaginationResolution) {
        todo!("apply pagination state")
    }

    pub fn render_check_output(
        _report: &CheckReport,
        _screen_id: ScreenId,
        _format: &str,
        _taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        todo!("render CheckReport in tty/agent-json/sarif")
    }

    pub fn render_screen_output(
        _payload: &ScreenPayload<'_>,
        _command: &str,
        _screen_id: ScreenId,
        _format: &str,
    ) -> Result<String, TelemetryError> {
        todo!("render ScreenPayload in tty/agent-json")
    }

    pub fn render_envelope_output(
        _envelope: &LasagnaAgentScreenEnvelope,
        _format: &str,
    ) -> Result<String, TelemetryError> {
        todo!("render LasagnaAgentScreenEnvelope")
    }

    pub fn render_footer(_footer_val: &CheckStateFooter) -> String {
        todo!("render TTY state footer")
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
