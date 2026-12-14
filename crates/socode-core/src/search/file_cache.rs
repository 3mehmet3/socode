//! The text of the files a content search reads, kept in memory so the next
//! search does not open them again.
//!
//! Opening a file is what a project search spends its time on: on a Mac with
//! an endpoint security agent every `open` of a program that is not part of
//! the system waits for the agent, about a tenth of a millisecond each and
//! one at a time, so 17,000 files take two seconds however many threads read
//! them, while searching their 300 MB takes a tenth of one. Kept here, a file
//! is searched without being opened.
//!
//! An entry is used only while the file's size and modification time are
//! those it was read with; the walk reads both anyway, so an edited file is
//! read again and never searched stale. Files up to [`MAX_CACHED_FILE`] are
//! kept, compressed, up to [`MAX_CACHE_BYTES`] in all; larger ones are few and
//! are read each time. A binary file is remembered as binary, without its
//! bytes.
use std::{
    collections::HashMap,
    fs::Metadata,
    path::{Path, PathBuf},
    sync::{LazyLock, RwLock},
    time::SystemTime,
};

/// Larger files are read from disk on every search.
const MAX_CACHED_FILE: u64 = 1024 * 1024;
/// The most compressed bytes kept for all projects together.
const MAX_CACHE_BYTES: usize = 256 * 1024 * 1024;
/// zstd's fastest level: text still shrinks to a fifth or so.
const LEVEL: i32 = 1;

/// A file as a search sees it.
pub(crate) enum Contents {
    Text(Vec<u8>),
    /// Holds a NUL byte; never searched.
    Binary,
}

enum Stored {
    Binary,
    Text { packed: Box<[u8]>, len: usize },
}

struct Entry {
    len: u64,
    modified: Option<SystemTime>,
    stored: Stored,
}

impl Entry {
    fn cost(&self) -> usize {
        match &self.stored {
            Stored::Binary => 0,
            Stored::Text { packed, .. } => packed.len(),
        }
    }
}

#[derive(Default)]
struct Cache {
    entries: HashMap<PathBuf, Entry>,
    bytes: usize,
}

static CACHE: LazyLock<RwLock<Cache>> = LazyLock::new(Default::default);

/// The contents of `path`, whose metadata the walk has just read: from
/// memory when the file is unchanged since it was kept, else from disk (and
/// kept). None when the file cannot be read.
pub(crate) fn read(path: &Path, metadata: &Metadata) -> Option<Contents> {
    let len = metadata.len();
    let modified = metadata.modified().ok();
    {
        let cache = CACHE.read().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = cache.entries.get(path) {
            if entry.len == len && entry.modified == modified {
                match &entry.stored {
                    Stored::Binary => return Some(Contents::Binary),
                    Stored::Text { packed, len } => {
                        if let Ok(text) = zstd::bulk::decompress(packed, *len) {
                            return Some(Contents::Text(text));
                        }
                    }
                }
            }
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let binary = bytes.contains(&0);
    if bytes.len() as u64 <= MAX_CACHED_FILE {
        let stored = if binary {
            Some(Stored::Binary)
        } else {
            zstd::bulk::compress(&bytes, LEVEL)
                .ok()
                .map(|packed| Stored::Text {
                    packed: packed.into_boxed_slice(),
                    len: bytes.len(),
                })
        };
        if let Some(stored) = stored {
            keep(
                path,
                Entry {
                    len,
                    modified,
                    stored,
                },
            );
        }
    }
    Some(if binary {
        Contents::Binary
    } else {
        Contents::Text(bytes)
    })
}

fn keep(path: &Path, entry: Entry) {
    let mut cache = CACHE.write().unwrap_or_else(|p| p.into_inner());
    let old = cache.entries.get(path).map_or(0, Entry::cost);
    let bytes = cache.bytes - old + entry.cost();
    if bytes > MAX_CACHE_BYTES {
        // Full: the file is read from disk each time, like a large one.
        if let Some(stale) = cache.entries.remove(path) {
            cache.bytes -= stale.cost();
        }
        return;
    }
    cache.bytes = bytes;
    cache.entries.insert(path.to_path_buf(), entry);
}

#[cfg(test)]
pub(crate) fn kept(path: &Path) -> bool {
    CACHE
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .entries
        .contains_key(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(contents: Option<Contents>) -> Option<String> {
        match contents? {
            Contents::Text(bytes) => Some(String::from_utf8(bytes).unwrap()),
            Contents::Binary => None,
        }
    }

    #[test]
    fn a_kept_file_is_read_again_once_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "first version\n").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(text(read(&path, &meta)).as_deref(), Some("first version\n"));
        assert!(kept(&path));
        // From memory: the file is gone from disk, its metadata unchanged.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(text(read(&path, &meta)).as_deref(), Some("first version\n"));
        // A different size or time is a different file.
        std::fs::write(&path, "second, longer version\n").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(
            text(read(&path, &meta)).as_deref(),
            Some("second, longer version\n")
        );
    }

    #[test]
    fn a_binary_file_is_kept_as_binary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.bin");
        std::fs::write(&path, b"text\0more").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert!(matches!(read(&path, &meta), Some(Contents::Binary)));
        assert!(kept(&path));
    }
}
