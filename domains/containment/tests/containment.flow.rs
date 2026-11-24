use std::path::{Path, PathBuf};

use domain_containment::adapters::fakes::fake_containment::FakeWorktreeAdapter;
use domain_containment::adapters::gix_worktree::ContainmentError;
use domain_containment::flow::guard_scope::{check_out_of_scope_output, run_sweep_batch};
use kernel_ir::idl::telemetry::ExecutionScope;

#[test]
fn sweep_flow_quarantines_and_blocks_out_of_scope_output() {
    let err = check_out_of_scope_output(Path::new("/etc/passwd"), Path::new(".lasagna/reports"), false);
    assert_eq!(err, Err(ContainmentError::ScopeViolation(PathBuf::from("/etc/passwd"))));

    let fake = FakeWorktreeAdapter::default();
    let manifest = run_sweep_batch(
        Path::new("."),
        Path::new(".lasagna/quarantine"),
        &[PathBuf::from("scratch.rs")],
        &ExecutionScope::Global,
        &fake,
    )
    .expect("sweep ok");
    assert_eq!(manifest.entries.len(), 1);
}
