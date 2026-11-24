use std::path::Path;

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, LayerStatus, Severity};
use kernel_ir::idl::workspace::WorkspaceSnapshot;

use crate::core::precedence::PipelineError;
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

pub fn layer_status_from(diags: &[Diagnostic]) -> LayerStatus {
    if has_errors(diags) {
        LayerStatus::Fail
    } else if diags.is_empty() {
        LayerStatus::Pass
    } else {
        LayerStatus::Warn
    }
}

pub fn run_l0_integrity(
    reader: &dyn WorkspaceReaderPort,
    root: &Path,
) -> Result<Vec<Diagnostic>, PipelineError> {
    reader.verify_head_locks(root)
}

pub fn run_l1_to_l3_static(
    hooks: &HookBundle<'_>,
    modules: &[ParsedModule],
    snap: &WorkspaceSnapshot,
) -> Vec<Diagnostic> {
    hooks.eval_rules_batch(modules, snap)
}

pub fn run_l4_compiler(
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
    snap: &WorkspaceSnapshot,
) -> Result<Vec<Diagnostic>, PipelineError> {
    let mut specs = Vec::new();
    for unit in snap.units.values() {
        for lang in hooks.languages {
            if let Some(spec) = lang.compiler_cmd(unit) {
                specs.push(spec);
            }
        }
    }
    if let Some(first) = specs.first() {
        return runner.run_compiler(first);
    }
    Ok(Vec::new())
}
