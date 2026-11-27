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
            let original_bytes = rendered.len();
            let trimmed = rendered.trim_start();
            let is_json = trimmed.starts_with('{') || trimmed.starts_with('[');
            if is_json {
                let mut payload = String::new();
                payload.push_str("{\"truncated\": true, \"format\": \"json\", \"written_bytes\": ");
                payload.push_str(&cut.to_string());
                payload.push_str(", \"original_bytes\": ");
                payload.push_str(&original_bytes.to_string());
                payload.push_str(", \"payload\": ");
                match serde_json::to_string(&rendered[..cut]) {
                    Ok(escaped) => payload.push_str(&escaped),
                    Err(_) => payload.push_str("\"\""),
                }
                payload.push('}');
                rendered = payload;
            } else {
                rendered.truncate(cut);
                rendered.push_str("\n-- lasagna: report truncated at max_bytes --\n");
            }
            truncated = true;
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

