//! The masks as the vault of the home stands now.
//!
//! The daemon opens the vault as the helper of a session does ([`By::Helper`]): the store of the
//! system is asked for the key of the matcher and never asks the person. It reads no value. The
//! masks are kept while the files of the vault stay as they are, and made again once one changed, so
//! that a value which the person adds is masked in the next text that is read.
//!
//! No answer is kept where the vault gives no matcher: the next that asks makes the vault try again,
//! as after `hive secrets check`, or once the store of the system was unlocked.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use hive_vault::vault::Vault;

use super::mask::Masks;
use crate::vault::{self, By, NotOpened};

/// How a vault is opened: `None` where the home holds none.
type Opens = Box<dyn Fn(&Path) -> Result<Option<Vault>, NotOpened> + Send + Sync>;

/// The masks of one home.
pub struct Guard {
    home: PathBuf,
    opens: Opens,
    kept: Mutex<Option<(Vec<Stamp>, Arc<Masks>)>>,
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
            kept: Mutex::new(None),
        }
    }

    /// The masks as the vault stands now, or `None` where the vault does not open or gives no
    /// matcher, and no text may be given.
    pub fn masks(&self) -> Option<Arc<Masks>> {
        // The files are looked at before the vault is opened, so that a change between the two is
        // seen as one at the next call.
        let stamps = self.stamps()?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((before, masks)) = kept.as_ref()
            && *before == stamps
        {
            return Some(Arc::clone(masks));
        }
        *kept = None;
        let masks = Arc::new(match (self.opens)(&self.home).ok()? {
            None => Masks::none(),
            Some(vault) => Masks::of(vault.matcher().ok()?),
        });
        *kept = Some((stamps, Arc::clone(&masks)));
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
