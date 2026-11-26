mod core;
mod ports;
pub mod adapters;
pub mod flow;

use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};

use adapters::gix_worktree::{GixWorktreeAdapter, SshSignerAdapter};
use flow::guard_scope::{
    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
    ContainmentPorts,
};

#[derive(Debug, Default)]
pub struct ContainmentScopeHook;

impl ScopeVerifyHook for ContainmentScopeHook {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
        verify_l0_hard_locks(root, hard_locks, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
    }

    fn verify_l6_scope_batch(
        &self,
        root: &Path,
        scope: &ExecutionScope,
        units: &[UnitScopeSpec],
        legacy_paths: &[PathBuf],
    ) -> Result<Vec<Diagnostic>, PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
    }

    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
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

    fn head_metadata(&self, root: &Path) -> Result<(String, String), PluginErr> {
        let ports = ContainmentPorts::new(&GixWorktreeAdapter, &SshSignerAdapter);
        let sha = read_head_sha(root, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        let branch = ports
            .worktree
            .head_branch(root)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        Ok((branch, sha))
    }
}
