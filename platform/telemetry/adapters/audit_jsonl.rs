use std::io::Write as _;
use std::path::{Path, PathBuf};
use kernel_ir::idl::audit::{AuditEvent, TelemetrySink, TraceSpan};
use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
use kernel_ir::idl::telemetry::{
    CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope, PaginationResolution, PaginationState,
    ScreenId, TelemetryError,
};
const CHECK_COMMAND: &str = "lasagna check";
#[derive(Debug, Clone)]
pub struct JsonlTelemetrySink {
    pub audit_log_path: PathBuf,
}

/// Bounded exponential backoff around the final atomic rename (ARCH
/// §0.4/§9.2): on Windows, concurrent readers (AV scanners, indexers,
/// competing agent processes) hold the destination and surface
/// `ERROR_ACCESS_DENIED` (5) / `ERROR_SHARING_VIOLATION` (32) transiently.
/// Six retries at 1/2/4/8/16/32 ms keep the write honest instead of failing
/// the whole pipeline on a millisecond-scale lock. Unix rename is atomic
/// and never retried.
fn rename_with_backoff(tmp: &Path, path: &Path) -> std::io::Result<()> {
    const MAX_RETRIES: u32 = 6;
    const BASE_DELAY_MS: u64 = 1;
    let mut attempt: u32 = 0;
    loop {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) if attempt < MAX_RETRIES && rename_retryable(&err) => {
                let delay_ms = BASE_DELAY_MS << attempt;
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

/// Transient Windows lock-contention codes only; every other error
/// (missing parent, disk full, real permission loss) fails immediately.
fn rename_retryable(err: &std::io::Error) -> bool {
    if cfg!(windows) {
        matches!(err.raw_os_error(), Some(5) | Some(32))
            || err.kind() == std::io::ErrorKind::PermissionDenied
    } else {
        false
    }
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
            rendered.truncate(cut);
            truncated = true;
            // §9.3: a truncated JSON/SARIF artifact must stay VALID JSON —
            // emit the `truncated: true` stub instead of a sliced document.
            let trimmed = rendered.trim_start();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                rendered = format!(
                    "{{\"truncated\": true, \"format\": \"json\", \"written_bytes\": {cut}, \"original_bytes\": {original_bytes}}}"
                );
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
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "report".to_string());
            let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
            {
                let mut file = std::fs::File::create(&tmp)
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                file.write_all(rendered.as_bytes())
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
                file.sync_all()
                    .map_err(|e| TelemetryError::IoFault(e.to_string()))?;
            }
            if let Err(e) = rename_with_backoff(&tmp, path) {
                // Best-effort cleanup of the orphaned temp file; the rename
                // failure itself is the propagated governance fault.
                let _ = std::fs::remove_file(&tmp);
                return Err(TelemetryError::IoFault(e.to_string()));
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
            "sarif" => crate::core::sarif::render_sarif_2_1_0(
                report,
                &report.diagnostics_page.items,
                taxonomies,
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
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_screen(payload)),
            "agent-json" => {
                let envelope =
                    crate::core::footer::screen_to_envelope(payload, command, screen_id);
                crate::core::footer::render_agent_json(&envelope)
            }
            "sarif" => {
                // §9.3: SARIF projection for non-check screens — the
                // envelope embeds as `runs[0].properties.envelope`; any
                // embedded diagnostic arrays surface as `results[]`.
                let envelope =
                    crate::core::footer::screen_to_envelope(payload, command, screen_id);
                let envelope_value =
                    serde_json::to_value(&envelope).unwrap_or(serde_json::Value::Null);
                let mut results: Vec<serde_json::Value> = Vec::new();
                collect_sarif_results(&envelope_value, &mut results);
                Ok(serde_json::to_string_pretty(&serde_json::json!({
                    "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
                    "version": "2.1.0",
                    "runs": [{
                        "tool": {
                            "driver": {
                                "name": "lasagna",
                                "version": env!("CARGO_PKG_VERSION"),
                            }
                        },
                        "results": results,
                        "properties": { "envelope": envelope_value },
                    }]
                }))
                .map_err(|e| TelemetryError::SerializationFault(e.to_string()))?)
            }
            other => Err(TelemetryError::SerializationFault(format!(
                "unsupported report format: {other}"
            ))),
        }
    }
    pub fn render_envelope_output(
        envelope: &LasagnaAgentScreenEnvelope,
        format: &str,
    ) -> Result<String, TelemetryError> {
        match normalize_format(format).as_str() {
            "tty" => Ok(crate::core::footer::render_tty_envelope(envelope)),
            "agent-json" => crate::core::footer::render_agent_json(envelope),
            "sarif" => {
                let envelope_value =
                    serde_json::to_value(envelope).unwrap_or(serde_json::Value::Null);
                let mut results: Vec<serde_json::Value> = Vec::new();
                collect_sarif_results(&envelope_value, &mut results);
                Ok(serde_json::to_string_pretty(&serde_json::json!({
                    "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
                    "version": "2.1.0",
                    "runs": [{
                        "tool": { "driver": { "name": "lasagna", "version": env!("CARGO_PKG_VERSION") } },
                        "results": results,
                        "properties": { "envelope": envelope_value },
                    }]
                }))
                .map_err(|e| TelemetryError::SerializationFault(e.to_string()))?)
            }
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

/// Recursively lift embedded diagnostic-shaped objects into SARIF results.
fn collect_sarif_results(value: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                collect_sarif_results(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            if map.contains_key("rule_id") && map.contains_key("severity") {
                out.push(serde_json::json!({
                    "ruleId": map.get("rule_id").cloned().unwrap_or(serde_json::Value::Null),
                    "level": match map.get("severity").and_then(|s| s.as_str()) {
                        Some("error") => "error",
                        Some("warning") => "warning",
                        _ => "note",
                    },
                    "message": { "text": map.get("message").cloned().unwrap_or(serde_json::Value::Null) },
                }));
            }
            for v in map.values() {
                collect_sarif_results(v, out);
            }
        }
        _ => {}
    }
}
