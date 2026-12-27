//! The masks as the vault of the home and the files with Hive's own values stand now.
//!
//! The daemon opens the vault as the helper of a session does ([`By::Helper`]): the store of the
//! system is asked for the key of the matcher and never asks the person. It reads no value. The
//! masks are kept while the files of the vault stay as they are, and made again once one changed, so
//! that a value which the person adds is masked in the next text that is read.
//!
//! No answer is kept where the vault gives no matcher: the next that asks makes the vault try again,
//! as after `hive secrets check`, or once the store of the system was unlocked.
//!
//! The values of Hive itself are looked for beside those of the vault ([`crate::sanitizer::own`]). A new one, as that
//! of a session that starts, makes other masks and leaves the vault as it was opened. A file of them that does not read
//! holds back no text.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use hive_core::time::Timestamp;
use hive_vault::matcher::Matcher;
use hive_vault::vault::Vault;

use super::mask::Masks;
use crate::sanitizer::own::Own;
use crate::vault::{self, By, NotOpened};

/// How a vault is opened: `None` where the home holds none.
type Opens = Box<dyn Fn(&Path) -> Result<Option<Vault>, NotOpened> + Send + Sync>;

/// The masks of one home.
pub struct Guard {
    home: PathBuf,
    opens: Opens,
    own: Own,
    kept: Mutex<Option<Kept>>,
}

/// What the last call that opened the vault gave.
struct Kept {
    /// The files of the vault as they were before.
    stamps: Vec<Stamp>,
    vault: Option<Arc<Matcher>>,
    own: Arc<Matcher>,
    /// The masks of the two.
    masks: Arc<Masks>,
}

/// What tells that a file changed: its name, its length and the time of its last change.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Stamp(PathBuf, u64, Option<SystemTime>);

impl Guard {
    /// The masks of the vault of `home`.
    pub fn new(home: &Path) -> Self {
        Self::opening(home, |home| vault::standing(home, By::Helper))
    }

    /// The masks of the vault that `opens` opens for `home`.
    pub fn opening(
        home: &Path,
        opens: impl Fn(&Path) -> Result<Option<Vault>, NotOpened> + Send + Sync + 'static,
    ) -> Self {
        Self {
            home: home.to_owned(),
            opens: Box::new(opens),
            own: Own::of(Some(home)),
            kept: Mutex::new(None),
        }
    }

    /// The masks as the vault and the values of Hive itself stand at `now`, or `None` where the vault
    /// does not open or gives no matcher, and no text may be given.
    pub fn masks(&self, now: Timestamp) -> Option<Arc<Masks>> {
        self.own.looks(now);
        // The files are looked at before the vault is opened, so that a change between the two is
        // seen as one at the next call.
        let stamps = self.stamps()?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken under the lock, so that no call puts older ones in the place of newer ones.
        let own = self.own.matcher();
        let vault = match kept.take() {
            Some(before) if before.stamps == stamps => {
                if Arc::ptr_eq(&before.own, &own) {
                    let masks = Arc::clone(&before.masks);
                    *kept = Some(before);
                    return Some(masks);
                }
                before.vault
            }
            _ => match (self.opens)(&self.home).ok()? {
                None => None,
                Some(vault) => Some(Arc::new(vault.matcher().ok()?)),
            },
        };
        let masks = Arc::new(Masks::of(vault.clone(), Arc::clone(&own)));
        *kept = Some(Kept {
            stamps,
            vault,
            own,
            masks: Arc::clone(&masks),
        });
        Some(masks)
    }

    /// The stamps of the files of the vault and of its settings, in the order of their names, none
    /// where the home holds no vault, or `None` where they do not read.
    fn stamps(&self) -> Option<Vec<Stamp>> {
        let mut stamps = Vec::new();
        let folder = match std::fs::read_dir(vault::folder(&self.home)) {
            Ok(folder) => folder,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(stamps),
            Err(_) => return None,
        };
        let mut paths = vec![self.home.join(vault::SETTINGS)];
        for entry in folder {
            paths.push(entry.ok()?.path());
        }
        paths.sort();
        for path in paths {
            match std::fs::symlink_metadata(&path) {
                Ok(file) => stamps.push(Stamp(path, file.len(), file.modified().ok())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return None,
            }
        }
        Some(stamps)
    }
}
