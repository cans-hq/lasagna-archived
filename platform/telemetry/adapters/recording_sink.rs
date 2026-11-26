//! In-memory recording telemetry sink for contract verification and fakes
//! (`RecordingTelemetrySink`). Storage is a pair of `Mutex<Vec<..>>` buffers;
//! lock poisoning degrades to a skipped record (never a panic) so the sink
//! honors the no-panic adapter law even under a panicking sibling thread.

use std::sync::Mutex;

use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};

#[derive(Default)]
pub struct RecordingTelemetrySink {
    spans: Mutex<Vec<TraceSpan>>,
    audits: Mutex<Vec<AuditEvent>>,
}

impl RecordingTelemetrySink {
    pub fn span_count(&self) -> usize {
        self.spans.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    pub fn audit_count(&self) -> usize {
        self.audits.lock().map(|guard| guard.len()).unwrap_or(0)
    }
}

impl TelemetrySink for RecordingTelemetrySink {
    fn record_span(&self, span: TraceSpan) {
        if let Ok(mut guard) = self.spans.lock() {
            guard.push(span);
        }
    }

    fn record_audit(&self, event: AuditEvent) {
        if let Ok(mut guard) = self.audits.lock() {
            guard.push(event);
        }
    }
}
