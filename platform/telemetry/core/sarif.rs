//! SARIF 2.1.0 emitter (pure, deterministic).
//!
//! Builds a single flat `runs[0]` document from the full (unpaginated — SARIF
//! bypasses pagination per §4.0.2) diagnostic set, with:
//!
//! * `$schema` pinned to the SARIF 2.1.0 schemastore document,
//! * `version` fixed to `"2.1.0"`,
//! * `tool.driver` = `lasagna` (version from the crate manifest, a
//!   compile-time constant — no runtime clock/env access),
//! * `tool.driver.rules[]` deduplicated in first-appearance order,
//! * governance taxonomies (`CWE` / `SOC2` / `ISO27001`) surfaced as
//!   `tool.driver.taxa` reportingDescriptors (§6.5) *and* mirrored as
//!   `tool.extensions[]` tool components for 2.1.0 consumers that scan
//!   extensions only,
//! * `results[]` with `ruleId`, severity `level` mapping
//!   (Error→`"error"`, Warning→`"warning"`, Info→`"note"`), `message.text`,
//!   and `locations[0].physicalLocation` with `artifactLocation.uri` +
//!   `region.startLine`/`startColumn`,
//! * `invocations[0].exitCode`/`executionSuccessful` from the `CheckReport`
//!   (no timestamps — determinism law).
//!
//! Empty diagnostic input still renders a fully valid SARIF document with an
//! empty `results[]` array.


use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity, TelemetryError};
use serde_json::{json, Map, Value};
pub fn render_sarif_2_1_0(
    report: &CheckReport,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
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
    // §6.5 governance taxonomies as `tool.driver.taxa` (SARIF 2.1.0
    // toolComponent.taxa reportingDescriptors: CWE / SOC2 / ISO27001).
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
                "executionSuccessful": report.exit_code == 0,
                "exitCode": report.exit_code,
            }
        ],
        "columnKind": "unicodeCodePoints",
        "results": results,
    });
    let doc = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [run],
    });
    serde_json::to_string_pretty(&doc)
        .map_err(|e| TelemetryError::SerializationFault(e.to_string()))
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
