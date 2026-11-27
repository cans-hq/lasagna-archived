use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
use kernel_ir::idl::telemetry::{
    CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope, PaginationResolution, PaginationState,
    ScreenId, TelemetryError,
};
use crate::core::sarif::RuleTaxonomy;
const CHECK_COMMAND: &str = "lasagna check";
#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}




impl JsonlTelemetrySink {
    pub fn new(audit_log_path: PathBuf) -> Self {
        Self { audit_log_path }
    }
    pub fn new_trace_id() -> [u8; 16] {
        uuid::Uuid::now_v7().into_bytes()
    }
    pub fn emit_footer(&self, footer: &CheckStateFooter) -> Result<String, TelemetryError> {
        Ok(crate::core::footer::render_tty_footer(footer))
    }
    pub fn write_report_atomic(
        path: &Path,
        content: &str,
        strip_ansi: bool,
        atomic: bool,
        create_parents: bool,
        max_bytes: u64,
    ) -> Result<bool, TelemetryError> {
        let mut rendered = if strip_ansi {
            crate::core::footer::strip_ansi_escapes(content)
        } else {
            content.to_string()
        };
        let mut truncated = false;
        if max_bytes > 0 && rendered.len() as u64 > max_bytes {
            let trimmed = rendered.trim_start();
            let is_json = trimmed.starts_with('{') || trimmed.starts_with('[');
            if is_json {
                // Never wrap JSON/SARIF in a `{"truncated": true, "payload":
                // ...}` envelope: that changes the document schema and breaks
                // SARIF 2.1.0 / CheckReport consumers. Instead, parse the
                // document and drop tail items from its diagnostic arrays
                // until it fits, marking `truncated` on schemas that carry
                // the field.
                match truncate_json_report(&rendered, max_bytes) {
                    Some(shrunk) => {
                        rendered = shrunk;
                        truncated = true;
                    }
                    None => {
                        // Unparseable "JSON": treat it as plain text below
                        // (byte-truncate + marker), never an envelope.
                    }
                }
            }
            if !truncated {
                let mut cut = if max_bytes > usize::MAX as u64 {
                    usize::MAX
                } else {
                    max_bytes as usize
                };
                if cut > rendered.len() {
                    cut = rendered.len();
                }
                while cut > 0 && !rendered.is_char_boundary(cut) {
                    cut -= 1;
                }
                rendered.truncate(cut);
                rendered.push_str("\n-- lasagna: report truncated at max_bytes --\n");
                truncated = true;
            }
        }
        if create_parents {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                }
            }
        }
        if atomic {
            let parent = match path.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
                _ => PathBuf::from("."),
            };
            const MAX_RETRIES: u32 = 6;
            let mut attempt: u32 = 0;
            loop {
                let staged = (|| -> Result<(), std::io::Error> {
                    let mut tmp = tempfile::NamedTempFile::new_in(&parent)?;
                    tmp.write_all(rendered.as_bytes())?;
                    tmp.flush()?;
                    tmp.as_file().sync_all()?;
                    tmp.persist(path).map_err(|e| e.error)?;
                    Ok(())
                })();
                match staged {
                    Ok(()) => break,
                    Err(e) => {
                        attempt += 1;
                        if attempt > MAX_RETRIES || !cfg!(windows) {
                            return Err(TelemetryError::IoFault(e.to_string()));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1 << (attempt - 1).min(5)));
                    }
                }
            }
        } else {
            std::fs::write(path, rendered.as_bytes())
                .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        }
        Ok(truncated)
    }
    pub fn footer_target_is_stderr(format: &str, is_file_sink: bool) -> bool {
        if is_file_sink {
            return true;
        }
        let normalized = format.trim().to_ascii_lowercase();
        normalized == "agent-json" || normalized == "sarif"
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
        crate::core::footer::resolve_pagination_policy(
            page,
            limit,
            total_pages,
            total_items,
            format,
            is_file_sink,
            cfg,
        )
    }
    pub fn apply_pagination(state: &mut Option<PaginationState>, res: &PaginationResolution) {
        crate::core::footer::apply_pagination_state(state, res);
    }
    pub fn render_check_output(
        report: &CheckReport,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        Self::render_check_output_with_taxa(
            report,
            screen_id,
            format,
            taxonomies,
            &BTreeMap::new(),
        )
    }
    /// `render_check_output` with per-rule governance taxonomy mappings
    /// (WO Agent 4 task 1): under `--format sarif` the rule metadata lands in
    /// `tool.driver.taxa` and in each finding's `results[].taxa`; every other
    /// format is byte-identical to `render_check_output`, so existing callers
    /// (mcp-server, screen parity) stay output-parity clean.
    pub fn render_check_output_with_taxa(
        report: &CheckReport,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
        rule_taxa: &BTreeMap<String, RuleTaxonomy>,
    ) -> Result<String, TelemetryError> {
        // The 250-token state-footer budget is enforced before every
        // serialization path (agent-json included), not only inside the
        // screen-envelope builder.
        let report = crate::core::footer::enforce_state_footer_budget_report(report.clone());
        let report = &report;
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_hud(report)),
            "agent-json" => {
                let envelope = crate::core::footer::check_report_to_envelope(
                    report,
                    CHECK_COMMAND,
                    screen_id,
                );
                crate::core::footer::render_agent_json(&envelope)
            }
            "sarif" => crate::core::sarif::render_sarif_2_1_0_with_taxa(
                report,
                &report.diagnostics_page.items,
                taxonomies,
                rule_taxa,
            ),
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }
    pub fn render_screen_output(
        payload: &ScreenPayload<'_>,
        command: &str,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        Self::render_screen_output_with_taxa(payload, command, screen_id, format, taxonomies, &BTreeMap::new())
    }
    /// `render_screen_output` with per-rule governance taxonomy mappings
    /// (WO Agent 4 task 1): under `--format sarif` the envelope's diagnostics
    /// carry `tool.driver.taxa` and `results[].taxa` from the rule metadata;
    /// every other format is byte-identical to `render_screen_output`.
    pub fn render_screen_output_with_taxa(
        payload: &ScreenPayload<'_>,
        command: &str,
        screen_id: ScreenId,
        format: &str,
        taxonomies: &[String],
        rule_taxa: &BTreeMap<String, RuleTaxonomy>,
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_screen(payload)),
            "agent-json" => {
                let envelope =
                    crate::core::footer::screen_to_envelope(payload, command, screen_id);
                crate::core::footer::render_agent_json(&envelope)
            }
            "sarif" => {
                let envelope =
                    crate::core::footer::screen_to_envelope(payload, command, screen_id);
                crate::core::sarif::render_envelope_sarif_2_1_0_with_taxa(&envelope, taxonomies, rule_taxa)
            }
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }
    pub fn render_envelope_output(
        envelope: &LasagnaAgentScreenEnvelope,
        format: &str,
        taxonomies: &[String],
    ) -> Result<String, TelemetryError> {
        // Same budget guarantee for envelopes built elsewhere: the footer a
        // consumer sees is always the capped one.
        let mut envelope = envelope.clone();
        if let Some(footer) = envelope.footer.take() {
            envelope.footer = Some(crate::core::footer::enforce_state_footer_budget(footer));
        }
        let envelope = &envelope;
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_envelope(envelope)),
            "agent-json" => crate::core::footer::render_agent_json(envelope),
            "sarif" => crate::core::sarif::render_envelope_sarif_2_1_0(envelope, taxonomies),
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }
    pub fn render_footer(footer_val: &CheckStateFooter) -> String {
        crate::core::footer::render_tty_footer(footer_val)
    }
    pub fn footer_status_for_exit_code(exit_code: u8) -> FooterStatus {
        crate::core::footer::status_for_exit_code(exit_code)
    }
    fn append_jsonl<T: serde::Serialize>(&self, record: &T) -> Result<(), TelemetryError> {
        let mut line = serde_json::to_string(record)
            .map_err(|e| TelemetryError::SerializationFault(e.to_string()))?;
        line.push('\n');
        if let Some(parent) = self.audit_log_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
            }
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_log_path)
            .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        file.write_all(line.as_bytes())
            .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
        Ok(())
    }
}
impl TelemetrySink for JsonlTelemetrySink {
    fn record_span(&self, span: TraceSpan) {
        let _ = self.append_jsonl(&span);
    }
    fn record_audit(&self, event: AuditEvent) {
        let _ = self.append_jsonl(&event);
    }
}
fn normalize_format(format: &str) -> String {
    format.trim().to_ascii_lowercase()
}

