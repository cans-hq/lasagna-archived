use std::path::Path;

use kernel_ir::idl::telemetry::{CheckReport, LayerStatus};

use crate::core::precedence::PipelineError;
use crate::core::stage_plan::{build_check_report, CheckOptions};
use crate::flow::stage_dispatch::{
    has_errors, layer_status_from, run_l0_integrity, run_l1_to_l3_static, run_l4_compiler,
};
use crate::ports::plugin_host::HookBundle;
use crate::ports::workspace_io::{DelegateRunnerPort, WorkspaceReaderPort};

pub fn execute_check(
    root: &Path,
    opts: &CheckOptions,
    reader: &dyn WorkspaceReaderPort,
    runner: &dyn DelegateRunnerPort,
    hooks: &HookBundle<'_>,
) -> Result<CheckReport, PipelineError> {
    let mut health = [LayerStatus::Skip; 7];
    let mut all_diags = run_l0_integrity(reader, root)?;
    health[0] = layer_status_from(&all_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(build_check_report(opts, health, &all_diags));
    }

    let snap = reader.load_snapshot(root)?;
    let modules = reader.collect_modules(&snap)?;
    let static_diags = run_l1_to_l3_static(hooks, &modules, &snap);
    health[1] = layer_status_from(&static_diags);
    health[2] = health[1];
    health[3] = health[1];
    all_diags.extend(static_diags);
    if opts.fail_fast && has_errors(&all_diags) {
        return Ok(build_check_report(opts, health, &all_diags));
    }

    let l4_diags = run_l4_compiler(runner, hooks, &snap)?;
    health[4] = layer_status_from(&l4_diags);
    all_diags.extend(l4_diags);
    health[5] = LayerStatus::Pass;
    health[6] = LayerStatus::Pass;

    Ok(build_check_report(opts, health, &all_diags))
}
