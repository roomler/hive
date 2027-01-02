//! Where a session of Claude Code worked and on which profile, by the file of its conversation, for whoever starts the
//! harness on it once more.
//!
//! The harness finds a conversation by the folder in which it is started, on the profile on which it is started, and
//! nowhere else. It keeps the file in `projects/<name of the folder>/<id>.jsonl` of the profile, where the name is
//! the path of the folder in which the session began with a `-` in the place of each sign that is no letter and no
//! digit of ASCII. So the name alone gives no path: `a-b` and `a/b` have one name. Each line of a prompt or an answer
//! says the folder in which the session stood then (`cwd`), which changes with a `cd`. The first line of the session
//! whose folder has the name of the folder of the file says where the session began. On a system that keeps no two
//! names apart by the case of their letters ([`IS_CASELESS`]) the two names may differ in it: a terminal that stands
//! in `c:\orchard` writes into the folder that one in `C:\Orchard` made.
//!
//! **Who says it.** The file, which the session itself can write. So what it says decides where the harness starts
//! and nothing else, and it starts there with the rules of every launch. A line counts that is of this session and
//! says a whole path, with no step to the folder above. Where the lines name two such folders, as `a/b` and `a-b`, nobody
//! can say in which of them the session began, and no folder is said. The file is the one that the importer bound, judged as at
//! each read ([`super::shelf`]).
//!
//! **A file that another account could write for a time** says no folder at all, also once the importer reads on in
//! it from its end: what stands before that byte may be of that account
//! ([`Place::from`](crate::import::find::Place::from)), and it would name the folder from which the harness takes its
//! settings and its hooks.
//!
//! No path found here is said in an answer, an event or a log.

use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use hive_api::contract::transcripts::UnreadWhy;
use hive_claude::sessions::profile_of;
use hive_core::time::Timestamp;
use serde::Deserialize;

use super::file::Key;
use super::shelf::{Imported, why};
use crate::import::folders::Looks;

/// How many bytes of the begin of a conversation are read for its folder, one after the other until one holds the
/// line that says it. That is the line of the first prompt, which stands behind a few lines of the harness. It says
/// the folder behind its words, which may be a pasted picture.
const HEADS: [usize; 3] = [256 * 1024, 2 * 1024 * 1024, 32 * 1024 * 1024];

/// Whether a folder of this system is the same whatever the case of the letters of its name, as the system sets it up.
const IS_CASELESS: bool = cfg!(any(windows, target_os = "macos"));

/// The longest name that the harness gives a folder whole. A longer one is cut there, with a sign of its own behind it.
const NAMED_WHOLE: usize = 200;

/// Where a session worked, as the file of its conversation says it.
#[derive(Clone, PartialEq, Eq)]
pub struct Left {
    /// The folder of the profile.
    pub profile: PathBuf,
    /// The folder in which the session began, as the file says it. It may be gone or moved since, which whoever goes on
    /// there has to look at. It may also lie on a share of a network, which the daemon asks for by the rule for the
    /// folder of a session alone (docs/concepts/session.md, The folder).
    pub workspace: PathBuf,
    /// How long the file is.
    pub length: u64,
    /// When it was last written.
    pub written: Timestamp,
}

impl core::fmt::Debug for Left {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Left")
            .field("length", &self.length)
            .field("written", &self.written)
            .finish_non_exhaustive()
    }
}

impl Imported {
    /// Where the session of `key` worked, and how the file of its conversation is now.
    ///
    /// # Errors
    ///
    /// Why it is not known: the reason for which its conversation does not read, [`UnreadWhy::Refused`] where another
    /// account may have written the begin of the file, and [`UnreadWhy::Other`] where the file says no folder or two of
    /// one name, or lies in no profile.
    pub fn left(&self, key: &Key, looks: &Looks) -> Result<Left, UnreadWhy> {
        let place = self.place(key)?;
        if place.from() > 0 {
            return Err(UnreadWhy::Refused);
        }
        // Before the read: what is written meanwhile makes the next look differ.
        let Some(glance) = place.glance() else {
            // A glance says nothing of why it gives none.
            let opened = place.open(looks).map_err(why);
            return Err(opened.err().unwrap_or(UnreadWhy::NotLooked));
        };
        let (listed, under) = place.lies();
        let named = under.parent().and_then(Path::to_str);
        let named = named.ok_or(UnreadWhy::Other)?;
        let file = place.open(looks).map_err(why)?;
        let mut workspace = None;
        for most in HEADS {
            let head = file.read_at(0, most).map_err(why)?;
            workspace = began_in(&head, named, key.harness_id.as_str());
            if workspace.is_some() || head.len() < most {
                break;
            }
        }
        let written = glance.modified.and_then(|written| {
            let since = written.duration_since(UNIX_EPOCH).ok()?;
            Timestamp::from_unix_millis(i64::try_from(since.as_millis()).ok()?).ok()
        });
        let left = (profile_of(listed).zip(workspace)).zip(written);
        let ((profile, workspace), written) = left.ok_or(UnreadWhy::Other)?;
        Ok(Left {
            profile: profile.to_owned(),
            workspace,
            length: glance.length,
            written,
        })
    }
}

