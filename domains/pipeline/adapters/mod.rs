pub mod fakes;
mod file_stage;
pub mod fs_workspace;

// Port-trait ABI surface (§2.3: the `ports` MODULE stays crate-private; the
// traits apps must name to invoke adapter methods re-export here, mirroring
// the thin plugin lib.rs wrappers).
pub use crate::ports::workspace_io::WorkspaceReaderPort;
