mod core;
mod ports;
pub mod adapters;
pub mod flow;

use std::path::{Path, PathBuf};

use kernel_ir::idl::telemetry::{Diagnostic, ExecutionScope, UnitScopeSpec};
use plugin_abi::idl::hooks::{PluginErr, ScopeVerifyHook};

use adapters::gix_worktree::{DetachedSignerAdapter, GixWorktreeAdapter};
use flow::guard_scope::{
    read_dirty_paths, read_head_sha, verify_l0_hard_locks, verify_l6_scope_and_locks_batch,
    ContainmentPorts,
};
use ports::git_containment::{SignerVerifyPort, WorktreePort};

/// Repo-relative control-plane filename. Single source of truth for every
/// layer that needs the name (`ports::git_containment` config reads,
/// `flow` diagnostics): the literal lives here, not scattered through core
/// or ports (WO Agent 2, leak cleanup).
pub(crate) const CONTROL_PLANE_REL: &str = "lasagna.yaml";

/// The two repo-map locations (`kernel_ir::repo_map_rel_for_branch` values
/// for a main and a non-main branch). Derived from the contract instead of
/// a hand-maintained `REPO_MAP.md` literal pair in `core/scope_guard.rs`.
pub(crate) fn repo_map_paths() -> [String; 2] {
    [
        kernel_ir::repo_map_rel_for_branch(Some("main")).to_string(),
        kernel_ir::repo_map_rel_for_branch(Some("feature")).to_string(),
    ]
}

/// Kernel sync-fence metadata via the worktree port (the port owns the
/// control-plane read + parse): fence markers come from the scope guard's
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

/// Default worktree/signer port pair: the single adapter-instantiation
/// seam of the crate (WO Agent 2 leak cleanup). Hook methods obtain their
/// ports through `ContainmentScopeHook::ports` — the concrete adapters are
/// named in exactly one place per construction, and the unit-struct hook
/// surface (`ContainmentScopeHook;` in the composition roots) stays frozen.
fn default_ports() -> ContainmentPorts<'static> {
    static WORKTREE: GixWorktreeAdapter = GixWorktreeAdapter;
    static SIGNER: DetachedSignerAdapter = DetachedSignerAdapter;
    ContainmentPorts::new(&WORKTREE, &SIGNER)
}

#[derive(Debug, Default)]
pub struct ContainmentScopeHook;

impl ContainmentScopeHook {
    /// Port seam for tests and future composition roots: run every hook
    /// entry point against an injected worktree/signer pair instead of the
    /// default gix adapters.
    #[allow(dead_code)]
    pub(crate) fn with_ports<'a>(
        worktree: &'a dyn WorktreePort,
        signer: &'a dyn SignerVerifyPort,
    ) -> ContainmentPorts<'a> {
        ContainmentPorts::new(worktree, signer)
    }
}
impl ScopeVerifyHook for ContainmentScopeHook {
    fn verify_l0_hard_locks(&self, root: &Path, hard_locks: &[String]) -> Result<Vec<Diagnostic>, PluginErr> {
        let (fence_begin, fence_end, sync_targets) = sync_config(root);
        let ports = default_ports();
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
        let ports = default_ports();
        verify_l6_scope_and_locks_batch(root, scope, units, legacy_paths, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })
    }

    fn dirty_paths(&self, root: &Path, base_ref: Option<&str>) -> Result<Vec<String>, PluginErr> {
        let ports = default_ports();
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
        let ports = default_ports();
        let sha = read_head_sha(root, &ports)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        let branch = ports
            .worktree
            .head_branch(root)
            .map_err(|e| PluginErr { code: "CONTAINMENT_FAULT".into(), message: format!("{e:?}") })?;
        Ok((branch, sha))
    }
}