/// The folder in which the session began that the harness calls `id`, whose conversation begins with `head` and lies
/// in a folder that the harness named `named`: the one of its own lines that has this name. `None` where they say two of
/// them, since one name may be that of two folders.
fn began_in(head: &[u8], named: &str, id: &str) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Line {
        #[serde(rename = "sessionId")]
        session: String,
        cwd: String,
    }
    let mut folders = head
        .split(|byte| *byte == b'\n')
        // A list of texts would read as one too.
        .filter(|line| line.starts_with(b"{"))
        .filter_map(|line| serde_json::from_slice::<Line>(line).ok())
        .filter(|line| line.session == id && is_named(&line.cwd, named))
        .filter(|line| is_whole(Path::new(&line.cwd)))
        .map(|line| line.cwd);
    let first = folders.next()?;
    (folders.all(|folder| is_same(&folder, &first))).then(|| PathBuf::from(first))
}

/// Whether two paths or two names are one on this system, as far as the case of their letters goes.
fn is_same(one: &str, other: &str) -> bool {
    one == other || (IS_CASELESS && one.eq_ignore_ascii_case(other))
}

/// Whether `folder` is a whole path with no step to the folder above, which a system can open.
fn is_whole(folder: &Path) -> bool {
    let steps_up = folder.components().any(|one| one == Component::ParentDir);
    folder.is_absolute() && !steps_up && !folder.as_os_str().as_encoded_bytes().contains(&0)
}

