//! Where the import of each transcript got to, as the log holds it.
//!
//! Each batch of an import ends with one event `import.progressed` (a kind that block B13 asks of
//! the ledger in the name of B03): the key of the transcript, which names the harness's id of its
//! session and of its worker and no place ([`hive_claude::transcript::file::Of::key`]), the
//! resume that the adapter gave, how far the follower read and the head of the file. At its start
//! the daemon reads the last of them for each key from the log, and the follower goes on from it.
//! A transcript with no progress in the log is read from its start.
//!
//! The importer writes a progress only where a transcript's position moved, at most once a minute
//! for a transcript, once more where it first finds nothing new after what it read, with every part
//! that writes an event of a made id, and at its stop ([`super::importer`]), so that the events of
//! the kind grow with the minutes of reading and not with its parts. The store gives no read of the
//! last event of a kind for each transcript yet: until it does, the daemon reads every event of the
//! kind at its start, and that rate bounds them.
//!
//! The body of the event, as the contract change asks it:
//!
//! ```json
//! {"harness":"claude-code","transcript":"<session>[.<worker>]","resume":"<resume>"|null,
//!  "read":<bytes>,"head":"<16 hex>"|null,"lines":<count>,"skipped":<count>}
//! ```
//!
//! `lines` counts the whole lines up to `read`, those that were passed over among them, and `skipped`
//! the readings that the adapter dropped and the lines that were passed over, as too long to hand
//! on or as a marked file was read on from its end. Both count since the transcript was last read
//! from its start. So a progress that read bytes always counts a line, which the store holds it to. A body that does not read, or that is of another harness, is passed over.
//!
//! `hive import transcripts` shows the progress of the import of a folder from the same events
//! ([`transcripts`]), which it reads through the API, page by page: it keeps where it read to and
//! reads only the pages after it at each look, and it waits for a bounded number of looks in which
//! nothing moved ([`STILL_MOST`]), then ends with a note. At each look it takes one look of the
//! follower at each file, within the bounds of a look, as the importer does, and it keeps how far
//! its looks scanned a line with no end yet ([`Looked`]), so that such a line is scanned on from
//! where the last look stopped and is read once, never whole at every look.
//!
//! The daemon may refuse the events to whoever runs the command, as what only the person reads. The
//! folder is on the list by then and the daemon imports it, so the command says that, and that the
//! progress is the person's to read, in the words of the daemon ([`Unasked::ThePersons`]).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive_adapter::Resume;
use hive_api::contract::error::{ErrorCode, Problem};
use serde_json::{Value, json};

use super::follow::{self, BOUNDS, Bounds, Files, Followed, Head, Look};
use super::{folders, walk};
use crate::cli::client::{Answered, Client};
use crate::cli::out::text::printable;
use crate::daemon::sources::Deadline;
use crate::setup::shell::quoted;

/// The stored name of the kind of the progress of an import.
pub const KIND: &str = "import.progressed";

/// Where the import of one transcript got to.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Progress {
    /// The resume that the adapter gave with the last part, `None` before the first.
    pub resume: Option<Resume>,
    /// How the follower kept the file.
    pub followed: Followed,
    /// The whole lines read since the transcript was last read from its start, those passed over
    /// among them.
    pub lines: u64,
    /// The readings dropped and the lines passed over since then.
    pub skipped: u64,
}

impl Progress {
    /// The body of the event `import.progressed` of this progress of the transcript `key` of
    /// `harness`.
    pub fn body(&self, harness: &str, key: &str) -> Value {
        json!({
            "harness": harness,
            "transcript": key,
            "resume": self.resume.as_ref().map(Resume::as_str),
            "read": self.followed.read,
            "head": self.followed.head.as_ref().map(|head| head.0.as_str()),
            "lines": self.lines,
            "skipped": self.skipped,
        })
    }

    /// The key and the progress that a body of `harness` states, or `None` where it does not read
    /// or is of another harness.
    pub fn of(harness: &str, body: &Value) -> Option<(String, Self)> {
        if body.get("harness")?.as_str()? != harness {
            return None;
        }
        let key = body.get("transcript")?.as_str()?.to_owned();
        let resume = match body.get("resume")? {
            Value::Null => None,
            Value::String(text) => Some(Resume::new(text.clone())?),
            _ => return None,
        };
        let head = match body.get("head")? {
            Value::Null => None,
            Value::String(text)
                if text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
            {
                Some(Head(text.clone()))
            }
            _ => return None,
        };
        let progress = Self {
            resume,
            followed: Followed {
                read: body.get("read")?.as_u64()?,
                head,
                scanned: None,
            },
            lines: body.get("lines")?.as_u64()?,
            skipped: body.get("skipped")?.as_u64()?,
        };
        Some((key, progress))
    }
}

