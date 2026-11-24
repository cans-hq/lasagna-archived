use std::path::Path;

use domain_pipeline::adapters::fs_workspace::{
    FsWorkspaceReader, OsDelegateRunner, PipelineError, WorkspaceReaderPort,
};

#[test]
fn fs_adapter_returns_loud_not_implemented_and_runner_constructs() {
    let reader = FsWorkspaceReader;
    let _runner = OsDelegateRunner;
    assert_eq!(reader.verify_head_locks(Path::new(".")), Err(PipelineError::NotImplemented));
}
