mod core;
mod ports;
pub mod adapters;
pub mod flow;

use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};

use adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use ports::git_containment::WorktreePort as _WorktreePort;
use flow::guard_scope::{
    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
    ContainmentPorts,
};

/// Kernel sync-fence metadata via the worktree port (the port owns the
/// `lasagna.yaml` read + parse): fence markers come from the scope guard's
/// canonical constants and the target list from the config — no YAML
/// parsing and no hardcoded sync-target fallback lives in `lib.rs`. An
/// unreadable/unparseable config degrades to the fence constants with an
/// empty target list (L0 then has no configured targets to exempt, which
/// is exactly the config that was read).
fn sync_config(root: &Path) -> (String, String, Vec<PathBuf>) {
    let worktree = GixWorktreeAdapter;
    match worktree.read_sync_fence(root) {
        Ok(fence) => (fence.fence_begin, fence.fence_end, fence.targets),
        Err(_) => (
            core::scope_guard::SYNC_FENCE_BEGIN.to_string(),
            core::scope_guard::SYNC_FENCE_END.to_string(),
            Vec::new(),
        ),
    }
}

#[derive(Debug, Default)]
pub struct ContainmentScopeHook;

impl ScopeVerifyHook for ContainmentScopeHook {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        let (fence_begin, fence_end, sync_targets) = sync_config(root);
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &DetachedSignerAdapter);
        verify_l0_hard_locks(root, hard_locks, &sync_targets, &fence_begin, &fence_end, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
    }

    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &DetachedSignerAdapter);
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
    }

    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &DetachedSignerAdapter);
        let paths = match base_ref {
            Some(base) => {
                ports
                    .worktree
                    .diff_names(root, base)
                    .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?
            }
            None => read_dirty_paths(root, &ports)
                .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?,
        };
        Ok(paths)
    }

    fn is_main_worktree(&self, root: &Path) -> bool {
        GixWorktreeAdapter::is_main_worktree(root)
    }

    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &DetachedSignerAdapter);
        let sha = read_head_sha(root, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        let branch = ports
            .worktree
            .head_branch(root)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        Ok((branch, sha))
    }
}
