use kernel_ir::idl::reports::CheckReport;
use kernel_ir::idl::telemetry::{Diagnostic, TelemetryError};

pub fn render_sarif_2_1_0(
    _report: &CheckReport,
    _all_diagnostics: &[Diagnostic],
    _taxonomies: &[String],
) -> Result<String, TelemetryError> {
    todo!("render SARIF 2.1.0 with CWE/SOC2/ISO27001 taxa") // stub-until: P3
}
