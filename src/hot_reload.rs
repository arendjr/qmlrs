//! Development-only tracking of QML component source files.
//!
//! Hot reloading is deliberately compiled out of release builds: the whole
//! watcher state is a zero-sized no-op when `debug_assertions` is disabled (or
//! when targeting WebAssembly, which has no source file watching).  The native
//! runtime polls file metadata on demand instead of pulling in a platform file
//! watcher dependency.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often the native window loop checks for changed QML files while idle.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(120);

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
mod imp {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::time::SystemTime;

    use super::*;

    #[derive(Clone, PartialEq, Eq)]
    struct FileStamp {
        exists: bool,
        modified: Option<SystemTime>,
        len: u64,
    }

    fn stamp(path: &Path) -> FileStamp {
        match std::fs::metadata(path) {
            Ok(metadata) => FileStamp {
                exists: true,
                modified: metadata.modified().ok(),
                len: metadata.len(),
            },
            Err(_) => FileStamp {
                exists: false,
                modified: None,
                len: 0,
            },
        }
    }

    fn default_enabled() -> bool {
        match std::env::var("QMLRS_HOT_RELOAD") {
            Ok(value) => {
                let value = value.trim();
                !(value.eq_ignore_ascii_case("0")
                    || value.eq_ignore_ascii_case("false")
                    || value.eq_ignore_ascii_case("off")
                    || value.eq_ignore_ascii_case("no"))
            }
            Err(_) => true,
        }
    }

    pub(crate) struct HotReloadState {
        enabled: bool,
        pending: BTreeSet<PathBuf>,
        tracked: BTreeSet<PathBuf>,
        snapshots: BTreeMap<PathBuf, FileStamp>,
        good_sources: HashMap<PathBuf, String>,
    }

    impl HotReloadState {
        pub(crate) fn new() -> Self {
            Self {
                enabled: default_enabled(),
                pending: BTreeSet::new(),
                tracked: BTreeSet::new(),
                snapshots: BTreeMap::new(),
                good_sources: HashMap::new(),
            }
        }

        pub(crate) fn is_supported(&self) -> bool {
            true
        }

        pub(crate) fn set_enabled(&mut self, enabled: bool) {
            self.enabled = enabled;
        }

        pub(crate) fn is_enabled(&self) -> bool {
            self.enabled
        }

        /// Starts tracking a new document load.  Previous snapshots and
        /// last-known-good sources stay available until the load commits so a
        /// failed reload can be rolled back.
        pub(crate) fn begin_load(&mut self) {
            self.pending.clear();
            self.tracked.clear();
        }

        pub(crate) fn track_source(&mut self, path: &Path) {
            if path.to_string_lossy().starts_with('<') {
                return;
            }
            self.pending.insert(watch_key(path));
        }

        pub(crate) fn source_paths(&self) -> Vec<PathBuf> {
            self.tracked.iter().cloned().collect()
        }

        pub(crate) fn commit_load(&mut self) {
            self.tracked = std::mem::take(&mut self.pending);
            self.snapshots.clear();
            for path in &self.tracked {
                self.snapshots.insert(path.clone(), stamp(path));
            }
            self.good_sources.clear();
        }

        pub(crate) fn set_good_source(&mut self, path: PathBuf, source: Option<String>) {
            if let Some(source) = source {
                self.good_sources.insert(path, source);
            }
        }

        #[cfg(debug_assertions)]
        pub(crate) fn good_sources(&self) -> HashMap<PathBuf, String> {
            self.good_sources.clone()
        }

        pub(crate) fn changed_sources(&self) -> Vec<PathBuf> {
            if !self.enabled {
                return Vec::new();
            }
            self.tracked
                .iter()
                .filter(|path| {
                    self.snapshots
                        .get(*path)
                        .map(|snapshot| *snapshot != stamp(path))
                        .unwrap_or(true)
                })
                .cloned()
                .collect()
        }

        /// Updates snapshots to the current on-disk state without reloading.
        /// Used when a reload could not be applied so the same broken content
        /// is not retried on every frame.
        pub(crate) fn mark_seen(&mut self) {
            for path in &self.tracked {
                self.snapshots.insert(path.clone(), stamp(path));
            }
        }
    }
}

#[cfg(not(all(debug_assertions, not(target_arch = "wasm32"))))]
mod imp {
    use super::*;

    pub(crate) struct HotReloadState;

    impl HotReloadState {
        pub(crate) fn new() -> Self {
            Self
        }

        pub(crate) fn is_supported(&self) -> bool {
            false
        }

        pub(crate) fn set_enabled(&mut self, _enabled: bool) {}

        pub(crate) fn is_enabled(&self) -> bool {
            false
        }

        pub(crate) fn begin_load(&mut self) {}

        pub(crate) fn track_source(&mut self, _path: &Path) {}

        pub(crate) fn source_paths(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        pub(crate) fn commit_load(&mut self) {}

        pub(crate) fn set_good_source(&mut self, _path: PathBuf, _source: Option<String>) {}

        #[cfg(debug_assertions)]
        pub(crate) fn good_sources(&self) -> std::collections::HashMap<PathBuf, String> {
            std::collections::HashMap::new()
        }

        pub(crate) fn changed_sources(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        pub(crate) fn mark_seen(&mut self) {}
    }
}

pub(crate) use imp::HotReloadState;

/// Returns a stable, absolute key for a watched source file.
#[cfg(debug_assertions)]
pub(crate) fn watch_key(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let canonical = std::fs::canonicalize(&absolute).unwrap_or(absolute);
    crate::precompile::normalize_path(&canonical)
}