/// The progress of every transcript, by its key.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Progressed(pub BTreeMap<String, Progress>);

impl Progressed {
    /// The last progress of each transcript of `harness`, from the bodies of the events
    /// `import.progressed` in the order of the log.
    pub fn read<'a>(harness: &str, bodies: impl IntoIterator<Item = &'a Value>) -> Self {
        let mut progressed = Self::default();
        progressed.fold(harness, bodies);
        progressed
    }

    /// Takes the bodies of later events `import.progressed` in, in the order of the log: the last
    /// progress of each transcript stands.
    pub fn fold<'a>(&mut self, harness: &str, bodies: impl IntoIterator<Item = &'a Value>) {
        for body in bodies {
            if let Some((key, progress)) = Progress::of(harness, body) {
                self.0.insert(key, progress);
            }
        }
    }
}

/// The pause between two looks of `hive import transcripts` at the progress of an import.
pub const SHOW_PAUSE: Duration = Duration::from_secs(1);

/// The bound of one request of `hive import transcripts` to the daemon.
pub const ASK_WAIT: Duration = Duration::from_secs(10);

/// The most events of one page that `hive import transcripts` asks for.
pub const PAGE: u32 = 1000;

/// The most looks in a row at which nothing of the import of a folder moved before
/// `hive import transcripts` ends its wait with a note: three minutes at [`SHOW_PAUSE`], past the
/// minute for which the importer may hold the progress of a transcript before it writes it.
pub const STILL_MOST: u32 = 180;

/// Where the import of the transcripts of a folder stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Summary {
    /// The transcripts that the walk found and that the importer takes from this folder.
    pub found: u64,
    /// Those read to their end: the follower finds no whole line after what was read.
    pub read: u64,
    /// The lines read of them.
    pub lines: u64,
    /// The readings skipped of them.
    pub skipped: u64,
    /// The transcripts passed over: a folder listed before this one, or a file found before this
    /// one under it, holds another file of the same key. The summary takes the first file of a key
    /// as the one read, as the importer binds a session that it did not bind before; after a move
    /// the importer may read another.
    pub passed: u64,
    /// The folders under this one that are not the user's own, or that others may write into,
    /// which the walk passes over with everything under them, as the importer passes them over.
    pub refused: u64,
    /// The transcripts under it that another account may write, which the walk passes over, as the
    /// importer passes them over.
    pub refused_transcripts: u64,
}

impl Summary {
    /// Where the import of the transcripts under `folder`, one of the folders `listed` in their
    /// order, stands by `progressed`, at one look of the follower at each file from the progress
    /// in the log alone. A file that the walk found and that went since is read to its end. A file
    /// of a key that a folder listed before holds in another file, or that a file found before it
    /// under the folder holds, is counted as passed over: the first is taken as the one read. A
    /// folder under it that is not the user's own is passed over with everything under it, and a
    /// transcript that another account may write is passed over, as the importer passes them over,
    /// and each is counted.
    pub fn of(listed: &[PathBuf], folder: &Path, progressed: &Progressed) -> std::io::Result<Self> {
        Self::looked(
            listed,
            folder,
            progressed,
            &follow::System,
            BOUNDS,
            &mut Looked::default(),
        )
    }

