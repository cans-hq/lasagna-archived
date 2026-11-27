

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{
    Diagnostic, LasagnaAgentScreenEnvelope, PipelineLayer, ScreenItemKind, Severity, TelemetryError,
};
use serde_json::{json, Map, Value};

/// Per-rule governance taxonomy mappings, driven by rule metadata (the
/// `taxonomies` fields Agent 3 adds to `plugins/rule-*/assets/rules.json`).
/// Each list holds taxonomy ids for one rule, e.g. `CWE-79`, SOC2 `CC6.1`,
/// ISO 27001 `A.12.6.1`. They surface as `tool.driver.taxa` descriptors
/// and as `results[].taxa` references on every finding of the rule.
#[derive(Debug, Clone, Default)]
pub struct RuleTaxonomy {
    pub cwe: Vec<String>,
    pub soc2: Vec<String>,
    pub iso27001: Vec<String>,
}

impl RuleTaxonomy {
    /// `(taxonomy, id)` pairs in a fixed order, deduplicated by the caller.
    pub fn entries(&self) -> Vec<(&'static str, &str)> {
        let mut out: Vec<(&'static str, &str)> = Vec::new();
        for id in &self.cwe {
            out.push(("CWE", id.as_str()));
        }
        for id in &self.soc2 {
            out.push(("SOC2", id.as_str()));
        }
        for id in &self.iso27001 {
            out.push(("ISO27001", id.as_str()));
        }
        out
    }
}

/// Distinct `(taxonomy, id)` pairs referenced by any rule in the run,
/// sorted for deterministic output.
fn referenced_taxa(rule_taxa: &BTreeMap<String, RuleTaxonomy>) -> Vec<(String, String)> {
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for taxonomy in rule_taxa.values() {
        for (name, id) in taxonomy.entries() {
            seen.insert((name.to_string(), id.to_string()));
        }
    }
    seen.into_iter().collect()
}

fn build_sarif_doc(
    exit_code: u8,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
    extra_properties: Option<Map<String, Value>>,
) -> Result<String, TelemetryError> {
    build_sarif_doc_with_rule_taxa(exit_code, all_diagnostics, taxonomies, extra_properties, &BTreeMap::new())
}

fn build_sarif_doc_with_rule_taxa(
    exit_code: u8,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
    extra_properties: Option<Map<String, Value>>,
    rule_taxa: &BTreeMap<String, RuleTaxonomy>,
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
    let results: Vec<Value> = all_diagnostics
        .iter()
        .map(|d| sarif_result_with_taxa(d, rule_taxa.get(&d.rule_id)))
        .collect();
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
    // `tool.driver.taxa` carries one descriptor per governance taxonomy id
    // referenced by any rule's metadata, plus the legacy per-taxonomy
    // descriptors for the requested taxonomy names.
    let mut taxa: Vec<Value> = referenced_taxa(rule_taxa)
        .into_iter()
        .map(|(taxonomy, id)| {
            json!({
                "id": id,
                "name": format!("{taxonomy} {id}"),
                "fullDescription": {
                    "text": format!("lasagna maps rule findings into {taxonomy} {id}")
                },
            })
        })
        .collect();
    if !taxonomies.is_empty() {
        taxa.extend(taxonomies.iter().map(|t| {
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
        }));
    }
    if !taxa.is_empty() {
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

/// SARIF with per-rule taxonomy mappings: `rule_taxa` maps `rule_id` to its
/// CWE/SOC2/ISO27001 ids, which land in `tool.driver.taxa` and in each
/// matching finding's `results[].taxa`. Rules without an entry keep the
/// plain shape from `render_sarif_2_1_0`.
pub fn render_sarif_2_1_0_with_taxa(
    report: &CheckReport,
    all_diagnostics: &[Diagnostic],
    taxonomies: &[String],
    rule_taxa: &BTreeMap<String, RuleTaxonomy>,
) -> Result<String, TelemetryError> {
    build_sarif_doc_with_rule_taxa(report.exit_code, all_diagnostics, taxonomies, None, rule_taxa)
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

/// Envelope SARIF with per-rule taxonomy mappings (see
/// `render_sarif_2_1_0_with_taxa`).
pub fn render_envelope_sarif_2_1_0_with_taxa(
    envelope: &LasagnaAgentScreenEnvelope,
    taxonomies: &[String],
    rule_taxa: &BTreeMap<String, RuleTaxonomy>,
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
    build_sarif_doc_with_rule_taxa(envelope.exit_code, &diagnostics, taxonomies, Some(extra), rule_taxa)
}
fn sarif_result_with_taxa(d: &Diagnostic, taxonomy: Option<&RuleTaxonomy>) -> Value {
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
    let mut result = json!({
        "ruleId": d.rule_id,
        "level": level,
        "message": { "text": d.message },
        "locations": [ { "physicalLocation": Value::Object(physical) } ],
        "properties": Value::Object(properties),
    });
    // Per-rule taxonomy references: one `reportingDescriptorReference` per
    // mapped id, deduplicated and sorted. Rules without metadata emit no
    // `taxa` key, keeping the plain shape.
    if let Some(taxonomy) = taxonomy {
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for (_, id) in taxonomy.entries() {
            if !id.is_empty() {
                ids.insert(id);
            }
        }
        if !ids.is_empty() {
            let taxa: Vec<Value> = ids
                .into_iter()
                .map(|id| {
                    json!({
                        "id": id,
                        "toolComponent": { "name": "lasagna" },
                    })
                })
                .collect();
            if let Some(object) = result.as_object_mut() {
                object.insert("taxa".to_string(), Value::Array(taxa));
            }
        }
    }
    result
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
