use crate::model::State;
use crate::util::atomic_write;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn state_path(root: &Path) -> PathBuf {
    root.join("var/lib/bulb/state.json")
}

pub fn load(root: &Path) -> Result<State> {
    let p = state_path(root);
    if !p.exists() {
        return Ok(State::default());
    }
    Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}

pub fn save(root: &Path, state: &State) -> Result<()> {
    let data = serde_json::to_vec_pretty(state)?;
    atomic_write(&state_path(root), &data)
}
