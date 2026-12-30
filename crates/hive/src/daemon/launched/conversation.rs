//! Where the harness keeps the conversation of a session that Hive launched, so that the daemon follows that one
//! file, and those of the workers of that session, also where the person did not list the folder of the transcripts
//! of the profile (`crate::import`).
//!
//! The launch keeps the folder of the profile in the folder of the session ([`PROFILE`]), before the harness starts.
//! The name of that folder is the id that Hive gave the session, and the harness names the file by it. No event holds
//! the profile: the log names no folder of a transcript.
//!
//! **It stays once the session has ended**, unlike what else the part keeps there: the person reads a conversation for
//! as long as the harness keeps its file. A session that a build before this one launched has none.
//!
//! Only the home says it, by a file that is the user's own and that no one else may change. A name that is no id of the
//! harness's form, as one with a separator, and a profile that is no whole path name no conversation.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_claude::transcript::file::is_session_id;
use hive_core::id::ExternalId;
use serde::{Deserialize, Serialize};

use super::part::{SESSIONS, folders_in};
use crate::daemon::home::{read_own, write_own_file};
use crate::doctor::machine::within;
use crate::import::folders::{Looks, Rule, own_listed, own_listed_by};
use crate::import::handle::wanting;
use crate::setup::past::projects;

/// The file in the folder of a session that names the profile on which it was launched.
pub const PROFILE: &str = "profile.json";

/// The most bytes of it that are read.
const MOST: usize = 64 * 1024;

/// The most that the look at the folder of a profile may take.
const LOOK_MOST: Duration = Duration::from_secs(20);

/// What the file holds.
#[derive(Serialize, Deserialize)]
struct Of {
    profile: String,
}

/// Keeps in `folder`, the folder of a session, that it is launched on `profile`. A profile whose path is no text is not
/// kept, and nobody follows the conversation then.
pub(crate) fn keep(folder: &Path, profile: &Path) -> io::Result<()> {
    let Some(profile) = profile.to_str() else {
        return Ok(());
    };
    let of = Of {
        profile: profile.to_owned(),
    };
    let bytes = serde_json::to_vec(&of).map_err(io::Error::other)?;
    write_own_file(folder, PROFILE, &bytes).map(|_| ())
}

/// The sessions that Hive launched, as their folders under the home say it.
#[derive(Default)]
pub struct Conversations {
    /// Those whose file was read, by their folders: it is written once and never changed.
    known: BTreeMap<PathBuf, (PathBuf, ExternalId)>,
}

impl Conversations {
    /// The harness's ids of the sessions that `home` launched, by the folder of the transcripts of their profile.
    ///
    /// # Errors
    ///
    /// Where the folder of the sessions does not list: which they are is not known then.
    pub fn of(&mut self, home: &Path) -> io::Result<BTreeMap<PathBuf, BTreeSet<ExternalId>>> {
        // A set, as every session of the home is looked up in it at each tick.
        let folders: BTreeSet<PathBuf> = folders_in(&home.join(SESSIONS))?.into_iter().collect();
        self.known.retain(|folder, _| folders.contains(folder));
        for folder in folders {
            if !self.known.contains_key(&folder)
                && let Some(told) = told(&folder)
            {
                self.known.insert(folder, told);
            }
        }
        let mut of: BTreeMap<PathBuf, BTreeSet<ExternalId>> = BTreeMap::new();
        for (transcripts, session) in self.known.values() {
            of.entry(transcripts.clone())
                .or_default()
                .insert(session.clone());
        }
        Ok(of)
    }
}

/// The folder of the transcripts and the id of the session of `folder`, where both are known.
fn told(folder: &Path) -> Option<(PathBuf, ExternalId)> {
    let name = folder.file_name()?.to_str()?;
    if !is_session_id(name) {
        return None;
    }
    let of: Of = serde_json::from_slice(&read_own(&folder.join(PROFILE), MOST).ok()?).ok()?;
    let profile = PathBuf::from(of.profile);
    if !profile.is_absolute() {
        return None;
    }
    Some((projects(&profile), ExternalId::from_reported(name).ok()?))
}

