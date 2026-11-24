use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

pub fn evaluate_core_purity(_module: &ParsedModule) -> Vec<Diagnostic> {
    todo!("enforce pure-only, no-silent-slop, no-wire-aliases, and stub caps") // stub-until: P3
}
