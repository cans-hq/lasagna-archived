

use std::path::PathBuf;

use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{
    Diagnostic, LasagnaAgentScreenEnvelope, PipelineLayer, ScreenItemKind, Severity, TelemetryError,
};
use serde_json::{json, Map, Value};

fn build_sarif_doc(
    exit_code: u8,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
    extra_properties: Option<Map<String, Value>>,
) -> Result<String, TelemetryError> {
    let mut rule_ids: Vec<&str> = Vec::new();
    for d in all_diagnostics {
        if !rule_ids.contains(&d.rule_id.as_str()) {
            rule_ids.push(d.rule_id.as_str());
        }
    }
    let rules: Vec<Value> = rule_ids
        .iter()
        .map(|id| {
            let first = all_diagnostics.iter().find(|d| d.rule_id.as_str() == *id);
            let short = first.map(|d| d.message.clone()).unwrap_or_default();
            let help = first.map(|d| d.agent_fix_hint.clone()).unwrap_or_default();
            json!({
                "id": id,
                "shortDescription": { "text": short },
                "help": { "text": help },
            })
        })
        .collect();
    let results: Vec<Value> = all_diagnostics.iter().map(sarif_result).collect();
    let extensions: Vec<Value> = taxonomies
        .iter()
        .map(|t| {
            json!({
                "name": t,
                "organization": "lasagna",
            })
        })
        .collect();
    let mut driver = Map::new();
    driver.insert("name".to_string(), json!("lasagna"));
    driver.insert("version".to_string(), json!(env!("CARGO_PKG_VERSION")));
    driver.insert("rules".to_string(), Value::Array(rules));
    if !taxonomies.is_empty() {
        let taxa: Vec<Value> = taxonomies
            .iter()
            .map(|t| {
                json!({
                    "id": t,
                    "name": format!("{t} governance taxonomy"),
                    "fullDescription": {
                        "text": format!("lasagna maps {t} findings into this taxonomy")
                    },
                    "guidelines": [
                        { "id": format!("{t}-1"), "name": "architecture governance" }
                    ],
                })
            })
            .collect();
        driver.insert("taxa".to_string(), Value::Array(taxa));
    }


    let mut tool = Map::new();
    tool.insert("driver".to_string(), Value::Object(driver));
    if !extensions.is_empty() {
        tool.insert("extensions".to_string(), Value::Array(extensions));
    }
    let run = json!({
        "tool": Value::Object(tool),
        "invocations": [
            {
                "executionSuccessful": exit_code == 0,
                "exitCode": exit_code,
            }
        ],
        "columnKind": "unicodeCodePoints",
        "results": results,
    });
    let mut run_map = run.as_object().cloned().unwrap_or_default();
    if let Some(properties) = extra_properties {
        run_map.insert("properties".to_string(), Value::Object(properties));
    }
    let doc = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [Value::Object(run_map)],
    });
    serde_json::to_string_pretty(&doc)
        .map_err(|e| TelemetryError::SerializationFault(e.to_string()))
}

pub fn render_sarif_2_1_0(
    report: &CheckReport,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
) -> Result<String, TelemetryError> {
    build_sarif_doc(report.exit_code, all_diagnostics, taxonomies, None)
}

/// SARIF for screen envelopes: typed `ScreenItem::Diagnostic` rows are lifted
/// into the same SARIF 2.1.0 driver/taxonomy shape as check reports, so
/// CWE/SOC2/ISO27001 taxonomies are emitted for every screen format too.
pub fn render_envelope_sarif_2_1_0(
    envelope: &LasagnaAgentScreenEnvelope,
    taxonomies: &[String],
) -> Result<String, TelemetryError> {
    let diagnostics: Vec<Diagnostic> = envelope
        .items
        .iter()
        .filter(|item| item.kind == ScreenItemKind::Diagnostic)
        .map(|item| Diagnostic {
            rule_id: item.rule_id.clone().unwrap_or_else(|| "unknown-rule".into()),
            severity: item.severity.unwrap_or(Severity::Warning),
            domain: None,
            file: item
                .location
                .as_ref()
                .map(|loc| PathBuf::from(&loc.file))
                .unwrap_or_default(),
            span: item.location.as_ref().map(|loc| kernel_ir::idl::module_ir::LineColSpan {
                start_line: loc.line.unwrap_or(1),
                start_col: loc.col.unwrap_or(1),
                end_line: loc.line.unwrap_or(1),
                end_col: loc.col.unwrap_or(1),
            }),
            message: item.summary.clone(),
            agent_fix_hint: String::new(),
            exit_code: item.exit_code.unwrap_or(envelope.exit_code),
            pipeline_layer: item.pipeline_layer.unwrap_or(PipelineLayer::L0),
            unit: item.unit.clone(),
            phase: item.phase.clone().map(kernel_ir::idl::lifecycle::PhaseId),
            symbol: None,
            snippet: None,
            actions: Vec::new(),
        })
        .collect();
    let mut extra = Map::new();
    if let Ok(envelope_value) = serde_json::to_value(envelope) {
        extra.insert("envelope".to_string(), envelope_value);
    }
    build_sarif_doc(envelope.exit_code, &diagnostics, taxonomies, Some(extra))
}
fn sarif_result(d: &Diagnostic) -> Value {
    let level = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "note",
    };
    let mut physical = Map::new();
    physical.insert(
        "artifactLocation".to_string(),
        json!({ "uri": d.file.display().to_string() }),
    );
    if let Some(span) = &d.span {
        physical.insert(
            "region".to_string(),
            json!({
                "startLine": span.start_line,
                "startColumn": span.start_col,
            }),
        );
    }
    let mut properties = Map::new();
    properties.insert(
        "pipelineLayer".to_string(),
        json!(layer_label(d.pipeline_layer)),
    );
    properties.insert("exitCode".to_string(), json!(d.exit_code));
    if let Some(unit) = &d.unit {
        properties.insert("unit".to_string(), json!(unit));
    }
    if let Some(phase) = &d.phase {
        properties.insert("phase".to_string(), json!(phase.0));
    }
    if let Some(symbol) = &d.symbol {
        properties.insert("symbol".to_string(), json!(symbol));
    }
    json!({
        "ruleId": d.rule_id,
        "level": level,
        "message": { "text": d.message },
        "locations": [ { "physicalLocation": Value::Object(physical) } ],
        "properties": Value::Object(properties),
    })
}
fn layer_label(layer: PipelineLayer) -> &'static str {
    match layer {
        PipelineLayer::L0 => "L0",
        PipelineLayer::L1 => "L1",
        PipelineLayer::L2 => "L2",
        PipelineLayer::L3 => "L3",
        PipelineLayer::L4 => "L4",
        PipelineLayer::L5 => "L5",
        PipelineLayer::L6 => "L6",
    }
}