/// The folder of the transcripts of `profile`.
pub fn transcripts(profile: &Path) -> PathBuf {
    projects(profile)
}

/// Why the daemon would not read the conversation of a session on `profile`, as where another user can write into the
/// folder of its transcripts: by the rule by which it reads one. A folder that is not there yet is made by the harness,
/// so the profile is judged in its place ([`NotYet`]), by the rights on it: where those that it hands down to what is
/// made in it are others, this is a guess until the folder is there. `None` where nothing speaks against it.
pub fn refused(profile: &Path) -> Option<io::Error> {
    let profile = profile.to_owned();
    let looked = within(LOOK_MOST, move || {
        let looks = Looks::default();
        let missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
        Ok(match own_listed(&projects(&profile), &looks) {
            Err(error) if missing(&error) => own_listed_by(&profile, &NotYet(&looks))
                .err()
                .filter(|error| !missing(error)),
            judged => judged.err(),
        })
    });
    // That the system has no more open files says nothing of the folder.
    looked.unwrap_or_else(Some).filter(|error| !wanting(error))
}

/// The rule of a profile in which no transcripts lie yet. It may be a link, as a profile that the person moved to
/// another drive: the folder of the transcripts will lie in the folder that it leads to, and that one is held to the
/// rule of a listed folder, as what is made in it on Windows takes its rights. The link itself is an entry of the way.
struct NotYet<'a>(&'a Looks);

