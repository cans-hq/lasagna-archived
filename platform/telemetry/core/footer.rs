use kernel_ir::idl::config::PaginationConfig;
use kernel_ir::idl::reports::{CheckReport, ScreenPayload};
use kernel_ir::idl::telemetry::{
    CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope, PaginationResolution,
    PaginationState, ScreenId, TelemetryError,
};

pub fn status_for_exit_code(_exit_code: u8) -> FooterStatus {
    todo!("map exit_code to FooterStatus")
}

pub fn resolve_pagination_policy(
    _page: u32,
    _requested_limit: Option<u32>,
    _total_pages: u32,
    _total_items: u32,
    _format: &str,
    _is_file_sink: bool,
    _cfg: &PaginationConfig,
) -> PaginationResolution {
    todo!("resolve pagination policy, clamping, and bypass rules")
}

pub fn strip_ansi_escapes(_input: &str) -> String {
    todo!("strip ANSI CSI escape sequences for file output")
}

pub fn apply_pagination_state(
    _state: &mut Option<PaginationState>,
    _res: &PaginationResolution,
) {
    todo!("apply resolved pagination state onto PaginationState")
}

pub fn render_tty_footer(_footer: &CheckStateFooter) -> String {
    todo!("render <250 BPE TTY state footer") // stub-until: P3
}

pub fn render_agent_json(_envelope: &LasagnaAgentScreenEnvelope) -> Result<String, TelemetryError> {
    todo!("serialize LasagnaAgentScreenEnvelope as pretty JSON")
}

pub fn render_tty_hud(_report: &CheckReport) -> String {
    todo!("render paginated Phase HUD") // stub-until: P3
}

pub fn render_tty_screen(_screen: &ScreenPayload<'_>) -> String {
    todo!("render TTY screen fixture from typed report")
}

pub fn render_tty_envelope(_envelope: &LasagnaAgentScreenEnvelope) -> String {
    todo!("render TTY screen from LasagnaAgentScreenEnvelope")
}

pub fn check_report_to_envelope(
    _report: &CheckReport,
    _command: &str,
    _screen_id: ScreenId,
) -> LasagnaAgentScreenEnvelope {
    todo!("convert CheckReport into LasagnaAgentScreenEnvelope")
}

pub fn screen_to_envelope(
    _screen: &ScreenPayload<'_>,
    _command: &str,
    _screen_id: ScreenId,
) -> LasagnaAgentScreenEnvelope {
    todo!("map ScreenPayload into LasagnaAgentScreenEnvelope") // stub-until: P3
}