    /// Where the import stands as [`Summary::of`] says, at one look of `hive import transcripts`
    /// that goes on from how its looks before left each transcript (`looked`), and moves it on: one
    /// look of the follower at each file of `files` within `bounds`. A transcript whose progress
    /// in the log moved since is looked at from its new progress.
    pub fn looked(
        listed: &[PathBuf],
        folder: &Path,
        progressed: &Progressed,
        files: &dyn Files,
        bounds: Bounds,
        looked: &mut Looked,
    ) -> std::io::Result<Self> {
        // The folder as the list holds it, so that its files have the paths that the importer
        // finds.
        let at = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
        // The checks of the folders keep the answers of their looks over the accounts for this
        // look alone.
        let looks = folders::Looks::default();
        let walked = walk::transcripts(&at, &looks)?;
        let mut taken: BTreeMap<String, PathBuf> = BTreeMap::new();
        for before in listed.iter().take_while(|listed| **listed != at) {
            if folders::own_listed(before, &looks).is_err() {
                continue;
            }
            if let Ok(walked) = walk::transcripts(before, &looks) {
                for transcript in walked.found {
                    taken.entry(transcript.of.key()).or_insert(transcript.path);
                }
            }
        }
        let mut summary = Self {
            refused: u64::try_from(walked.refused.len()).unwrap_or(u64::MAX),
            refused_transcripts: u64::try_from(walked.refused_transcripts.len())
                .unwrap_or(u64::MAX),
            ..Self::default()
        };
        let mut held = BTreeMap::new();
        for transcript in walked.found {
            let key = transcript.of.key();
            if let Some(first) = taken.get(&key) {
                if *first != transcript.path {
                    summary.passed += 1;
                }
                continue;
            }
            taken.insert(key.clone(), transcript.path.clone());
            summary.found += 1;
            let progress = progressed.0.get(&key).cloned().unwrap_or_default();
            summary.lines += progress.lines;
            summary.skipped += progress.skipped;
            let mut kept = match looked.0.remove(&key) {
                Some(kept) if kept.path == transcript.path && kept.from == progress.followed => {
                    kept
                }
                _ => Held {
                    path: transcript.path.clone(),
                    from: progress.followed.clone(),
                    now: progress.followed,
                },
            };
            if read_to_its_end(files, &transcript.path, bounds, &mut kept.now) {
                summary.read += 1;
            }
            held.insert(key, kept);
        }
        looked.0 = held;
        Ok(summary)
    }

    /// The line that `hive import transcripts` prints of it.
    pub fn line(&self) -> String {
        let mut line = format!(
            "{} of {} transcripts read to their end, {} lines read, {} readings skipped",
            self.read, self.found, self.lines, self.skipped
        );
        if self.passed > 0 {
            line.push_str(&format!(
                ", {} passed over: a folder listed before or a file found before holds the transcript of the same session",
                self.passed
            ));
        }
        if self.refused > 0 {
            line.push_str(&format!(
                ", {} folders under it passed over with everything under them: a folder to import, and each folder under it, is the user's own and no one else may write it",
                self.refused
            ));
        }
        if self.refused_transcripts > 0 {
            line.push_str(&format!(
                ", {} transcripts under it passed over: a transcript to import is the user's own and no one else may write it",
                self.refused_transcripts
            ));
        }
        line
    }

    /// Whether every transcript found is read to its end.
    pub fn done(&self) -> bool {
        self.read == self.found
    }
}