impl Rule for NotYet<'_> {
    fn listed(&self, folder: &Path) -> io::Result<()> {
        self.0.listed(&self.0.canonical(folder)?)
    }

    fn above(&self, folder: &Path) -> io::Result<()> {
        self.0.above(folder)
    }

    fn entry(&self, entry: &Path) -> io::Result<Option<PathBuf>> {
        self.0.entry(entry)
    }

    fn canonical(&self, folder: &Path) -> io::Result<PathBuf> {
        self.0.canonical(folder)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    /// Lets another account write into the folder `path`, or the user alone.
    pub(crate) fn others_may_write(path: &Path, others: bool) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = if others { 0o777 } else { 0o700 };
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                .expect("its mode");
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let theirs = if others { "(A;OICI;FA;;;BU)" } else { "" };
            let user = acl::user_text();
            acl::set_dacl(
                path,
                &format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY){theirs}"),
            );
        }
        #[cfg(not(any(unix, windows)))]
        let _ = (path, others);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_testkit::runner::home::Home;

    use super::testing::others_may_write;
    use super::*;
    use crate::daemon::home::testing::let_others_write;
    use crate::daemon::placing::world::links;

    const ONE: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";
    const TWO: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a61";

    /// The home of a test, the folder of a profile in it, and what `of` gives.
    fn home(name: &str) -> (Home, PathBuf) {
        let home = Home::new(name).expect("a home");
        let profile = home.folder().join("profile");
        (home, profile)
    }

    fn sessions(of: &BTreeMap<PathBuf, BTreeSet<ExternalId>>, profile: &Path) -> Vec<String> {
        let of = of.get(&profile.join("projects")).into_iter().flatten();
        of.map(|session| session.as_str().to_owned()).collect()
    }

    #[test]
    fn each_launched_session_is_known_with_the_transcripts_of_its_profile() {
        let (home, profile) = home("conversations");
        let mut conversations = Conversations::default();
        let none = conversations
            .of(home.folder())
            .expect("a home of no launch");
        assert!(none.is_empty());
        let folder = |name: &str| home.folder().join(SESSIONS).join(name);
        keep(&folder(ONE), &profile).expect("it is kept");
        let of = conversations.of(home.folder()).expect("they list");
        assert_eq!(sessions(&of, &profile), [ONE]);
        // One that comes later, and one that an earlier build launched.
        let other = home.folder().join("other");
        keep(&folder(TWO), &other).expect("it is kept");
        fs::create_dir_all(folder("0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a62")).expect("a folder");
        let of = conversations.of(home.folder()).expect("they list");
        assert_eq!(sessions(&of, &profile), [ONE]);
        assert_eq!(sessions(&of, &other), [TWO]);
        assert_eq!(of.len(), 2);
        // One whose folder went is none.
        fs::remove_dir_all(folder(ONE)).expect("it goes");
        let of = conversations.of(home.folder()).expect("they list");
        assert_eq!(of.len(), 1);
    }

    #[test]
    fn a_name_that_is_no_id_and_a_profile_that_is_no_whole_path_name_no_conversation() {
        let (home, profile) = home("no-conversations");
        let sessions = home.folder().join(SESSIONS);
        for name in ["notes", "0F6C1A52-3B9E-4D07-8A1F-5C2E7B9D4A60"] {
            keep(&sessions.join(name), &profile).expect("it is kept");
        }
        keep(&sessions.join(ONE), Path::new("profile")).expect("it is kept");
        write_own_file(&sessions.join(TWO), PROFILE, b"{").expect("it is written");
        let of = Conversations::default()
            .of(home.folder())
            .expect("they list");
        assert!(of.is_empty(), "{of:?}");
    }

    /// Whoever may write the file would choose which folder the daemon reads.
    #[test]
    fn a_kept_profile_that_another_user_can_write_names_no_conversation() {
        let (home, profile) = home("conversations-of-others");
        let folder = home.folder().join(SESSIONS).join(ONE);
        keep(&folder, &profile).expect("it is kept");
        let_others_write(&folder.join(PROFILE));
        let of = Conversations::default().of(home.folder());
        assert!(of.expect("they list").is_empty());
        keep(&folder, &profile).expect("it is kept");
        let of = Conversations::default().of(home.folder());
        assert_eq!(sessions(&of.expect("they list"), &profile), [ONE]);
    }

    #[test]
    fn a_folder_that_another_user_can_write_into_is_refused_before_a_launch() {
        let (_home, profile) = home("refused");
        assert!(refused(&profile).is_none(), "no profile is there yet");
        fs::create_dir_all(&profile).expect("a profile");
        others_may_write(&profile, false);
        assert!(refused(&profile).is_none(), "no session ran there yet");
        others_may_write(&profile, true);
        assert!(refused(&profile).is_some(), "its transcripts come into it");
        others_may_write(&profile, false);
        #[cfg(windows)]
        {
            // What is made in the profile takes a right to add files, as the root of a drive gives it to every user.
            use crate::daemon::home::testing::acl;
            let user = acl::user_text();
            let dacl = format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;0x2;;;BU)");
            acl::set_dacl(&profile, &dacl);
            assert!(refused(&profile).is_some(), "its transcripts will take it");
            others_may_write(&profile, false);
        }
        let transcripts = profile.join("projects");
        fs::create_dir_all(&transcripts).expect("the transcripts");
        others_may_write(&transcripts, false);
        assert!(refused(&profile).is_none());
        others_may_write(&transcripts, true);
        assert!(refused(&profile).is_some());
        others_may_write(&transcripts, false);
    }

    /// A profile that is a link is judged by the folder that it leads to, before its first session as after it, and so
    /// is each folder on the way there, that of another link among them.
    #[test]
    fn a_profile_that_is_a_link_is_refused_only_where_the_folder_behind_it_is() {
        let (home, _) = home("refused-link");
        let [links_at, between, holds] =
            ["links", "between", "holds"].map(|name| home.folder().join(name));
        let real = holds.join("moved");
        for folder in [&links_at, &between, &real] {
            fs::create_dir_all(folder).expect("a folder on the way");
            others_may_write(folder, false);
        }
        let profile = links_at.join("profile");
        links(&real, &between.join("link"));
        links(&between.join("link"), &profile);
        let look = || refused(&profile).map(|error| error.to_string());
        assert_eq!(look(), None, "no session ran there yet");
        others_may_write(&real, true);
        assert!(look().is_some(), "its transcripts come into it");
        others_may_write(&real, false);
        for folder in [&holds, &between, &links_at] {
            others_may_write(folder, true);
            assert!(look().is_some(), "{}", folder.display());
            others_may_write(folder, false);
        }
        assert_eq!(look(), None);
        let transcripts = real.join("projects");
        fs::create_dir_all(&transcripts).expect("the transcripts");
        others_may_write(&transcripts, false);
        assert_eq!(look(), None);
    }
}