/// Schema-preserving JSON truncation: drops tail items from the document's
/// diagnostic arrays (SARIF `runs[].results`, CheckReport-style
/// `diagnostics_page.items`, envelope `items`, cluster `samples`) until the
/// serialized size fits `max_bytes`, and marks `truncated: true` on objects
/// that carry the field. `None` when the text is not parseable JSON.
fn truncate_json_report(rendered: &str, max_bytes: u64) -> Option<String> {
    let mut doc: serde_json::Value = serde_json::from_str(rendered).ok()?;
    if shrink_json_arrays(&mut doc, max_bytes) {
        return Some(serde_json::to_string(&doc).ok()?);
    }
    serde_json::to_string(&doc).ok().filter(|text| text.len() as u64 <= max_bytes)
}

/// Mutate `doc` by dropping tail items from its diagnostic arrays until the
/// serialized size fits. Returns whether any item was dropped.
fn shrink_json_arrays(doc: &mut serde_json::Value, max_bytes: u64) -> bool {
    let mut dropped = false;
    loop {
        let fits = serde_json::to_string(doc)
            .map(|text| text.len() as u64 <= max_bytes)
            .unwrap_or(false);
        if fits {
            return dropped;
        }
        if !drop_one_tail_item(doc) {
            return dropped;
        }
        dropped = true;
    }
}

