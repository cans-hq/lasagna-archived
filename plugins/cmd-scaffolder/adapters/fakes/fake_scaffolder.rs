use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::ports::ScaffoldIoPort;

/// In-memory 2PC scaffolder fake (P4 unit tests; zero filesystem effects).
#[derive(Debug, Default)]
pub struct FakeScaffolderAdapter {
    pub state: Mutex<FakeScaffoldState>,
}

#[derive(Debug, Default)]
pub struct FakeScaffoldState {
    pub lock_held: bool,
    pub lock_fault: Option<String>,
    pub staged_writes: Vec<(PathBuf, String)>,
    pub committed: Vec<PathBuf>,
    pub read_texts: Vec<PathBuf>,
    pub measured_loc: u64,
}

impl FakeScaffolderAdapter {
    fn fault(&self, state: &FakeScaffoldState, step: &str) -> Result<(), String> {
        match &state.lock_fault {
            Some(fault) if fault == step => Err(fault.clone()),
            _ => Ok(()),
        }
    }
}

impl ScaffoldIoPort for FakeScaffolderAdapter {
    fn acquire_lock(&self, _root: &Path) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "fake lock poisoned".to_string())?;
        self.fault(&state, "acquire")?;
        if state.lock_held {
            return Err("scaffold lock held".into());
        }
        state.lock_held = true;
        Ok(())
    }

    fn stage_and_commit(&self, _root: &Path, writes: &[(PathBuf, String)]) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|_| "fake lock poisoned".to_string())?;
        self.fault(&state, "stage")?;
        state.staged_writes = writes.to_vec();
        state.committed.extend(writes.iter().map(|(path, _)| path.clone()));
        Ok(())
    }

    fn release_lock(&self, _root: &Path) {
        let Ok(mut state) = self.state.lock() else { return };
        state.lock_held = false;
    }

    fn read_text(&self, path: &Path) -> Result<String, String> {
        let mut state = self.state.lock().map_err(|_| "fake lock poisoned".to_string())?;
        state.read_texts.push(path.to_path_buf());
        Ok(String::new())
    }

    fn measure_repo_loc(&self, _root: &Path) -> Result<u64, String> {
        let state = self.state.lock().map_err(|_| "fake lock poisoned".to_string())?;
        Ok(state.measured_loc)
    }
}