/// `hive import transcripts <dir>`: adds the folder to the list of the harness, and shows where
/// its import stands until every transcript of it is read to its end, or once where `wait` is
/// false. The folder is held to the rule of a listed folder, the folders above it with it
/// ([`folders::own_listed`]). It names once, at its start, each folder and each transcript under it
/// that the walk passes over as not the user's own, with why, and its summary counts them at each
/// look. Where the daemon refuses the progress as the person's to read, it says so, and ends as where
/// no daemon answers: with 0 where `wait` is false, since the folder is on the list, and else with 1,
/// since it cannot say that the import ended.
pub fn transcripts(
    home: &Path,
    harness: &str,
    folder: &Path,
    wait: bool,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let looks = folders::Looks::default();
    let walked = walk::transcripts(folder, &looks)
        .and_then(|walked| folders::own_listed(folder, &looks).map(|()| walked));
    let (refused, refused_transcripts) = match walked {
        Ok(walked) => (walked.refused, walked.refused_transcripts),
        Err(error) => {
            let _ = writeln!(errors, "hive import: {}: {error}", folder.display());
            return ExitCode::FAILURE;
        }
    };
    for under in refused {
        let _ = writeln!(
            errors,
            "hive import: the folder {} under it is passed over, with everything under it: {}",
            under.path.display(),
            under.error
        );
    }
    for transcript in refused_transcripts {
        let _ = writeln!(
            errors,
            "hive import: the transcript {} under it is passed over: {}",
            transcript.path.display(),
            transcript.error
        );
    }
    match folders::add(home, harness, folder) {
        Ok(true) => {
            let _ = writeln!(
                output,
                "{} is on the list of folders that the daemon imports",
                folder.display()
            );
        }
        Ok(false) => {
            let _ = writeln!(
                output,
                "{} was on the list of folders that the daemon imports",
                folder.display()
            );
        }
        Err(error) => {
            let _ = writeln!(errors, "hive import: the list of folders: {error}");
            return ExitCode::FAILURE;
        }
    }
    let client = match Client::find(home) {
        Ok(client) => client,
        Err(error) => {
            let _ = writeln!(
                output,
                "no daemon of this home answers ({error}): it imports the folder once it runs"
            );
            return if wait {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    let mut asked = Asked::default();
    let mut looked = Looked::default();
    let mut still = 0;
    let mut last: Option<Summary> = None;
    loop {
        let summary = asked.on(&client, harness).and_then(|()| {
            folders::listed(home, harness)
                .and_then(|listed| {
                    Summary::looked(
                        &listed,
                        folder,
                        &asked.progressed,
                        &follow::System,
                        BOUNDS,
                        &mut looked,
                    )
                })
                .map_err(|error| Unasked::Failed(error.to_string()))
        });
        let summary = match summary {
            Ok(summary) => summary,
            Err(Unasked::ThePersons(why)) => {
                let _ = writeln!(
                    output,
                    "the daemon imports it by itself, and how far it is, is the person's to read: {why}"
                );
                return if wait {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                };
            }
            Err(Unasked::Failed(why)) => {
                let _ = writeln!(errors, "hive import: {why}");
                return ExitCode::FAILURE;
            }
        };
        let _ = writeln!(output, "{}", summary.line());
        if !wait || summary.done() {
            return ExitCode::SUCCESS;
        }
        still = if last == Some(summary) { still + 1 } else { 0 };
        if still >= STILL_MOST {
            let _ = writeln!(output, "{}", did_not_move(folder, still));
            return ExitCode::FAILURE;
        }
        last = Some(summary);
        pause(SHOW_PAUSE);
    }
}

/// The note that ends the wait for the import of `folder`, which did not move in `still` looks. The
/// command in it holds the folder as one word in which the shell runs nothing ([`quoted`]), and where
/// no line can hold the folder, the note says so.
fn did_not_move(folder: &Path, still: u32) -> String {
    let stands = quoted(folder).map_or_else(
        || {
            "and `hive import transcripts <folder> --no-wait` shows where it stands, with the \
             folder typed by hand, as its path holds a sign that no printed command holds safely"
                .to_owned()
        },
        |folder| {
            format!(
                "and{} `hive import transcripts {} --no-wait` shows where it stands",
                folder.shell_named(),
                folder.word
            )
        },
    );
    format!(
        "the import of {} did not move in {still} looks: the daemon goes on with it, {stands}",
        printable(&folder.display().to_string())
    )
}

/// How the looks of `hive import transcripts` left each transcript, by its key: the progress in the
/// log from which they went on, and how far they scanned on from there a line that has no end yet.
/// The command keeps it from one look to the next, as it keeps its cursor ([`Asked`]), so that a
/// line with no end, however long, costs each look one bounded look of the follower and is scanned
/// once, from where the last look stopped. A transcript whose progress in the log moves, or whose
/// file is another, is looked at afresh from its progress.
#[derive(Clone, Debug, Default)]
pub struct Looked(BTreeMap<String, Held>);

/// How the looks left one transcript.
#[derive(Clone, Debug)]
struct Held {
    /// The file of the transcript.
    path: PathBuf,
    /// The progress in the log from which the looks went on.
    from: Followed,
    /// How the file stood after the last look.
    now: Followed,
}

/// Whether the follower finds no whole line after what was read of the file at `path`, at one look
/// within `bounds` from `now`, which it moves on: a file that went is read to its end, and so is
/// a file whose last line has no end and was scanned to the end of the file. A line that the look
/// could not scan to the end of the file is scanned on by the next look, from where this one
/// stopped.
fn read_to_its_end(files: &dyn Files, path: &Path, bounds: Bounds, now: &mut Followed) -> bool {
    match follow::look_within(files, path, now, bounds) {
        Ok(Look::Same | Look::Gone) => true,
        Ok(Look::Scanned { then }) => {
            let to = then.scanned.as_ref().map(|scan| scan.to);
            *now = then;
            to.is_some() && files.length(path).ok().flatten() == to
        }
        Ok(Look::Appended { .. } | Look::Again) | Err(_) => false,
    }
}

/// Why `hive import transcripts` does not know where an import stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unasked {
    /// The daemon says, in these words, that only the person reads it.
    ThePersons(String),
    /// Nobody could say it, for this reason.
    Failed(String),
}

impl Unasked {
    /// What `answered`, which is no page of events, says: the message of its problem, or its body where that
    /// is none.
    fn of(answered: &Answered) -> Self {
        let problem = serde_json::from_slice::<Problem>(&answered.body);
        let says = match &problem {
            Ok(problem) => printable(&problem.message).into_owned(),
            Err(_) => printable(&String::from_utf8_lossy(&answered.body)).into_owned(),
        };
        if problem.is_ok_and(|problem| problem.error == ErrorCode::OriginRefused) {
            return Self::ThePersons(says);
        }
        Self::Failed(format!(
            "the daemon answered {} to the events of the import: {says}",
            answered.status
        ))
    }
}

/// What `hive import transcripts` read of the events `import.progressed`: the progress of every
/// transcript of the harness, and the cursor up to which it read, after which the next look reads.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    /// The cursor after which the next page starts, `None` before the first.
    pub after: Option<String>,
    /// The progress of every transcript, as the pages read so far give it.
    pub progressed: Progressed,
}

impl Asked {
    /// Reads the pages after the cursor that the daemon gives, and folds their events into the
    /// progress held. A cursor that the daemon no longer knows (`410`), as after a compaction of
    /// its log, is let go once, and the events are read again from the start.
    pub fn on(&mut self, client: &Client, harness: &str) -> Result<(), Unasked> {
        let mut again = true;
        loop {
            let target = match &self.after {
                Some(cursor) => format!(
                    "/v1/events?kind={KIND}&limit={PAGE}&after={}",
                    in_query(cursor)
                ),
                None => format!("/v1/events?kind={KIND}&limit={PAGE}"),
            };
            let answer = client
                .ask("GET", &target, b"", ASK_WAIT)
                .map_err(|error| Unasked::Failed(format!("the daemon: {error}")))?;
            if answer.status == 410 && self.after.is_some() && again {
                again = false;
                *self = Self::default();
                continue;
            }
            if answer.status != 200 {
                return Err(Unasked::of(&answer));
            }
            let page: Value = serde_json::from_slice(&answer.body).map_err(|error| {
                Unasked::Failed(format!("the page of events does not read: {error}"))
            })?;
            if self.take(harness, &page) {
                return Ok(());
            }
        }
    }

    /// Folds one page in and moves the cursor past it: to the page's `next` where there is more,
    /// and else to the cursor of the answer, up to which the daemon read. Whether it was the last.
    pub fn take(&mut self, harness: &str, page: &Value) -> bool {
        let (bodies, next) = page_bodies(page);
        self.progressed.fold(harness, &bodies);
        match next {
            Some(cursor) if Some(&cursor) != self.after.as_ref() => {
                self.after = Some(cursor);
                false
            }
            _ => {
                if let Some(cursor) = page.get("cursor").and_then(Value::as_str) {
                    self.after = Some(cursor.to_owned());
                }
                true
            }
        }
    }
}

/// A text as a value of a query: every byte but a letter, a digit, `-`, `_`, `.` and `~` as `%`
/// and two hexadecimal digits. A client hands a cursor back as the server made it.
pub fn in_query(text: &str) -> String {
    text.bytes().fold(String::new(), |mut query, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            query.push(char::from(byte));
        } else {
            query.push_str(&format!("%{byte:02X}"));
        }
        query
    })
}

