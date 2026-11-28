// Test fakes compile only for this crate's own tests or behind the
// explicit `test-fakes` feature (P3 WO A1 task 5): production builds of
// the plugin never ship the canned adapters.
#[cfg(any(test, feature = "test-fakes"))]
pub mod fakes;
pub mod fs_pyproject;
