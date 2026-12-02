//! External file change watcher powered by `notify`.
//! Notifies the UI whenever an open file is modified on disk outside Scribolt.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Watches open local files and queues modified paths for the UI thread to inspect.
pub struct FileWatcher {
    watcher: Option<RecommendedWatcher>,
    watched_paths: HashSet<PathBuf>,
    dirty_paths: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Default for FileWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl FileWatcher {
    /// Create a new file watcher with an internal pending-change queue.
    #[must_use]
    pub fn new() -> Self {
        let dirty_paths = Arc::new(Mutex::new(HashSet::new()));
        let dirty_clone = dirty_paths.clone();

        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                if matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_)) {
                    let mut guard = dirty_clone.lock();
                    for path in event.paths {
                        guard.insert(path);
                    }
                }
            }
        })
        .ok();

        Self {
            watcher,
            watched_paths: HashSet::new(),
            dirty_paths,
        }
    }

    /// Start watching `path` (non-recursively).
    pub fn watch(&mut self, path: &Path) {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.watched_paths.contains(&canonical) {
            return;
        }
        if let Some(watcher) = &mut self.watcher {
            if watcher.watch(&canonical, RecursiveMode::NonRecursive).is_ok() {
                self.watched_paths.insert(canonical);
            }
        }
    }

    /// Stop watching `path`.
    pub fn unwatch(&mut self, path: &Path) {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.watched_paths.remove(&canonical) {
            if let Some(watcher) = &mut self.watcher {
                let _ = watcher.unwatch(&canonical);
            }
        }
    }

    /// Drain all paths modified on disk since the last poll.
    #[must_use]
    pub fn take_changed_paths(&self) -> Vec<PathBuf> {
        let mut guard = self.dirty_paths.lock();
        guard.drain().collect()
    }
}