/// The bodies of the events of a page of `GET /v1/events`, in its order, and the cursor of the
/// next page where there is one.
pub fn page_bodies(page: &Value) -> (Vec<Value>, Option<String>) {
    let bodies = page
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.get("state").and_then(Value::as_str) == Some("read"))
                .filter_map(|item| item.get("event")?.get("data").cloned())
                .collect()
        })
        .unwrap_or_default();
    let next = page.get("next").and_then(Value::as_str).map(str::to_owned);
    (bodies, next)
}

/// The pause between two looks, [`SHOW_PAUSE`]: `wait` on the timer of the daemon's sources, in a
/// runtime of its own. The timer is made inside the runtime, which it needs. A runtime that cannot
/// be made waits for nothing.
fn pause(wait: Duration) {
    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        runtime.block_on(async { Deadline::after(wait).await });
    }
}

/// Holds `body`, that of a progress, to what the store takes: the type and the rules of the kind
/// `import.progressed` of the core. A keeper of a test refuses with it what the daemon's store
/// refuses.
#[cfg(test)]
pub(super) fn taken(body: &Value) -> std::io::Result<()> {
    use hive_core::event::{Data, EventFields, EventId, Source};
    use hive_core::id::{NodeId, RANDOM_BYTES};
    use hive_core::time::Timestamp;

    let at = Timestamp::from_unix_millis(0).map_err(std::io::Error::other)?;
    let fields = EventFields {
        id: EventId::new(at, [1; RANDOM_BYTES]),
        at,
        node: NodeId::new(at, [2; RANDOM_BYTES]),
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::ImportProgressed(serde_json::from_value(body.clone())?),
    };
    fields.rules().map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::{Ipv4Addr, TcpListener};

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::write_api_file;

    /// `hive import transcripts` of an empty folder with the words `more` after it, before a daemon that
    /// answers every request with `status` and `body`: its code, what it wrote on each output, the folder as
    /// it names it, and whether the folder is on the list.
    fn answered(status: u16, body: String, more: &[&str]) -> (ExitCode, [String; 3], bool) {
        let home = Home::new("import-answered").expect("a home of the test");
        let folder = home.folder().join("projects");
        std::fs::create_dir(&folder).expect("a folder of transcripts");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let key = [8; 32];
        let file = ApiFile {
            api: MAJOR,
            port: listener.local_addr().expect("an address").port(),
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes(key),
        };
        write_api_file(home.folder(), &file).expect("api.json is written");
        // It serves until the process of the test ends.
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let (mut head, mut byte) = (Vec::new(), [0; 1]);
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let nonce = (head.lines().filter_map(|line| line.split_once(": ")))
                    .filter(|(name, _)| name.eq_ignore_ascii_case(NONCE))
                    .find_map(|(_, nonce)| Nonce::read(nonce));
                // A client that only looks whether something listens asks nothing.
                let Some(nonce) = nonce else { continue };
                let proof = ProofKey::from_bytes(key).prove(&nonce);
                let length = body.len();
                let answer = format!(
                    "HTTP/1.1 {status} X\r\n{PROOF}: {proof}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                );
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let word = folder.to_str().expect("the folder of a test is UTF-8");
        let words: Vec<&str> = ["transcripts", word].iter().chain(more).copied().collect();
        let code = crate::import::command::run(home.folder(), &words, &mut output, &mut errors);
        let listed = folders::listed(home.folder(), hive_claude::adapter::HARNESS);
        let is_listed = !listed.expect("the list reads").is_empty();
        let text = |bytes| String::from_utf8(bytes).expect("a text");
        (
            code,
            [text(output), text(errors), word.to_owned()],
            is_listed,
        )
    }

    /// The body of a refusal with `error` and this message, as the daemon writes it.
    fn problem(error: ErrorCode, message: &str) -> String {
        serde_json::to_string(&Problem::new(error, message)).expect("a problem is JSON")
    }

    /// A refusal of the progress is no failure of the import: the command says that the folder is on the list and
    /// that the daemon imports it, and why it does not say how far, in words. Who does not wait has all that was
    /// asked for, and who waits did not see the end.
    #[test]
    fn a_progress_that_is_the_persons_is_said_and_the_folder_is_on_the_list() {
        const WHY: &str = "Only the person reads the events. Read them in another terminal.";
        for (more, ends) in [
            (&["--no-wait"][..], ExitCode::SUCCESS),
            (&[], ExitCode::FAILURE),
        ] {
            let body = problem(ErrorCode::OriginRefused, WHY);
            let (code, [output, errors, folder], is_listed) = answered(403, body, more);
            assert_eq!(code, ends, "{more:?}: {output}{errors}");
            assert_eq!(
                output,
                format!(
                    "{folder} is on the list of folders that the daemon imports\n\
                     the daemon imports it by itself, and how far it is, is the person's to read: {WHY}\n"
                )
            );
            assert_eq!(errors, "", "{more:?}");
            assert!(is_listed, "{more:?}");
        }
    }

    /// Any other refusal says nothing of whose the progress is, and ends the command with 1 whether it waits or
    /// not. It is said by its message, and what is no problem as it came, with nothing that moves the terminal.
    #[test]
    fn another_refusal_of_the_progress_is_said_by_its_message_and_fails() {
        for (status, body, says) in [
            (
                500,
                problem(ErrorCode::Internal, "The log does not read."),
                "500 to the events of the import: The log does not read.",
            ),
            (
                403,
                problem(ErrorCode::HostRefused, "Not this host."),
                "403 to the events of the import: Not this host.",
            ),
            (
                403,
                "no\u{1b}[2J problem".to_owned(),
                "403 to the events of the import: no",
            ),
        ] {
            for more in [&["--no-wait"][..], &[]] {
                let (code, [output, errors, _], is_listed) = answered(status, body.clone(), more);
                assert_eq!(code, ExitCode::FAILURE, "{output}{errors}");
                assert!(
                    errors.starts_with(&format!("hive import: the daemon answered {says}")),
                    "{errors}"
                );
                let is_json = errors.contains("\"error\"");
                assert!(!is_json && !errors.contains('\u{1b}'), "{errors:?}");
                assert_eq!(output.lines().count(), 1, "{output}");
                assert!(is_listed);
            }
        }
    }

    /// The pause of `hive import transcripts` between two looks makes its timer in its own
    /// runtime: the command line runs in none, and a timer made outside one panics.
    #[test]
    fn the_pause_between_two_looks_waits_outside_any_runtime() {
        pause(Duration::ZERO);
    }

    /// The note of a wait that ends holds a command to copy: a folder whose name a shell would run
    /// in double quotes is one word in it that runs nothing, and one that no line can hold is in no
    /// command and moves no text of the terminal.
    #[test]
    fn the_note_of_a_wait_that_ends_holds_its_folder_as_one_word() {
        let note = |folder: &str| did_not_move(Path::new(folder), 36);
        assert_eq!(
            note("/work/my projects"),
            "the import of /work/my projects did not move in 36 looks: the daemon goes on with \
             it, and `hive import transcripts \"/work/my projects\" --no-wait` shows where it stands"
        );
        let shell = if cfg!(windows) { " in PowerShell" } else { "" };
        assert_eq!(
            note("/work/a$(run)"),
            format!(
                "the import of /work/a$(run) did not move in 36 looks: the daemon goes on with it, \
                 and{shell} `hive import transcripts '/work/a$(run)' --no-wait` shows where it stands"
            )
        );
        let by_hand = note("/work/a\u{1b}[2Jb\nc");
        assert!(by_hand.contains("`hive import transcripts <folder> --no-wait`"));
        assert!(by_hand.contains("typed by hand"), "{by_hand}");
        assert!(!by_hand.contains(['\u{1b}', '\n']), "{by_hand:?}");
    }

    fn progress() -> Progress {
        Progress {
            resume: Resume::new("v1:l=3".to_owned()),
            followed: Followed {
                read: 120,
                head: Some(Head("00ff00ff00ff00ff".to_owned())),
                scanned: None,
            },
            lines: 3,
            skipped: 1,
        }
    }

    #[test]
    fn a_progress_reads_back_from_its_body() {
        let body = progress().body("claude-code", "s-1.w-1");
        assert_eq!(
            body.to_string(),
            r#"{"harness":"claude-code","head":"00ff00ff00ff00ff","lines":3,"read":120,"resume":"v1:l=3","skipped":1,"transcript":"s-1.w-1"}"#
        );
        assert_eq!(
            Progress::of("claude-code", &body),
            Some(("s-1.w-1".to_owned(), progress()))
        );
        assert_eq!(Progress::of("another", &body), None);
        let first = Progress::default().body("claude-code", "s-1");
        assert_eq!(
            Progress::of("claude-code", &first),
            Some(("s-1".to_owned(), Progress::default()))
        );
    }

    #[test]
    fn the_last_progress_of_each_transcript_stands() {
        let earlier = Progress::default().body("claude-code", "s-1");
        let later = progress().body("claude-code", "s-1");
        let other = progress().body("claude-code", "s-2");
        let broken = json!({"harness": "claude-code", "transcript": "s-3", "read": -1});
        let progressed = Progressed::read("claude-code", [&earlier, &other, &later, &broken]);
        assert_eq!(progressed.0.len(), 2);
        assert_eq!(progressed.0["s-1"], progress());
        assert!(!progressed.0.contains_key("s-3"));
    }

    #[test]
    fn a_cursor_is_handed_back_in_the_query_as_it_came() {
        assert_eq!(in_query("ab-C_9.~"), "ab-C_9.~");
        assert_eq!(in_query("a+b/c=d&e"), "a%2Bb%2Fc%3Dd%26e");
    }

    #[test]
    fn a_page_gives_the_bodies_of_its_events_read() {
        let page = json!({
            "cursor": "c-9",
            "items": [
                {"state": "read", "cursor": "c-1", "again": false, "stored_version": 1,
                 "event": {"kind": KIND, "data": progress().body("claude-code", "s-1")}},
                {"state": "left", "cursor": "c-2", "again": true, "id": "e-2"},
                {"state": "unread", "cursor": "c-3", "again": false, "unread": {}},
            ],
            "next": "c-3",
        });
        let (bodies, next) = page_bodies(&page);
        assert_eq!(bodies, [progress().body("claude-code", "s-1")]);
        assert_eq!(next.as_deref(), Some("c-3"));
    }

    /// The command keeps its cursor and folds only the pages after it: a page with more moves the
    /// cursor to its `next`, and the last page to the cursor of the answer, so that the next look
    /// reads only what came since.
    #[test]
    fn the_command_reads_only_the_pages_after_its_cursor() {
        let page = |next: Option<&str>, at: &str, body: Value| {
            json!({
                "cursor": at,
                "items": [{"state": "read", "event": {"kind": KIND, "data": body}}],
                "next": next,
            })
        };
        let mut asked = Asked::default();
        let first = Progress::default().body("claude-code", "s-1");
        assert!(!asked.take("claude-code", &page(Some("p-1"), "c-9", first)));
        assert_eq!(asked.after.as_deref(), Some("p-1"));
        assert!(asked.take(
            "claude-code",
            &page(None, "c-9", progress().body("claude-code", "s-2"))
        ));
        assert_eq!(
            asked.after.as_deref(),
            Some("c-9"),
            "the last page leaves the cursor of the answer"
        );
        assert_eq!(asked.progressed.0.len(), 2);
        // A later look folds the page after the cursor into what it holds.
        assert!(asked.take(
            "claude-code",
            &page(None, "c-12", progress().body("claude-code", "s-1"))
        ));
        assert_eq!(asked.after.as_deref(), Some("c-12"));
        assert_eq!(asked.progressed.0["s-1"], progress());
        assert_eq!(asked.progressed.0.len(), 2);
    }

    #[test]
    fn a_summary_says_what_it_passed_over() {
        let summary = Summary {
            found: 2,
            read: 1,
            lines: 9,
            skipped: 0,
            passed: 0,
            refused: 0,
            refused_transcripts: 0,
        };
        assert_eq!(
            summary.line(),
            "1 of 2 transcripts read to their end, 9 lines read, 0 readings skipped"
        );
        assert!(!summary.done());
        let passed = Summary {
            passed: 1,
            read: 2,
            ..summary
        };
        assert!(passed.line().ends_with(", 1 passed over: a folder listed before or a file found before holds the transcript of the same session"));
        assert!(passed.done());
        let refused = Summary {
            refused: 2,
            ..summary
        };
        assert!(refused.line().ends_with(", 2 folders under it passed over with everything under them: a folder to import, and each folder under it, is the user's own and no one else may write it"));
        let transcripts = Summary {
            refused_transcripts: 3,
            ..summary
        };
        assert!(transcripts.line().ends_with(", 3 transcripts under it passed over: a transcript to import is the user's own and no one else may write it"));
    }

    /// D40 and D45. The summary of a folder passes over a folder under it that others may write
    /// into, with everything under it, and a transcript that others may write, on the systems with
    /// file modes by their modes and on Windows by their DACLs, as the importer passes them over,
    /// and counts each.
    #[test]
    fn a_summary_counts_the_folders_under_it_that_it_passed_over() {
        let home = hive_testkit::runner::home::Home::new("import-summary-under").unwrap();
        let projects = home.folder().join("projects");
        let under = projects.join("p-one");
        let written = projects
            .join("p-two")
            .join("30000000-0000-4000-8000-000000000003.jsonl");
        for session in [
            under.join("10000000-0000-4000-8000-000000000001.jsonl"),
            projects
                .join("p-two")
                .join("20000000-0000-4000-8000-000000000002.jsonl"),
            written.clone(),
        ] {
            std::fs::create_dir_all(session.parent().unwrap()).unwrap();
            std::fs::write(&session, b"{}\n").unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&under, std::fs::Permissions::from_mode(0o777)).unwrap();
            std::fs::set_permissions(&written, std::fs::Permissions::from_mode(0o666)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let user = acl::user_text();
            let mine = format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)");
            acl::set_dacl(&under, &format!("{mine}(A;OICI;FW;;;BU)"));
            let file = format!("D:P(A;;FA;;;{user})(A;;FA;;;SY)(A;;FW;;;BU)");
            acl::set_dacl(&written, &file);
        }
        let at = std::path::absolute(&projects).unwrap();
        let summary = Summary::of(std::slice::from_ref(&at), &at, &Progressed::default()).unwrap();
        assert_eq!(
            (summary.found, summary.refused, summary.refused_transcripts),
            (1, 1, 1),
            "{summary:?}"
        );
    }
}