/// One truncation step: find the largest object array under the known
/// diagnostic keys and remove its last element. `false` when nothing is
/// droppable (arrays already empty).
fn drop_one_tail_item(doc: &mut serde_json::Value) -> bool {
    const ITEM_KEYS: [&str; 4] = ["results", "items", "samples", "blockers"];
    let mut best: Option<(Vec<String>, usize)> = None;
    walk_arrays(doc, &mut Vec::new(), &mut |path, array| {
        let named = path.last().is_some_and(|leaf| ITEM_KEYS.contains(&leaf.as_str()));
        if named && array.len() > best.as_ref().map(|(_, len)| *len).unwrap_or(0) {
            best = Some((path.to_vec(), array.len()));
        }
    });
    let Some((path, _len)) = best else {
        return false;
    };
    let Some(leaf) = path.last() else {
        return false;
    };
    let mut cursor: &mut serde_json::Value = doc;
    for key in &path[..path.len() - 1] {
        let Some(child) = cursor.get_mut(key.as_str()) else {
            return false;
        };
        cursor = child;
    }
    let Some(array) = cursor.get_mut(leaf.as_str()).and_then(serde_json::Value::as_array_mut) else {
        return false;
    };
    if array.pop().is_none() {
        return false;
    }
    // Mark the (former) parent document truncated where the schema has it.
    mark_truncated(doc);
    true
}

fn walk_arrays(value: &serde_json::Value, path: &mut Vec<String>, visit: &mut dyn FnMut(&[String], &Vec<serde_json::Value>)) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                path.push(key.clone());
                if let serde_json::Value::Array(array) = child {
                    visit(path, array);
                }
                walk_arrays(child, path, visit);
                path.pop();
            }
        }
        serde_json::Value::Array(array) => {
            for child in array {
                walk_arrays(child, path, visit);
            }
        }
        _ => {}
    }
}

/// Set `truncated: true` on every top-level object that declares the field
/// (CheckReport and its envelopes carry it; SARIF does not and is left
/// untouched rather than schema-violated).
fn mark_truncated(doc: &mut serde_json::Value) {
    if let serde_json::Value::Object(map) = doc {
        if map.contains_key("truncated") {
            map.insert("truncated".to_string(), serde_json::Value::Bool(true));
        }
        for key in ["runs", "diagnostics_page", "items", "results", "samples", "blockers"] {
            if let Some(child) = map.get_mut(key) {
                mark_truncated(child);
            }
        }
    }
}