/// Whether the harness names the folder `folder` `named`. It counts the signs as JavaScript does, so that a sign beyond
/// the first 65,536 of Unicode is two.
fn is_named(folder: &str, named: &str) -> bool {
    let name: String = (folder.encode_utf16())
        .map(|unit| {
            let sign = char::from_u32(unit.into()).filter(char::is_ascii_alphanumeric);
            sign.unwrap_or('-')
        })
        .collect();
    if name.len() <= NAMED_WHOLE {
        return is_same(&name, named);
    }
    let cut = named.split_at_checked(NAMED_WHOLE);
    cut.is_some_and(|(cut, sign)| is_same(cut, &name[..NAMED_WHOLE]) && sign.starts_with('-'))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;

    use hive_adapter::Observed;
    use hive_claude::adapter::HARNESS;
    use hive_core::id::{ExternalId, SessionId};
    use hive_testkit::runner::home::Home;
    use serde_json::Value;

    use super::*;
    use crate::import::folders;
    use crate::import::importer::{Importer, Keep, Part, Progressing};

    /// A whole path of this system that ends in `folder`.
    fn whole(folder: &str) -> String {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        format!("{root}{folder}")
    }

    /// The name that the harness gives it: each row is written out, and not computed.
    fn named(rest: &str) -> String {
        let root = if cfg!(windows) { "C--" } else { "-" };
        format!("{root}{rest}")
    }

    #[test]
    fn a_folder_has_the_name_that_the_harness_gives_it() {
        for (folder, name) in [
            ("orchard", "orchard"),
            ("orchard.v2/old trees", "orchard-v2-old-trees"),
            ("orchard_1", "orchard-1"),
            ("\u{e4}pfel", "-pfel"),
            ("\u{1f34e}", "--"),
        ] {
            assert!(is_named(&whole(folder), &named(name)), "{folder}");
        }
        assert!(!is_named(&whole("orchard"), &named("orchards")));
        assert!(!is_named(&whole("orchards"), &named("orchard")));
        let long = whole(&"a".repeat(300));
        let cut = &long.replace(|sign: char| !sign.is_ascii_alphanumeric(), "-")[..NAMED_WHOLE];
        assert!(is_named(&long, &format!("{cut}-1x2y3z")));
        assert!(!is_named(&long, &named("b")));
        for whole in [cut.to_owned(), format!("{cut}a")] {
            assert!(!is_named(&long, &whole), "{whole} is that of another");
        }
    }

    /// One folder of Windows or macOS has names that differ in the case of their letters, and each of them is a
    /// folder of its own on Linux.
    #[test]
    fn a_folder_has_one_name_in_any_case_where_the_system_says_so() {
        let is_one = cfg!(any(windows, target_os = "macos"));
        let long = "a".repeat(300);
        for (folder, name) in [("Orchard", "orchard"), ("orchard", "ORCHARD")] {
            let (folder, name) = (whole(folder), named(name));
            assert_eq!(is_named(&folder, &name), is_one, "{folder}");
        }
        let cut = named(&long[..NAMED_WHOLE - named("").len()]);
        let upper = cut.to_ascii_uppercase();
        assert!(is_named(&whole(&long), &format!("{cut}-1x2y3z")));
        assert_eq!(is_named(&whole(&long), &format!("{upper}-1x2y3z")), is_one);
        #[cfg(windows)]
        assert!(
            is_named("c:\\orchard", "C--orchard"),
            "the small letter of a drive"
        );
    }

    /// The session began in the folder whose name its file's folder has, wherever it stood first or later. A line that
    /// is none, one that says no folder, one of another session and one that is cut at the end say nothing.
    #[test]
    fn a_session_began_in_the_folder_that_has_the_name_of_that_of_its_file() {
        let of = |id: &str, folder: &str| {
            serde_json::json!({"type": "user", "sessionId": id, "cwd": folder}).to_string()
        };
        let at = |folder: &str| of(ID, folder);
        let began_in = |head: &[u8], named: &str| began_in(head, named, ID);
        let (own, other) = (whole("orchard"), whole("orchard/trees"));
        let lines = [
            r#"{"type":"mode","mode":"normal"}"#.to_owned(),
            "no line".to_owned(),
            of("another", &whole("Orchard")),
            of("another", &own),
            serde_json::json!([ID, own]).to_string(),
            at(&other),
            at(&own),
            at(&other),
        ];
        let head = lines.join("\n");
        let found = began_in(head.as_bytes(), &named("orchard"));
        assert_eq!(found, Some(PathBuf::from(&own)));
        assert_eq!(began_in(head.as_bytes(), &named("field")), None);
        let cut = head.find(&at(&own)).expect("its line") + 20;
        assert_eq!(began_in(&head.as_bytes()[..cut], &named("orchard")), None);
    }

    /// Two folders have one name where they differ in a sign that is no letter and no digit, and nobody can say which one
    /// it was.
    #[test]
    fn a_session_whose_lines_say_two_folders_of_one_name_began_in_none() {
        let line = |folder: &str| serde_json::json!({"sessionId": ID, "cwd": whole(folder)});
        let of = |lines: [&str; 3]| {
            let lines = lines.map(|folder| format!("{}\n", line(folder))).concat();
            began_in(lines.as_bytes(), &named("field-orchard"), ID)
        };
        let own = Some(PathBuf::from(whole("field/orchard")));
        assert_eq!(of(["field/orchard", "trees", "field/orchard"]), own);
        assert_eq!(of(["field/orchard", "trees", "field-orchard"]), None);
        // One folder on a system that keeps no two cases apart, and another name on one that does.
        assert_eq!(of(["field/orchard", "trees", "field/Orchard"]), own);
    }

    /// A path that is not whole names a folder of whoever asks, one with a step up another one than it seems to, and
    /// one with a zero byte none. The next line that says a whole one counts.
    #[test]
    fn a_folder_that_is_no_whole_path_is_none() {
        let zero = whole("or\0chard");
        let (up, twice) = (whole("field/../orchard"), whole("field/./orchard"));
        for (folder, name) in [
            ("orchard", "orchard".to_owned()),
            (up.as_str(), named("field----orchard")),
            (zero.as_str(), named("or-chard")),
        ] {
            assert!(is_named(folder, &name), "the premise: {name}");
            let line = serde_json::json!({"sessionId": ID, "cwd": folder}).to_string();
            assert_eq!(began_in(line.as_bytes(), &name, ID), None, "{name}");
        }
        let line = serde_json::json!({"sessionId": ID, "cwd": twice}).to_string();
        let found = began_in(line.as_bytes(), &named("field---orchard"), ID);
        assert_eq!(found, Some(PathBuf::from(twice)), "the premise");
    }

    /// The id of the harness of the session of the tests.
    const ID: &str = "10000000-0000-4000-8000-000000000001";

    /// The log of an importer that takes each part.
    #[derive(Default)]
    struct Log(Vec<Value>);

    impl Keep for Log {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            Ok(self.0.clone())
        }

        fn take(&mut self, _: Part<'_>, progress: Progressing) -> io::Result<Observed> {
            let observed = Observed::default();
            self.0.extend(progress(&observed));
            Ok(observed)
        }
    }

    /// Whether others may write into `folder`, and what it holds from then on.
    fn others_write_into(folder: &Path, others: bool) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = if others { 0o777 } else { 0o700 };
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).expect("its mode");
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
            let theirs = if others { "(A;OICI;FW;;;BU)" } else { "" };
            acl::set_dacl(folder, &format!("{mine}{theirs}"));
        }
    }

    /// A conversation in a profile of a home of its own, and an importer that reads it.
    struct World {
        home: Home,
        worked: PathBuf,
        file: PathBuf,
        importer: Importer,
        log: Log,
        key: Key,
    }

    impl World {
        /// The conversation holds `lines`, made for the folder in which the session works. Others may write into its
        /// folder where `others` says so.
        fn of(name: &str, others: bool, lines: impl Fn(&Path) -> String) -> Self {
            let home = Home::new(name).expect("a home");
            let worked = home.folder().join("orchard");
            let named = worked.to_str().expect("a path");
            let named = named.replace(|sign: char| !sign.is_ascii_alphanumeric(), "-");
            let projects = home.folder().join("up").join("projects");
            let folder = projects.join(named);
            let file = folder.join(format!("{ID}.jsonl"));
            fs::create_dir_all(&folder).expect("its folder");
            fs::write(&file, lines(&worked)).expect("the file");
            others_write_into(&folder, others);
            assert!(folders::add(home.folder(), HARNESS, &projects).expect("the list"));
            let mut log = Log::default();
            let importer = Importer::start(home.folder(), HARNESS, |_| None, &mut log);
            let harness_id = ExternalId::from_reported(ID).expect("an id");
            let key = Key {
                session: SessionId::derived(&HARNESS.parse().expect("its name"), None, &harness_id),
                harness_id,
                worker: None,
            };
            let mut world = Self {
                home,
                worked,
                file,
                importer: importer.expect("the importer starts"),
                log,
                key,
            };
            world.tick();
            world
        }

        fn tick(&mut self) {
            self.importer.tick(&mut self.log);
        }

        fn left(&self) -> Result<Left, UnreadWhy> {
            Imported::new(self.home.folder()).left(&self.key, &Looks::default())
        }

        fn stop(mut self) {
            self.importer.stop(&mut self.log);
        }
    }

    /// A line of the session, which works in `worked`, with the words `said`.
    fn said(worked: &Path, said: &str) -> String {
        let line = serde_json::json!({"message": said, "sessionId": ID, "cwd": worked});
        format!("{line}\n")
    }

    /// The importer finds the file, the folder that it says and how it is now.
    #[test]
    fn a_conversation_says_where_it_was_left() {
        // The harness says the folder behind the words of the prompt, here a picture of more than the first two heads.
        for (name, length, is_first) in [
            ("transcript-left", 1, false),
            ("transcript-left-long", HEADS[1], false),
            ("transcript-left-first", 1, true),
        ] {
            let prompt = "x".repeat(length);
            let world = World::of(name, false, |worked| {
                let line = format!(
                    r#"{{"message":"{prompt}","sessionId":"{ID}","cwd":{}}}"#,
                    serde_json::json!(worked)
                );
                let mode = format!(r#"{{"type":"mode","sessionId":"{ID}"}}"#);
                if is_first {
                    return format!("{line}\n{mode}\n");
                }
                format!("{mode}\n{line}\n{}", said(worked, "on"))
            });
            let found = world.left();
            let found = found.unwrap_or_else(|why| panic!("{name}: {why:?}"));
            assert_eq!(found.workspace, world.worked);
            assert_eq!(found.profile, world.home.folder().join("up"));
            let held = fs::metadata(&world.file).expect("the file");
            assert_eq!(found.length, held.len());
            let written = held.modified().expect("its time");
            let written = written.duration_since(UNIX_EPOCH).expect("after 1970");
            let millis = i64::try_from(written.as_millis()).expect("a time");
            assert_eq!(found.written.unix_millis(), millis);
            world.stop();
        }
    }

    /// The reason is the one for which the conversation does not read.
    #[test]
    fn a_conversation_that_is_gone_says_so() {
        let world = World::of("transcript-left-gone", false, |worked| said(worked, "one"));
        assert!(world.left().is_ok(), "the premise");
        fs::remove_file(&world.file).expect("it goes");
        assert_eq!(world.left(), Err(UnreadWhy::Gone));
        world.stop();
    }

    /// Once another account could write the file, it says no folder, also after the importer read on from its end:
    /// the lines before that may be of that account.
    #[test]
    fn a_file_that_another_account_could_write_names_no_folder() {
        let mut world = World::of("transcript-left-others", true, |worked| said(worked, "one"));
        assert!(world.left().is_err(), "another account may write it");
        let folder = world.file.parent().expect("its folder").to_owned();
        others_write_into(&folder, false);
        world.tick();
        let lines = ["one", "two"].map(|words| said(&world.worked, words));
        fs::write(&world.file, lines.concat()).expect("the harness writes on");
        world.tick();
        let place = Imported::new(world.home.folder()).place(&world.key);
        assert!(place.expect("it is read on").from() > 0, "the premise");
        let refused = Err(UnreadWhy::Refused);
        assert_eq!(world.left(), refused, "its begin may be theirs");
        world.stop();
    }
}
