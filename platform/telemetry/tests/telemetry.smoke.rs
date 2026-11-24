use std::collections::BTreeMap;

use kernel_ir::idl::telemetry::{FooterStatus, TelemetrySink, TraceSpan};
use platform_telemetry::adapters::audit_jsonl::{status_for_exit_code, JsonlTelemetrySink};
use platform_telemetry::adapters::recording_sink::RecordingTelemetrySink;

#[test]
fn sink_records_spans_and_maps_exit_codes() {
    assert_eq!(status_for_exit_code(0), FooterStatus::Pass);
    assert_eq!(status_for_exit_code(6), FooterStatus::ScopeViolation);
    assert_eq!(status_for_exit_code(7), FooterStatus::InternalFault);

    let sink = RecordingTelemetrySink::default();
    sink.record_span(TraceSpan {
        trace_id: JsonlTelemetrySink::new_trace_id(),
        span_id: [1u8; 8],
        parent_span_id: None,
        operation: "smoke.check".to_string(),
        start_ns: 0,
        duration_ns: 10,
        attributes: BTreeMap::new(),
    });
    assert_eq!(sink.span_count(), 1);
    assert_eq!(sink.audit_count(), 0);
}
