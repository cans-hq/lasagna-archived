use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;
use serde_json::Value;

pub fn evaluate_core_purity(_module: &ParsedModule, _cfg: &Value) -> Vec<Diagnostic> {
    todo!("enforce phase-scoped pure-only, no-silent-slop, no-wire-aliases, flat #[path] allowlist, and stub caps") // stub-until: P3
}
