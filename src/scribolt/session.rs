//! Lightweight session persistence: remembers open tabs, active tab, and
//! unsaved buffer contents across restarts.

use crate::scribolt::files::io::atomic_write;
use crate::scribolt::settings::config_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Persisted snapshot of an open editor tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub title: String,
    pub path: Option<PathBuf>,
    /// Stored for untitled or dirty tabs so unsaved edits survive restarts.
    pub unsaved_content: Option<String>,
    pub encoding: String,
}

/// Persisted window session snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub active_index: usize,
    pub tabs: Vec<SavedTab>,
}

fn session_path() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("session.json"))
}

impl SessionSnapshot {
    /// Load the last saved session, returning `None` if absent or unreadable.
    #[must_use]
    pub fn load() -> Option<Self> {
        let path = session_path().ok()?;
        let raw = fs::read_to_string(&path).ok()?;
        match serde_json::from_str::<Self>(&raw) {
            Ok(snapshot) if !snapshot.tabs.is_empty() => Some(snapshot),
            Ok(_) => None,
            Err(err) => {
                log::warn!("Ignoring corrupt session snapshot: {err}");
                None
            }
        }
    }

    /// Persist the session snapshot atomically.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = session_path()?;
        let json = serde_json::to_string_pretty(self)?;
        atomic_write(&path, json.as_bytes())
    }
}
