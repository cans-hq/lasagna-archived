use std::path::Path;

use domain_containment::adapters::gix_worktree::{
    ContainmentError, GixWorktreeAdapter, WorktreePort,
};

#[test]
fn gix_adapter_is_loud_until_p3() {
    let adapter = GixWorktreeAdapter;
    assert_eq!(
        adapter.head_sha(Path::new(".")),
        Err(ContainmentError::NotImplemented)
    );
}
