use std::sync::Mutex;

use kernel_ir::idl::telemetry::{AuditEvent, TelemetrySink, TraceSpan};

#[derive(Default)]
pub struct RecordingTelemetrySink {
    spans: Mutex<Vec<TraceSpan>>,
    audits: Mutex<Vec<AuditEvent>>,
}

impl RecordingTelemetrySink {
    pub fn span_count(&self) -> usize {
        todo!("count recorded spans")
    }

    pub fn audit_count(&self) -> usize {
        todo!("count recorded audit events")
    }
}

impl TelemetrySink for RecordingTelemetrySink {
    fn record_span(&self, _span: TraceSpan) {
        todo!("record trace span in memory")
    }

    fn record_audit(&self, _event: AuditEvent) {
        todo!("record audit event in memory")
    }
}
