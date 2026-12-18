//! A browser's saved passwords read where the browser keeps them, for
//! filling in SOCode without importing them ("Fill passwords saved in
//! Chrome"): every profile's `Login Data` databases, copied and read
//! again whenever they change ([`Stamp`]). Passwords stay encrypted
//! ([`SealedLogin`]) until one fills; nothing is ever written back.

use super::logins::{self, SealedLogin};
use super::{copy_database, discovery, ImportError, SourceBrowser};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The password databases of every profile of `browser`, in its profiles'
/// order.
pub fn login_files(browser: SourceBrowser, home: &Path) -> Vec<PathBuf> {
    let root = browser.user_data_dir(home);
    discovery::profiles(browser, &root)
        .iter()
        .flat_map(|profile| logins::login_paths(&profile.dir))
        .collect()
}

/// What the databases were when read: each file's (and its `-wal`'s) size
/// and modification time. A different stamp means read them again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stamp(Vec<(PathBuf, u64, Option<SystemTime>)>);

impl Stamp {
    pub fn of(files: &[PathBuf]) -> Stamp {
        let mut out = Vec::new();
        for file in files {
            for path in [
                file.clone(),
                PathBuf::from(format!("{}-wal", file.display())),
            ] {
                if let Ok(meta) = std::fs::metadata(&path) {
                    out.push((path, meta.len(), meta.modified().ok()));
                }
            }
        }
        Stamp(out)
    }
}

/// The logins of every profile of `browser`, still encrypted: one per
/// site and user name, the newest when profiles disagree. With the stamp
/// of what was read.
pub fn read_all(
    browser: SourceBrowser,
    home: &Path,
) -> Result<(Vec<SealedLogin>, Stamp), ImportError> {
    let root = browser.user_data_dir(home);
    if !root.is_dir() {
        return Err(ImportError::NotInstalled(browser));
    }
    let files = login_files(browser, home);
    let stamp = Stamp::of(&files);
    let scratch = tempfile::Builder::new()
        .prefix("socode-live-logins-")
        .tempdir()
        .map_err(|e| ImportError::Unreadable(e.to_string()))?;
    let mut all = Vec::new();
    for (ix, db) in files.iter().enumerate() {
        let copy = copy_database(db, scratch.path(), &format!("Login Data {ix}"))?;
        match logins::read_sealed(&copy) {
            Ok(found) => all.extend(found),
            // One damaged profile does not hide the others'.
            Err(e) => eprintln!("browser: {}: {e}", db.display()),
        }
    }
    Ok((logins::newest_of_each(all), stamp))
}
