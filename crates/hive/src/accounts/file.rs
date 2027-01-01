//! A new order of the accounts, written into the accounts file of the home ([`write`]).
//!
//! It is the one thing that Hive writes into that file, and it does so on the person's command alone. The
//! text is made by `hive_registry::kinds::accounts::reordered`, which changes the key `order` and no other
//! byte. Here the file is read, held to what the command may touch, and written whole: a file beside it
//! first, and then a rename over it, so that nobody reads half a file. The new file is its owner's alone until it
//! gets the rights that the file has, and stays so where the system does not give it those. It is made as the
//! setup makes the settings of a harness anew (`crate::setup::claude::files`).
//!
//! The rename is the act of the command. Whether the command is the person's still is asked last, once all the
//! rest is done. The file is then read once more, and left alone where somebody changed it since. Whatever keeps
//! the new order out takes the file beside away again. Only a daemon that is killed in between leaves it there,
//! under the rights of the file or for its owner alone, and the next start takes it away ([`clears`]), or the next
//! new order.
//!
//! A file that is a symbolic link is refused. Its target may lie in a repository of the person's own files, and
//! Hive writes into none. Another name of the same file, a hard link, is not seen: it keeps the text of before,
//! since the new file is another one. The new file has the mode of the old one, or on Windows its access list. A
//! group of its own, an access list beside the mode, the mark `hidden` and a named stream do not come with it.

use std::io;
use std::path::Path;

use hive_core::id::AccountId;
use hive_registry::kinds::accounts::{ACCOUNTS_FILE, NotReordered, reordered};

use crate::setup::claude::files::{Files, beside};

/// Why a new order was not written. The file stands as it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unwritten {
    /// The new order does not fit the file.
    Order(NotReordered),
    /// The home holds no accounts file.
    None,
    /// The file is a symbolic link.
    Link,
    /// Somebody changed the file while the new order was written.
    Changed,
    /// The system refused to read or to write it.
    System,
    /// The command was not taken any more as the order was to be written.
    Refused,
}

/// Puts the accounts of the file in the home `home` into the order `order`, where they stand in the order
/// `seen`, and gives the order that stood before. `still` says whether the command is taken still.
pub fn write(
    files: &dyn Files,
    home: &Path,
    order: &[AccountId],
    seen: &[AccountId],
    still: &dyn Fn() -> bool,
) -> Result<Vec<AccountId>, Unwritten> {
    let file = home.join(ACCOUNTS_FILE);
    no_link(files, &file)?;
    let bytes = files.read(&file).map_err(|_| Unwritten::System)?;
    // Without the file the list is empty, so whoever saw an account saw another order.
    let gone = || match seen {
        [] => Unwritten::None,
        _ => Unwritten::Order(NotReordered::Changed),
    };
    let bytes = bytes.ok_or_else(gone)?;
    let text = core::str::from_utf8(&bytes).map_err(|_| Unwritten::Order(NotReordered::Unread))?;
    let new = reordered(text, order, seen).map_err(Unwritten::Order)?;
    let put = replace(files, &file, (&bytes, new.text.as_bytes()), still);
    if put.is_err() {
        // A full disk leaves half a file there.
        let _ = files.remove(&beside(&file));
    }
    put.map(|()| new.before)
}

/// Takes away what a daemon that was killed while it wrote a new order left beside the accounts file of a home.
pub fn clears(files: &dyn Files, home: &Path) {
    // Where the system keeps it there, the next new order says so.
    let _ = files.remove(&beside(&home.join(ACCOUNTS_FILE)));
}

/// Refuses a file that is a symbolic link.
fn no_link(files: &dyn Files, file: &Path) -> Result<(), Unwritten> {
    match files.link(file) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(Unwritten::Link),
        Err(_) => Err(Unwritten::System),
    }
}

/// Puts a file with the bytes `now` in the place of the one that holds `was`, with its rights, where `still` says
/// so at the end.
fn replace(
    files: &dyn Files,
    file: &Path,
    (was, now): (&[u8], &[u8]),
    still: &dyn Fn() -> bool,
) -> Result<(), Unwritten> {
    let system = |_: io::Error| Unwritten::System;
    let rights = files.rights(file).map_err(system)?;
    let new = beside(file);
    match files.create_own(&new, now) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            // A file that an earlier command left there, which a daemon that was killed does.
            files.remove(&new).map_err(system)?;
            files.create_own(&new, now).map_err(system)?;
        }
        made => made.map_err(system)?,
    }
    if let Some(rights) = &rights {
        // Where the system refuses them, the file stays its owner's alone.
        let _ = files.put_rights(&new, rights);
    }
    if !still() {
        return Err(Unwritten::Refused);
    }
    no_link(files, file)?;
    if files.read(file).map_err(system)?.as_deref() != Some(was) {
        return Err(Unwritten::Changed);
    }
    files.rename(&new, file).map_err(system)
}
