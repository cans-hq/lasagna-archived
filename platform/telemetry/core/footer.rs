use kernel_ir::idl::telemetry::{CheckReport, CheckStateFooter, FooterStatus, LasagnaAgentScreenEnvelope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelemetryError {
    NotImplemented,
    SerializationFault(String),
    IoFault(String),
}

pub fn status_for_exit_code(exit_code: u8) -> FooterStatus {
    match exit_code {
        0 => FooterStatus::Pass,
        1 => FooterStatus::GateBlocked,
        2 => FooterStatus::BreakingContractDrift,
        3 => FooterStatus::GateBlocked,
        4 => FooterStatus::TokenCapBreached,
        5 => FooterStatus::CompilerFault,
        6 => FooterStatus::ScopeViolation,
        7 => FooterStatus::InternalFault,
        _ => FooterStatus::InternalFault,
    }
}

pub fn render_tty_footer(_footer: &CheckStateFooter) -> String {
    todo!("render <250 BPE TTY state footer") // stub-until: P3
}

pub fn render_agent_json(_envelope: &LasagnaAgentScreenEnvelope) -> Result<String, TelemetryError> {
    todo!("serialize LasagnaAgentScreenEnvelope") // stub-until: P3
}

pub fn render_tty_hud(_report: &CheckReport) -> String {
    todo!("render paginated Phase HUD") // stub-until: P3
}
