use std::path::PathBuf;

use kernel_ir::idl::telemetry::{AuditEvent, CheckStateFooter, TelemetrySink, TraceSpan};

pub use crate::core::footer::{status_for_exit_code, TelemetryError};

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
}

impl TelemetrySink for JsonlTelemetrySink {
    fn record_span(&self, _span: TraceSpan) {}

    fn record_audit(&self, _event: AuditEvent) {}
}
