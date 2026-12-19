//! The golden files and the ledger of kinds (`docs/concepts/event.md`, `docs/testing.md`).
//!
//! The folder `crates/hive-core/golden/` holds, for every kind and every version of it, the events
//! of that version in their stored form, one per line, `golden/<kind>/v<version>.jsonl`, written
//! once and never again. They are a few of the kind's generated events that together fill every
//! place that the generator fills: every name inside an object, by its path and the variant that
//! it sits under, and every variant, in the data and in the envelope. They are the fewest where the
//! search for them ends within its limit, and otherwise the greedy choice ([`fewest`]). A golden
//! file is the
//! proof that a stored event of that version is still read: a generator drifts, with an upgrade of
//! proptest or a change of strategy, and that must never move a stored form, so no tool rewrites
//! a golden file.
//!
//! The ledger `crates/hive-core/golden/ledger.txt` holds a line for every version of every kind:
//! its family, its kind, its version, the SHA-256 of the canonical text of the kind's schema in
//! that version, and the SHA-256 of its golden file. Reading and writing back misses a new
//! optional field, which an old file lacks and writes back the same, and a new variant of an enum.
//! The schema shows both, so the ledger holds the form of each kind beside its golden file.
//!
//! Beside the ledger, `crates/hive-core/golden/references.txt` names, for every kind, each place of
//! its data that holds an id, with the type of the id, and each place that names something by no
//! id, by a name, an external id, a fingerprint, the key of a profile, a handle, a body, a class of
//! tools, the setting of a dial, a point, a path in a workspace or a folder of a node, with its
//! type and what it names: a join to an event, a definition, or a label, as `NAMED` in
//! `src/event/tests/places.rs` says. It is derived from the types and that table, so the tests
//! write it anew with `HIVE_GOLDEN=add`, as the exported schema is, and otherwise hold it equal to
//! them.
//!
//! With `HIVE_GOLDEN=add`, under `cargo test`, the tests write a missing golden file of the current
//! version of a kind and its missing line of the ledger, in its place in the order of the file.
//! They never change a file or a line that is there. Every test reaches the golden files and the
//! ledger by one way, [`folder::open`], which adds what is missing first.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;

use proptest::strategy::{Strategy, ValueTree};
use serde_json::Value;

use super::tests::places::{NAMED, What, names_by_no_id, said};
use super::*;
use crate::schema::validate::{Validator, general};
use crate::strategy::{event_of, generators, runner_of};

/// The command that adds what is missing of the golden files, the ledger and the exported schema.
pub(crate) const ADD: &str = "HIVE_GOLDEN=add cargo test -p hive-core";

/// Whether the tests may add what is missing: with `HIVE_GOLDEN=add`, under `cargo test`. It
/// refuses to go on, before anything is written, where the variable is set under nextest.
pub(crate) fn adding() -> bool {
    may_add(std::env::var_os("HIVE_GOLDEN"), std::env::var_os("NEXTEST"))
        .unwrap_or_else(|refusal| panic!("{refusal}"))
}

/// Whether the tests may add, by the value of `HIVE_GOLDEN` and of `NEXTEST`, or why they must not
/// run. What is added is added by one test at a time under a lock of one process, which holds under
/// `cargo test`, where every test runs in one process. nextest runs every test in a process of its
/// own and sets `NEXTEST` for each: there one test could read a golden file that another has not
/// finished writing, and the hash of that half could go into a line of the ledger that is never
/// changed again.
fn may_add(golden: Option<OsString>, nextest: Option<OsString>) -> Result<bool, String> {
    let adding = golden.is_some_and(|value| value == "add");
    if adding && nextest.is_some() {
        return Err(format!(
            "HIVE_GOLDEN=add runs under cargo test and not under nextest, which runs every test in a process of its own, where two tests could write one golden file at once. Nothing was written. Run {ADD}"
        ));
    }
    Ok(adding)
}

/// The tests add with `HIVE_GOLDEN=add` alone, and refuse to run where it is set under nextest.
#[test]
fn adding_runs_under_cargo_test_and_never_under_nextest() {
    let set = |value: &str| Some(OsString::from(value));
    assert_eq!(may_add(None, None), Ok(false));
    assert_eq!(may_add(set("1"), None), Ok(false));
    assert_eq!(may_add(None, set("1")), Ok(false));
    assert_eq!(may_add(set("add"), None), Ok(true));
    let refusal = may_add(set("add"), set("1")).unwrap_err();
    assert!(refusal.contains(ADD), "{refusal}");
}

/// What a test that holds a golden file says of the way to make it again, before the freeze.
const MAKE_AGAIN: &str = "a golden file is never written again. Before the freeze of B07 a kind corrected in place has its golden file and its line of the ledger deleted, and the tests run with HIVE_GOLDEN=add under cargo test (HIVE_GOLDEN=add cargo test -p hive-core) write both anew; the golden files and lines of the reports about the kind are deleted with them and made again with it. From the freeze, a change of form is a new version";

/// The number of events drawn of a kind, of which its golden file holds a few that fill every place
/// of them all, as [`fewest`] chooses them.
const DRAWS: usize = 256;

/// The events that the generator of a kind makes from a runner seeded by the kind's name.
fn draws(name: &str) -> Vec<Event> {
    let generator = generators()
        .into_iter()
        .find(|generator| generator.name == name)
        .expect("a generator of every kind");
    let events = event_of(generator.data);
    let mut runner = runner_of(name);
    (0..DRAWS)
        .map(|_| events.new_tree(&mut runner).unwrap().current())
        .collect()
}

/// The places that an event fills: for every value in it that is not `null`, its path with `#` for
/// the index of a list, together with each part of the exported schema that took it. A part is a
/// property by its path in the schema, under the branches of every variant above it, or a branch
/// itself, so a place names the variant that it sits under.
fn places(validator: &Validator, event: &Value) -> BTreeSet<String> {
    let notes = validator
        .validate(event)
        .unwrap_or_else(|error| panic!("an event that the exported schema takes: {error}"));
    let mut filled = BTreeSet::new();
    for (place, parts) in notes {
        if event.pointer(&place).is_some_and(|value| !value.is_null()) {
            let path = general(&place);
            filled.extend(parts.into_iter().map(|part| format!("{path} {part}")));
        }
    }
    filled
}

/// A set of places by their numbers, one bit each.
type Bits = Vec<u64>;

fn holds(bits: &Bits, at: usize) -> bool {
    bits[at / 64] >> (at % 64) & 1 == 1
}

/// A few of the sets that together hold every element of them all, by the places of the chosen
/// sets in ascending order: the fewest where the search for them ends within [`SEARCH`] steps, as
/// the first choice of that size that a fixed search finds, and otherwise the greedy choice. A set
/// that another holds is never needed. The search takes, for the element that the fewest sets
/// hold, each set that holds it in turn, and gives up a branch where the elements that no set
/// holds two of are more than the sets still to choose. It starts from the greedy choice and looks
/// for a smaller one, sizes from 1 up; where it has taken [`SEARCH`] steps and found none, the
/// greedy choice stands. Both are fixed by the sets alone.
fn fewest(sets: &[BTreeSet<String>]) -> Vec<usize> {
    let numbers: BTreeMap<&String, usize> = sets
        .iter()
        .flatten()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(at, element)| (element, at))
        .collect();
    let words = numbers.len().div_ceil(64);
    let bits: Vec<Bits> = sets
        .iter()
        .map(|set| {
            let mut bits = vec![0; words];
            for element in set {
                let at = numbers[element];
                bits[at / 64] |= 1 << (at % 64);
            }
            bits
        })
        .collect();
    let useful: Vec<usize> = (0..sets.len())
        .filter(|&i| {
            !(0..sets.len()).any(|j| {
                j != i && sets[i].is_subset(&sets[j]) && (sets[i].len() < sets[j].len() || j < i)
            })
        })
        .collect();
    let holders: Vec<Vec<usize>> = (0..numbers.len())
        .map(|at| {
            useful
                .iter()
                .copied()
                .filter(|&i| holds(&bits[i], at))
                .collect()
        })
        .collect();
    fn search(
        bits: &[Bits],
        holders: &[Vec<usize>],
        open: &Bits,
        chosen: &mut Vec<usize>,
        most: usize,
        budget: &mut usize,
    ) -> bool {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let mut open_elements: Vec<usize> =
            (0..holders.len()).filter(|&at| holds(open, at)).collect();
        if open_elements.is_empty() {
            return true;
        }
        open_elements.sort_by_key(|&at| holders[at].len());
        let mut apart: Vec<usize> = Vec::new();
        for &at in &open_elements {
            if apart
                .iter()
                .all(|&other| !holders[other].iter().any(|i| holders[at].contains(i)))
            {
                apart.push(at);
            }
        }
        if chosen.len() + apart.len() > most {
            return false;
        }
        for &i in &holders[open_elements[0]] {
            let rest: Bits = open.iter().zip(&bits[i]).map(|(o, b)| o & !b).collect();
            chosen.push(i);
            if search(bits, holders, &rest, chosen, most, budget) {
                return true;
            }
            chosen.pop();
        }
        false
    }
    let mut every = vec![0; words];
    for at in 0..numbers.len() {
        every[at / 64] |= 1 << (at % 64);
    }
    // The greedy choice: the set that holds the most of what is still open, the first on a tie,
    // and then each chosen set in turn left out where the others hold all that it holds.
    let mut open = every.clone();
    let mut greedy = Vec::new();
    while open.iter().any(|word| *word != 0) {
        let gain = |i: usize| -> u32 {
            open.iter()
                .zip(&bits[i])
                .map(|(o, b)| (o & b).count_ones())
                .sum()
        };
        let best = useful
            .iter()
            .copied()
            .max_by_key(|&i| (gain(i), core::cmp::Reverse(i)))
            .expect("a set");
        open = open.iter().zip(&bits[best]).map(|(o, b)| o & !b).collect();
        greedy.push(best);
    }
    for at in (0..greedy.len()).rev() {
        let others: Bits = greedy
            .iter()
            .enumerate()
            .filter(|(place, _)| *place != at)
            .fold(vec![0; words], |held, (_, &i)| {
                held.iter().zip(&bits[i]).map(|(h, b)| h | b).collect()
            });
        if bits[greedy[at]]
            .iter()
            .zip(&others)
            .all(|(b, o)| b & !o == 0)
        {
            greedy.remove(at);
        }
    }
    greedy.sort_unstable();
    let mut budget = SEARCH;
    for most in 1..greedy.len() {
        let mut chosen = Vec::new();
        if search(&bits, &holders, &every, &mut chosen, most, &mut budget) {
            chosen.sort_unstable();
            return chosen;
        }
        if budget == 0 {
            break;
        }
    }
    greedy
}

/// How many steps the search for the fewest events may take before the greedy choice stands.
const SEARCH: usize = 200_000;

/// How deep in the tree an event sits, as the ids that it names say.
fn depth_of(fields: &EventFields) -> usize {
    [
        fields.run.is_some(),
        fields.agent.is_some(),
        fields.session.is_some(),
        fields.turn.is_some(),
    ]
    .iter()
    .take_while(|named| **named)
    .count()
}

/// The kind of the event that a report is about: its family and the kind in its `on`.
fn reported_kind(report: &Data) -> String {
    let data = serde_json::to_value(report).unwrap();
    let family = report.name().split_once('.').expect("a family").0;
    let on = data["on"]["kind"]
        .as_str()
        .expect("the kind a report is on");
    format!("{family}.{on}")
}

/// A digest in lowercase hexadecimal.
fn hex(digest: [u8; 32]) -> String {
    digest.map(|b| format!("{b:02x}")).concat()
}

/// The one way of the tests to the golden files and the ledger. [`open`](folder::open) adds what
/// is missing first where the tests may add, and refuses to go on where they may not and a golden
/// file of a version that this build writes is missing, with one message that names the way. The
/// paths of the files and their readers are private to this module, so that a test added later
/// reads a golden file or the ledger only through it.
pub(super) mod folder {
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use super::*;

    /// The golden files and the ledger, with what was missing added where the tests may add.
    pub(in crate::event) struct Folder(());

    /// Whether this process has added what was missing. What is added is added by one test at a
    /// time and once, since the tests run at once in one process under `cargo test`.
    static ADDED: Mutex<bool> = Mutex::new(false);

    /// The golden files and the ledger. With `HIVE_GOLDEN=add`, every missing golden file of a
    /// version that this build writes is written first, and then every missing line of such a
    /// version, from the file as it is then; a file or a line that is there is never written
    /// again. Without it, a missing golden file of a version that this build writes fails here,
    /// for every test that reads one.
    pub(in crate::event) fn open() -> Folder {
        if adding() {
            let mut added = ADDED.lock().unwrap_or_else(PoisonError::into_inner);
            if !*added {
                add_missing();
                *added = true;
            }
        } else {
            let missing: Vec<String> = written_versions()
                .into_iter()
                .filter(|(name, version)| !golden_file(name, *version).exists())
                .map(|(name, version)| format!("{name} v{version}"))
                .collect();
            assert!(
                missing.is_empty(),
                "no golden file of {}. Restore a file that was there, or write a new one with {ADD}",
                missing.join(", ")
            );
        }
        Folder(())
    }

    impl Folder {
        /// The events of the golden files of every version of a kind that this build writes, the
        /// oldest first, as they are read.
        pub(in crate::event) fn events(&self, kind: &str) -> Vec<Event> {
            golden_events(kind)
        }

        /// The text of the golden file of a kind in a version.
        pub(in crate::event) fn text(&self, kind: &str, version: u32) -> std::io::Result<String> {
            std::fs::read_to_string(golden_file(kind, version))
        }

        /// The SHA-256 of the golden file of a kind in a version, or `None` where there is none.
        pub(in crate::event) fn hash(&self, kind: &str, version: u32) -> Option<String> {
            file_hash(&golden_file(kind, version))
        }

        /// The golden files that the folder holds: per kind folder, the versions of its files, and
        /// every file or folder that is neither. A listing of a folder is put in order before it
        /// is used.
        pub(in crate::event) fn files(&self) -> (BTreeMap<String, BTreeSet<u32>>, Vec<String>) {
            golden_files()
        }

        /// The lines of the ledger, and every line that is no line of the ledger.
        pub(in crate::event) fn ledger(&self) -> (Vec<Line>, Vec<String>) {
            ledger_lines()
        }

        /// The text of the file of the references, or `None` where there is none.
        pub(in crate::event) fn references(&self) -> Option<String> {
            std::fs::read_to_string(references()).ok()
        }

        /// Writes the file of the references anew. It is derived from the types, as the exported
        /// schema is, so only a test that may add writes it, and it writes it whole.
        pub(in crate::event) fn write_references(&self, text: &str) {
            assert!(adding(), "the file of the references is written with {ADD}");
            std::fs::write(references(), text).unwrap();
        }
    }

    /// The file of the references of the kinds, beside the ledger.
    fn references() -> PathBuf {
        golden().join("references.txt")
    }

    /// The folder of the golden files and the ledger.
    fn golden() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("golden")
    }

    /// The golden file of a kind in a version: its events, one per line.
    fn golden_file(kind: &str, version: u32) -> PathBuf {
        golden().join(kind).join(format!("v{version}.jsonl"))
    }

    /// The file of the ledger.
    fn ledger() -> PathBuf {
        golden().join("ledger.txt")
    }

    /// Writes every missing golden file of a version that this build writes, and then every
    /// missing line of such a version in its place in the order of the ledger, with the hash of
    /// the kind's schema in that version and the hash of its golden file as the file is now.
    fn add_missing() {
        let root = crate::schema::event().to_value();
        let validator = Validator::new(&root);
        for (name, version) in written_versions() {
            write_missing(name, version, &validator);
        }
        let (lines, _) = ledger_lines();
        let added: Vec<Line> = written_versions()
            .into_iter()
            .filter(|(name, version)| {
                !lines
                    .iter()
                    .any(|line| line.kind == *name && line.version == *version)
            })
            .map(|(name, version)| Line {
                family: name.split_once('.').expect("a family").0.to_owned(),
                kind: name.to_owned(),
                version,
                schema: schema_hash(&root, name, version),
                golden: file_hash(&golden_file(name, version)).expect("the golden file"),
            })
            .collect();
        if !added.is_empty() {
            let text = std::fs::read_to_string(ledger()).unwrap_or_else(|_| LEDGER_HEAD.to_owned());
            std::fs::write(ledger(), with_lines(&text, &added)).unwrap();
        }
    }

    /// Writes the golden file of a kind in a version where it is missing, and leaves a file that
    /// is there as it is. The golden file of a kind that a report is about is written first.
    fn write_missing(name: &str, version: u32, validator: &Validator) {
        let path = golden_file(name, version);
        if path.exists() {
            return;
        }
        let text: String = new_golden(name, version, validator)
            .iter()
            .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
            .collect();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }

    /// The events that a new golden file of a kind in a version holds: of the kind's draws that
    /// this build writes in that version, a few that together fill every place that those draws
    /// fill, as [`fewest`] chooses them, in the order in which they were drawn. A source's report
    /// is first made about an event of the golden files of the kind it names, at the depth it was
    /// drawn at, with the id derived from it, and the events are chosen from those reports.
    fn new_golden(name: &str, version: u32, validator: &Validator) -> Vec<Event> {
        let mut events: Vec<Event> = draws(name)
            .into_iter()
            .filter(|event| event.data.version().get() == version)
            .collect();
        assert!(!events.is_empty(), "no draw of {name} in version {version}");
        if events[0].data.keying() == Keying::Report {
            events = events
                .into_iter()
                .enumerate()
                .map(|(index, report)| about_golden(report, index, validator))
                .collect();
        }
        let filled: Vec<BTreeSet<String>> = events
            .iter()
            .map(|event| places(validator, &serde_json::to_value(event).unwrap()))
            .collect();
        let chosen = fewest(&filled);
        events
            .into_iter()
            .enumerate()
            .filter(|(index, _)| chosen.contains(index))
            .map(|(_, event)| event)
            .collect()
    }

    /// A report made about an event of the golden file of the kind its data names: the first,
    /// from the place of the draw in the file onwards and round, that sits as deep as the report
    /// was drawn, or else the deepest. The report keeps the ids of that event down to its own
    /// depth, and its id is derived from it.
    fn about_golden(report: Event, index: usize, validator: &Validator) -> Event {
        let mut fields = report.into_fields();
        let name = fields.data.name();
        let kind = reported_kind(&fields.data);
        for (name, version) in written_versions() {
            if name == kind {
                write_missing(name, version, validator);
            }
        }
        let events = golden_events(&kind);
        let deep = depth_of(&fields);
        let about = (0..events.len())
            .map(|step| &events[(index + step) % events.len()])
            .find(|event| depth_of(event) >= deep)
            .or_else(|| events.iter().max_by_key(|event| depth_of(event)))
            .expect("a golden event of every kind");
        let mut data = serde_json::to_value(&fields.data).unwrap();
        data["about"] = Value::from(about.id.to_string());
        let data = serde_json::value::to_raw_value(&data).unwrap();
        fields.data = Data::read(name, fields.data.version(), &data).unwrap();
        let keep = deep.min(depth_of(about));
        fields.run = about.run.filter(|_| keep >= 1);
        fields.agent = about.agent.filter(|_| keep >= 2);
        fields.session = about.session.filter(|_| keep >= 3);
        fields.turn = about.turn.filter(|_| keep >= 4);
        fields.id = EventId::reported(&ReportKey {
            about: about.id,
            kind: KindName::known(name),
            source: fields.source.clone(),
        });
        Event::new(fields).expect("a report about a golden event keeps every rule")
    }

    /// The events of the golden files of every version of a kind that this build writes, the
    /// oldest first, as they are read.
    fn golden_events(kind: &str) -> Vec<Event> {
        let mut events = Vec::new();
        for (_, version) in written_versions()
            .into_iter()
            .filter(|(name, _)| *name == kind)
        {
            let text = std::fs::read_to_string(golden_file(kind, version))
                .unwrap_or_else(|_| panic!("the golden file of {kind} v{version}"));
            events.extend(text.lines().map(|line| match line.parse::<ReadEvent>() {
                Ok(ReadEvent::Read(event)) => *event,
                _ => panic!("the golden file of {kind} v{version} is read"),
            }));
        }
        events
    }

    /// The SHA-256 of a file in lowercase hexadecimal, or `None` where it cannot be read.
    fn file_hash(path: &Path) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        Some(hex(crate::id::sha256(&bytes)))
    }

    /// The golden files that the folder holds, as [`Folder::files`] says.
    fn golden_files() -> (BTreeMap<String, BTreeSet<u32>>, Vec<String>) {
        let listing = |folder: &Path| -> BTreeMap<String, bool> {
            std::fs::read_dir(folder)
                .unwrap()
                .map(|entry| {
                    let entry = entry.unwrap();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    (name, entry.file_type().unwrap().is_dir())
                })
                .collect()
        };
        let mut files: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        let mut strays = Vec::new();
        for (kind, folder) in listing(&golden()) {
            if !folder {
                if kind != "ledger.txt" && kind != "references.txt" {
                    strays.push(kind);
                }
                continue;
            }
            for (file, _) in listing(&golden().join(&kind)) {
                let version = file
                    .strip_prefix('v')
                    .and_then(|rest| rest.strip_suffix(".jsonl"))
                    .and_then(|number| number.parse::<u32>().ok())
                    .filter(|number| file == format!("v{number}.jsonl"));
                match version {
                    Some(version) => {
                        files.entry(kind.clone()).or_default().insert(version);
                    }
                    None => strays.push(format!("{kind}/{file}")),
                }
            }
        }
        (files, strays)
    }

    /// The lines of the ledger, and every line that is no line of the ledger.
    fn ledger_lines() -> (Vec<Line>, Vec<String>) {
        let text = std::fs::read_to_string(ledger()).unwrap_or_default();
        let mut lines = Vec::new();
        let mut strays = Vec::new();
        for text in text.lines().filter(|line| !line.starts_with('#')) {
            match line_of(text) {
                Some(line) => lines.push(line),
                None => strays.push(text.to_owned()),
            }
        }
        (lines, strays)
    }
}

/// What a golden file says against the kind and the version it is filed under, or why not: each of
/// its lines is an event of that kind and version, read in full; in a version that this build
/// writes, from the oldest that it writes to the latest, it is taken by the exported schema and
/// written back byte for byte, in that version, and in an older version it is brought up to the
/// latest by the kind's upcast. The exported schema says what this build writes, so it does not
/// hold a version that this build no longer writes.
fn check_golden(kind: &str, version: u32, file: &str, validator: &Validator) -> Result<(), String> {
    let text = file
        .strip_suffix('\n')
        .filter(|text| !text.is_empty() && !text.contains("\n\n") && !text.contains('\r'))
        .ok_or("the file is one event per line, each line ends with one line feed")?;
    for (line, text) in text.lines().enumerate().map(|(at, text)| (at + 1, text)) {
        let event = match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => event,
            Ok(ReadEvent::Unread(unread)) => {
                return Err(format!(
                    "line {line} is kept unread: {}; {MAKE_AGAIN}",
                    unread.error()
                ));
            }
            Err(error) => return Err(format!("line {line}: {error}")),
        };
        let stored: Value = serde_json::from_str(text).unwrap();
        if stored["kind"] != kind || stored["version"] != version {
            return Err(format!(
                "line {line} is of another kind or version than its place says"
            ));
        }
        let current = Data::current(kind).expect("a kind of the list").get();
        if version > current {
            return Err(format!("this build writes version {current}"));
        }
        let written = version >= Data::oldest(kind).expect("a kind of the list").get();
        if written && let Err(error) = validator.validate(&stored) {
            return Err(format!(
                "line {line} is refused by the exported schema: {error}"
            ));
        }
        if written && serde_json::to_string(&event).unwrap() != text {
            return Err(format!(
                "line {line} is not written back byte for byte, so the stored form of the kind moved: {MAKE_AGAIN}"
            ));
        }
    }
    Ok(())
}

/// The golden files, for every kind of [`Data::KINDS`]: the file of every version that this build
/// writes is there, each of its events is taken by the exported schema, read as a read event and
/// not kept unread, and written back byte for byte; every file of a version older than those is
/// read, brought up by its kind's upcast; and a file of a kind or of a version that this build
/// does not know, or a file that is not a golden file, fails. With `HIVE_GOLDEN=add` a missing
/// file of a version that this build writes is written first, by [`folder::open`], and a file that
/// is there is never written again. The check names every breach it finds.
#[test]
fn every_kind_has_a_golden_file_that_is_read_and_written_back() {
    let folder = folder::open();
    let mut breaches = Vec::new();
    let root = crate::schema::event().to_value();
    let validator = Validator::new(&root);
    let (files, strays) = folder.files();
    for stray in strays {
        breaches.push(format!("{stray} is no golden file"));
    }
    for (kind, versions) in &files {
        if !Data::KINDS.contains(&kind.as_str()) {
            breaches.push(format!("{kind} is a kind this build does not know"));
            continue;
        }
        for version in versions {
            let checked = folder
                .text(kind, *version)
                .map_err(|error| error.to_string())
                .and_then(|file| check_golden(kind, *version, &file, &validator));
            if let Err(why) = checked {
                breaches.push(format!("{kind}/v{version}.jsonl: {why}"));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every golden event of a source's report is about a golden event of the kind that it reports on:
/// its `about` is the id of an event of the golden file of that kind. So a golden file that is
/// made again does not leave the reports about it pointing at an event that no file holds. The
/// check names every report that breaks the rule.
#[test]
fn every_golden_report_is_about_a_golden_event() {
    let folder = folder::open();
    let mut breaches = Vec::new();
    let mut reports = 0;
    for name in Data::KINDS {
        for (line, report) in folder.events(name).iter().enumerate() {
            let Some(about) = report.data.about() else {
                continue;
            };
            reports += 1;
            let kind = reported_kind(&report.data);
            if !folder.events(&kind).iter().any(|event| event.id == about) {
                breaches.push(format!(
                    "{name} line {}: about {about}, which no golden event of {kind} is. The golden files of the reports are made again with the file of the kind they are about: delete them and their lines of the ledger, and run {ADD}",
                    line + 1
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(reports > 0, "no golden report");
}

/// The parts of the exported schema that the data of a kind has: its schema under `$defs`, and
/// every property and every branch in it and in every type that it refers to, by their paths.
fn parts_of(root: &Value, at: &str, seen: &mut BTreeSet<String>, parts: &mut BTreeSet<String>) {
    parts.insert(at.to_owned());
    let Some(Value::Object(fields)) = root.pointer(at) else {
        return;
    };
    for (keyword, value) in fields {
        match (keyword.as_str(), value) {
            ("$ref", Value::String(reference)) => {
                let target = reference
                    .strip_prefix('#')
                    .expect("a reference inside the root");
                if seen.insert(target.to_owned()) {
                    parts_of(root, target, seen, parts);
                }
            }
            ("properties", Value::Object(names)) => {
                for name in names.keys() {
                    let name = crate::schema::validate::escape(name);
                    parts_of(root, &format!("{at}/properties/{name}"), seen, parts);
                }
            }
            ("anyOf" | "oneOf" | "allOf", Value::Array(branches)) => {
                for index in 0..branches.len() {
                    parts_of(root, &format!("{at}/{keyword}/{index}"), seen, parts);
                }
            }
            ("items", Value::Object(_)) => parts_of(root, &format!("{at}/items"), seen, parts),
            _ => {}
        }
    }
}

/// The parts of the schema of a kind that no event of the kind reaches because another field
/// decides, as `docs/concepts/event.md` says under what the exported schema cannot say: the kind,
/// the definition and the `kind` of its variant, which is the part with every part below it, and
/// the rule in a few words. A variant is named by its `kind` and not by its place, so that the
/// order of the variants moves nothing here.
const UNREACHED: &[(&str, &str, &str, &str)] = &[(
    "task.item_checked",
    "/$defs/ExitStatus",
    "signal",
    "a script ticks an item with the exit code 0, never a signal",
)];

/// The pointer of the variant of a definition whose `kind` is the tag, or `None`.
fn variant_of(root: &Value, definition: &str, tag: &str) -> Option<String> {
    let variants = root.pointer(&format!("{definition}/oneOf"))?.as_array()?;
    let at = variants.iter().position(|variant| {
        variant
            .pointer("/properties/kind/const")
            .and_then(Value::as_str)
            == Some(tag)
    })?;
    Some(format!("{definition}/oneOf/{at}"))
}

/// The generated events of every kind reach every property and every branch of the schema of its
/// data, in every version that this build writes, so that the golden events chosen from them can
/// fill every place of the kind, but for the parts that [`UNREACHED`] names, each of which is
/// reached by no event of its kind. The check names every part that no generated event of the kind
/// reaches.
#[test]
fn the_generated_events_of_a_kind_reach_every_part_of_its_data() {
    let root = crate::schema::event().to_value();
    let validator = Validator::new(&root);
    let mut breaches = Vec::new();
    for name in Data::KINDS {
        // The data of every version that this build writes: the latest by the stored name, and an
        // older one by the stored name with its version.
        let latest = Data::current(name).expect("a kind of the list").get();
        let mut parts = BTreeSet::new();
        for (_, version) in written_versions()
            .into_iter()
            .filter(|(kind, _)| kind == name)
        {
            let definition = if version == latest {
                (*name).to_owned()
            } else {
                format!("{name}.v{version}")
            };
            parts_of(
                &root,
                &format!("/$defs/{definition}"),
                &mut BTreeSet::new(),
                &mut parts,
            );
        }
        let mut reached = BTreeSet::new();
        for event in draws(name) {
            let notes = validator
                .validate(&serde_json::to_value(&event).unwrap())
                .expect("a generated event keeps the schema");
            reached.extend(notes.into_values().flatten());
        }
        let unreached: Vec<(String, String)> = UNREACHED
            .iter()
            .filter(|(kind, _, _, _)| kind == name)
            .map(|(_, definition, tag, _)| {
                let below = variant_of(&root, definition, tag).unwrap_or_default();
                (format!("{definition} {tag}"), below)
            })
            .collect();
        let excused = |part: &str| {
            unreached.iter().any(|(_, below)| {
                !below.is_empty() && (part == below || part.starts_with(&format!("{below}/")))
            })
        };
        breaches.extend(
            parts
                .difference(&reached)
                .filter(|part| !excused(part))
                .map(|part| format!("{name}: {part} is reached by no generated event")),
        );
        for (named, below) in &unreached {
            if !parts.contains(below) || reached.contains(below) {
                breaches.push(format!("{name}: {named} is named unreached and is not"));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The parts of the envelope that the generated events of a kind reach: each kind of actor, a
/// schedule and a rule each with a project and with none, and each id of the tree present and
/// absent.
fn envelope_parts(event: &EventFields) -> Vec<String> {
    use super::tests::By;
    use crate::actor::Actor;
    let by = match &event.actor {
        None => By::Nobody,
        Some(Actor::Person { .. }) => By::Person,
        Some(Actor::Agent { agent }) if event.agent == Some(*agent) => By::OwnAgent,
        Some(Actor::Agent { .. }) => By::OtherAgent,
        Some(Actor::Schedule { .. }) => By::Schedule,
        Some(Actor::Rule { .. }) => By::Rule,
    };
    let mut parts = vec![format!("the actor {by:?}")];
    if matches!(by, By::Schedule | By::Rule) {
        let project = event.actor.as_ref().and_then(Actor::project);
        let of = if project.is_some() {
            "of a project"
        } else {
            "of the installation"
        };
        parts.push(format!("the actor {by:?} {of}"));
    }
    for (id, present) in [
        ("run", event.run.is_some()),
        ("agent", event.agent.is_some()),
        ("session", event.session.is_some()),
        ("turn", event.turn.is_some()),
    ] {
        let state = if present { "present" } else { "absent" };
        parts.push(format!("the {id} {state}"));
    }
    parts
}

/// The generated events of every kind reach every part of the envelope that its row of the table
/// of kinds admits: each kind of actor of the row, a schedule and a rule each with a project and
/// with none where the row admits them, and each id of the tree that the kind's depths leave
/// optional, present and absent. A generator that never draws one of them leaves the golden
/// events and every test over the draws blind to it, so the check names every part that no
/// generated event of the kind reaches, with the generator to change.
#[test]
fn the_generated_events_of_a_kind_reach_every_part_of_its_envelope() {
    use super::tests::{By, TABLE};
    let mut breaches = Vec::new();
    for (name, least, most, _, _, admitted) in TABLE {
        let mut reached = BTreeSet::new();
        for event in draws(name) {
            reached.extend(envelope_parts(&event));
        }
        let mut wanted = BTreeSet::new();
        for by in *admitted {
            wanted.insert(format!("the actor {by:?}"));
            if matches!(by, By::Schedule | By::Rule) {
                wanted.insert(format!("the actor {by:?} of a project"));
                wanted.insert(format!("the actor {by:?} of the installation"));
            }
        }
        for (id, level) in [
            ("run", Depth::Run),
            ("agent", Depth::Agent),
            ("session", Depth::Session),
            ("turn", Depth::Turn),
        ] {
            if *least < level && level <= *most {
                wanted.insert(format!("the {id} present"));
                wanted.insert(format!("the {id} absent"));
            }
        }
        breaches.extend(wanted.difference(&reached).map(|part| {
            format!(
                "{name}: {part} is reached by no generated event. Draw it: the actor in actor() in src/strategy/mod.rs, and the actor and the depth that an event takes in fields() in src/strategy/event.rs"
            )
        }));
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The golden events of every kind fill every place that its generated events fill, the envelope
/// included: every name inside an object that is not `null`, by its path and the variant that it
/// sits under, and every variant. So a reader or a writer of a type that changes what is written
/// for a place fails on a golden file, even where the schema stays as it is. The check names every
/// place that no golden event of the kind fills.
#[test]
fn the_golden_events_of_a_kind_fill_every_place_of_its_generated_events() {
    let folder = folder::open();
    let root = crate::schema::event().to_value();
    let validator = Validator::new(&root);
    let mut breaches = Vec::new();
    for name in Data::KINDS {
        let mut drawn = BTreeSet::new();
        for event in draws(name) {
            drawn.extend(places(&validator, &serde_json::to_value(&event).unwrap()));
        }
        let mut golden = BTreeSet::new();
        for event in folder.events(name) {
            golden.extend(places(&validator, &serde_json::to_value(&event).unwrap()));
        }
        breaches.extend(
            drawn
                .difference(&golden)
                .map(|place| format!("{name}: {place} is filled by no golden event. {MAKE_AGAIN}")),
        );
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every version that this build writes of every kind, from the oldest it writes to the latest, in
/// the order of [`Data::KINDS`].
fn written_versions() -> Vec<(&'static str, u32)> {
    Data::KINDS
        .iter()
        .flat_map(|name| {
            let oldest = Data::oldest(name).expect("a kind of the list").get();
            let latest = Data::current(name).expect("a kind of the list").get();
            (oldest..=latest).map(move |version| (*name, version))
        })
        .collect()
}

/// One line of the ledger: the family, the kind, the version, the hash of the kind's schema and
/// the hash of its golden file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in crate::event) struct Line {
    family: String,
    kind: String,
    version: u32,
    schema: String,
    golden: String,
}

impl Line {
    /// The place of the line in the order of the ledger: the kinds in the order of [`Data::KINDS`],
    /// and the versions of a kind in ascending order.
    fn order(&self) -> (usize, u32) {
        let place = Data::KINDS
            .iter()
            .position(|kind| *kind == self.kind)
            .unwrap_or(usize::MAX);
        (place, self.version)
    }

    fn text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.family, self.kind, self.version, self.schema, self.golden
        )
    }
}

/// The head of the ledger, which says what its lines are.
const LEDGER_HEAD: &str = "\
# The ledger of kinds (docs/testing.md, the coverage ledger). One line for every version of every
# kind: its family, its kind, its version, the SHA-256 of the canonical text of the kind's schema
# in that version, and the SHA-256 of its golden file, golden/<kind>/v<version>.jsonl. A line is
# never changed once written, and the current version of a kind is its highest line.
";

/// Whether a text is a SHA-256 in lowercase hexadecimal.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A line of the ledger, from its text.
fn line_of(text: &str) -> Option<Line> {
    match text.split(' ').collect::<Vec<_>>()[..] {
        [family, kind, version, schema, golden]
            if version.parse::<u32>().is_ok() && is_hash(schema) && is_hash(golden) =>
        {
            Some(Line {
                family: family.to_owned(),
                kind: kind.to_owned(),
                version: version.parse().unwrap(),
                schema: schema.to_owned(),
                golden: golden.to_owned(),
            })
        }
        _ => None,
    }
}

/// The text of the ledger with lines added, each in its place in the order of the file: before the
/// first line that comes after it, so that two changes that each add a kind do not both write the
/// last line. Every line that is there stays as it is.
fn with_lines(text: &str, added: &[Line]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for line in added {
        let at = lines
            .iter()
            .position(|there| line_of(there).is_some_and(|there| there.order() > line.order()))
            .unwrap_or(lines.len());
        lines.insert(at, line.text());
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// The canonical text of a kind's schema in a version in a root schema: its branch of that version,
/// which holds its stored name and version, its depth and its actor, with its data and every type
/// that it refers to written in place, without the words that only describe (`description`,
/// `title`, `examples`, `$comment`), with the keys of every object sorted, and with every list
/// whose order says nothing sorted. So a doc comment, the name of a Rust type or the order of the
/// variants of an enum never moves it, and every change of what is stored does.
fn canonical_schema(root: &Value, kind: &str, version: u32) -> String {
    let branch = root["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|branch| {
            branch["properties"]["kind"]["const"] == kind
                && branch["properties"]["version"]["const"] == version
        })
        .expect("a branch of every version that this build writes of every kind");
    let canonical = canonical(branch, &root["$defs"], 0);
    serde_json::to_string(&canonical).unwrap()
}

/// The words of a schema that only describe.
const DESCRIBING: [&str; 4] = ["description", "title", "examples", "$comment"];

/// A list whose order says nothing, sorted by the text of its items.
fn sorted(items: Vec<Value>) -> Value {
    let mut texts: Vec<(String, Value)> = items
        .into_iter()
        .map(|item| (serde_json::to_string(&item).unwrap(), item))
        .collect();
    texts.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(texts.into_iter().map(|(_, item)| item).collect())
}

/// A schema without the words that only describe, its references written in place, its keys
/// sorted, and every list whose order says nothing sorted: `enum`, `required`, the branches of
/// `oneOf`, `anyOf` and `allOf`, and a `type` that is a list. A reader takes no number for the name
/// of a variant, so the order of the variants says nothing to a reader either. The order of
/// `prefixItems` says something, and stays. The names under `properties` and `$defs` are names and
/// not words, and stay.
fn canonical(schema: &Value, defs: &Value, depth: usize) -> Value {
    assert!(depth < 64, "a type that holds itself");
    let Value::Object(fields) = schema else {
        return schema.clone();
    };
    let mut kept: Vec<(String, Value)> = Vec::new();
    for (keyword, value) in fields {
        if DESCRIBING.contains(&keyword.as_str()) {
            continue;
        }
        let value = match (keyword.as_str(), value) {
            ("properties" | "patternProperties" | "$defs", Value::Object(map)) => {
                let mut names: Vec<(&String, &Value)> = map.iter().collect();
                names.sort_by_key(|(name, _)| *name);
                Value::Object(
                    names
                        .into_iter()
                        .map(|(name, inner)| (name.clone(), canonical(inner, defs, depth + 1)))
                        .collect(),
                )
            }
            ("allOf" | "anyOf" | "oneOf", Value::Array(items)) => sorted(
                items
                    .iter()
                    .map(|inner| canonical(inner, defs, depth + 1))
                    .collect(),
            ),
            ("prefixItems", Value::Array(items)) => Value::Array(
                items
                    .iter()
                    .map(|inner| canonical(inner, defs, depth + 1))
                    .collect(),
            ),
            ("enum" | "required" | "type", Value::Array(items)) => sorted(items.clone()),
            (
                "items"
                | "additionalProperties"
                | "not"
                | "if"
                | "then"
                | "else"
                | "contains"
                | "propertyNames"
                | "unevaluatedProperties"
                | "unevaluatedItems",
                inner,
            ) => canonical(inner, defs, depth + 1),
            _ => value.clone(),
        };
        kept.push((keyword.clone(), value));
    }
    if let Some(at) = kept.iter().position(|(keyword, _)| keyword == "$ref") {
        let (_, reference) = kept.remove(at);
        let name = reference
            .as_str()
            .and_then(|reference| reference.strip_prefix("#/$defs/"))
            .expect("a reference to a type under $defs");
        let target = canonical(&defs[name], defs, depth + 1);
        if kept.is_empty() {
            return target;
        }
        kept.push(("allOf".to_owned(), Value::Array(vec![target])));
    }
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Object(kept.into_iter().collect())
}

/// The SHA-256 of the canonical text of a kind's schema in a version in a root schema, in lowercase
/// hexadecimal.
fn schema_hash(root: &Value, kind: &str, version: u32) -> String {
    hex(crate::id::sha256(
        canonical_schema(root, kind, version).as_bytes(),
    ))
}

/// The ledger of kinds holds the form of every kind: for every kind of [`Data::KINDS`] a line of
/// every version that this build writes, whose hash is the hash of the kind's schema in that
/// version in this build, and for every line a known kind of its family, a version that this build
/// reads, and its golden file with the hash that the line holds, so that a golden file changed by
/// a byte fails even where it still reads. A kind and a version have one line, and old lines stay.
///
/// A hash that differs means that the stored form of the kind moved. From the freeze of B07 that
/// is a new version: raise the kind's version, add the upcast from the version before, and run
/// `HIVE_GOLDEN=add cargo test -p hive-core` to write the golden file and the line of the new
/// version. Before the freeze nothing is stored in the field, so a kind may still be corrected in
/// place: delete its golden file and its line, and those of the reports about it, and run the same,
/// which writes them anew.
///
/// An upgrade of `schemars` that moves the hashes moves no stored form, and the golden files, which
/// do not change, prove it. The guard of the contract freeze refuses a change to a line of the
/// ledger, so from the freeze such an upgrade keeps every hash, or it comes after a contract change
/// to the guard.
///
/// With `HIVE_GOLDEN=add` a missing line of a version that this build writes of a kind is added in
/// its place in the order of the file by [`folder::open`], after the golden files, and a line that
/// is there is never changed. The check names every breach it finds.
#[test]
fn the_ledger_holds_the_form_of_every_kind() {
    let folder = folder::open();
    let root = crate::schema::event().to_value();
    let (lines, strays) = folder.ledger();
    let mut breaches: Vec<String> = strays
        .into_iter()
        .map(|line| format!("{line:?} is no line of the ledger"))
        .collect();
    for (name, version) in written_versions() {
        let schema = schema_hash(&root, name, version);
        let line = lines
            .iter()
            .find(|line| line.kind == *name && line.version == version);
        match line {
            Some(line) if line.schema == schema => {}
            Some(line) => breaches.push(format!(
                "the schema of {name} v{version} moved from its line in the ledger: the line holds {}, this build gives {schema}. From the freeze of B07 a change of form is a new version: raise the version, add the upcast, and run {ADD} to add the golden file and the line. Before it the kind may be corrected in place: delete golden/{name}/v{version}.jsonl and its line, and those of the reports about it, and run {ADD}, which writes them anew. Where an upgrade of schemars moved the hash, the upgrade keeps every hash, or it comes after a contract change to the guard of the contract freeze",
                line.schema
            )),
            None => breaches.push(format!(
                "{name} v{version} has no line in the ledger: run {ADD} to add it"
            )),
        }
    }
    let mut seen = BTreeSet::new();
    let versions: BTreeMap<&str, u32> = Data::KINDS
        .iter()
        .map(|name| {
            (
                *name,
                Data::current(name).expect("a kind of the list").get(),
            )
        })
        .collect();
    for line in &lines {
        let at = format!("{} v{}", line.kind, line.version);
        if !seen.insert((line.kind.clone(), line.version)) {
            breaches.push(format!("{at} has two lines"));
        }
        match versions.get(line.kind.as_str()) {
            None => breaches.push(format!("{at}: a kind this build does not know")),
            Some(current) if line.version > *current => {
                breaches.push(format!("{at}: this build writes version {current}"));
            }
            Some(_) => {}
        }
        if line.kind.split_once('.').map(|(family, _)| family) != Some(line.family.as_str()) {
            breaches.push(format!(
                "{at}: the family {} is not the kind's",
                line.family
            ));
        }
        match folder.hash(&line.kind, line.version) {
            None => breaches.push(format!("{at}: no golden file")),
            Some(golden) if golden != line.golden => breaches.push(format!(
                "{at}: the golden file is not the file of its line: the line holds {}, the file is {golden}. Restore the file: {MAKE_AGAIN}",
                line.golden
            )),
            Some(_) => {}
        }
    }
    let (files, _) = folder.files();
    for (kind, file_versions) in files {
        for version in file_versions {
            if !seen.contains(&(kind.clone(), version)) {
                breaches.push(format!("{kind}/v{version}.jsonl has no line in the ledger"));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every list whose order says nothing, in every schema of a value, reversed.
fn reversed(schema: &mut Value) {
    match schema {
        Value::Object(fields) => {
            for (keyword, value) in fields.iter_mut() {
                if let (
                    "enum" | "required" | "type" | "oneOf" | "anyOf" | "allOf",
                    Value::Array(items),
                ) = (keyword.as_str(), &mut *value)
                {
                    items.reverse();
                }
                reversed(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(reversed),
        _ => {}
    }
}

/// The order of a list whose order says nothing is no part of the form of a kind: with the variants
/// of every enum, those with data and those without, the names that are required, and the types
/// of a field in the other order, the canonical text of every kind stays. A change of a stored form
/// still moves it, as `the_ledger_holds_the_form_of_every_kind` holds.
#[test]
fn the_order_of_the_variants_of_an_enum_moves_no_line_of_the_ledger() {
    let root = crate::schema::event().to_value();
    let mut other = root.clone();
    reversed(&mut other);
    assert_ne!(root, other);
    let moved: Vec<(&str, u32)> = written_versions()
        .into_iter()
        .filter(|(kind, version)| {
            canonical_schema(&root, kind, *version) != canonical_schema(&other, kind, *version)
        })
        .collect();
    assert!(
        moved.is_empty(),
        "kinds whose canonical text moved: {moved:?}"
    );
    let mut renamed = root.clone();
    let variant = renamed
        .pointer_mut("/$defs/ExitStatus/oneOf/1/properties/kind/const")
        .expect("a variant with data");
    *variant = Value::from("killed");
    assert_ne!(
        canonical_schema(&root, "task.check_failed", 1),
        canonical_schema(&renamed, "task.check_failed", 1)
    );
}

/// The section of `docs/concepts/event.md` on the kinds, up to the next section.
fn section_of_kinds() -> String {
    let page =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/event.md");
    let page = std::fs::read_to_string(page).unwrap();
    let rest = page
        .split("\n## Kinds\n")
        .nth(1)
        .expect("a section of kinds");
    rest.split("\n## ").next().unwrap().to_owned()
}

/// The kinds that every table in the section on the kinds in `docs/concepts/event.md` names, by
/// family and kind as they are stored, each as often as the tables name it. A row that names no
/// single family is named as it is, so that a table of another shape fails.
fn kinds_in_the_docs() -> Vec<String> {
    let section = section_of_kinds();
    let tables: Vec<&str> = section
        .split("\n\n")
        .filter(|block| block.starts_with('|'))
        .collect();
    assert!(!tables.is_empty(), "a table of kinds");
    let words = |cell: &str| -> Vec<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    };
    let mut kinds = Vec::new();
    for table in tables {
        for row in table.lines().skip(2) {
            let cells: Vec<&str> = row.split('|').collect();
            let families = words(cells.get(1).copied().unwrap_or_default());
            let [family] = &families[..] else {
                kinds.push(format!("<a row without one family: {row}>"));
                continue;
            };
            kinds.extend(
                words(cells.get(2).copied().unwrap_or_default())
                    .iter()
                    .map(|kind| format!("{family}.{kind}")),
            );
        }
    }
    kinds
}

/// The folder of every kind is a name that every system holds: the family and the kind of every
/// kind of this build are names that the name types of the crate take, by the same check that
/// refuses a name that Windows reserves for a device, such as `aux` or `con`. A golden folder named
/// after such a family cannot be checked out on every version of Windows. The reader keeps the
/// wider grammar of a kind, since it reads the kinds of other builds as well. The check names every
/// kind that breaks the rule.
#[test]
fn the_folder_of_every_kind_is_a_name_that_every_system_holds() {
    let breaches: Vec<String> = Data::KINDS
        .iter()
        .flat_map(|kind| {
            let (family, name) = kind.split_once('.').expect("a family and a kind");
            [family, name]
                .into_iter()
                .filter(|part| crate::name::check(part).is_err())
                .map(move |part| {
                    format!(
                        "{kind}: {part} is no name that the name types of the crate take, so the golden folder of the kind cannot be checked out on every system. Name the kind otherwise"
                    )
                })
        })
        .collect();
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The ledger's first line: the kinds in the docs are the kinds in the code. The tables of the
/// section on the kinds in `docs/concepts/event.md` name every kind of [`Data::KINDS`] once and no
/// other. The check names every kind that is in one and not in the other, and every kind that the
/// tables name twice.
#[test]
fn the_kinds_in_the_docs_are_the_kinds_in_the_code() {
    let docs = kinds_in_the_docs();
    let mut breaches = Vec::new();
    let mut seen = BTreeSet::new();
    for kind in &docs {
        if !seen.insert(kind.as_str()) {
            breaches.push(format!("{kind}: named twice in the docs"));
        }
        if !Data::KINDS.contains(&kind.as_str()) {
            breaches.push(format!("{kind}: in the docs and not in the code"));
        }
    }
    for kind in Data::KINDS {
        if !seen.contains(kind) {
            breaches.push(format!("{kind}: in the code and not in the docs"));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// A word in backticks of the column Carries: the kinds that the column names after it, as in
/// `harness_id` (in called and finished). A mention alone names none.
#[derive(Default)]
struct Named {
    /// The kinds named after a mention, by their names within the family.
    kinds: BTreeSet<String>,
}

/// The kinds that a text names right after a word in backticks: ` (in a, b and c)`.
fn kinds_after(rest: &str) -> BTreeSet<String> {
    let Some(list) = rest
        .strip_prefix(" (in ")
        .and_then(|rest| rest.split_once(')'))
    else {
        return BTreeSet::new();
    };
    list.0
        .split(", ")
        .flat_map(|part| part.split(" and "))
        .map(|kind| kind.trim().to_owned())
        .collect()
}

/// The rows of the section on the kinds in `docs/concepts/event.md`, by family: the kinds that
/// the row names and the words in backticks of its column Carries, each as [`Named`].
fn rows_of_kinds() -> BTreeMap<String, (Vec<String>, BTreeMap<String, Named>)> {
    let words = |cell: &str| -> Vec<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    };
    let mut rows = BTreeMap::new();
    for row in section_of_kinds()
        .lines()
        .filter(|line| line.starts_with("| `"))
    {
        let cells: Vec<&str> = row.split('|').collect();
        let family = words(cells[1]).concat();
        let kinds = words(cells.get(2).copied().unwrap_or_default());
        let mut carries: BTreeMap<String, Named> = BTreeMap::new();
        let cell = cells.get(3).copied().unwrap_or_default();
        let parts: Vec<&str> = cell.split('`').collect();
        for (index, word) in parts.iter().enumerate().skip(1).step_by(2) {
            let after = kinds_after(parts.get(index + 1).copied().unwrap_or_default());
            let named = carries.entry((*word).to_owned()).or_default();
            named.kinds.extend(after);
        }
        rows.insert(family, (kinds, carries));
    }
    rows
}

/// The words that a schema can hold: the name of every property, and every value of a text that
/// is fixed, by `const` or `enum`, in it and in every type that it refers to.
fn words_of(
    root: &Value,
    schema: &Value,
    seen: &mut BTreeSet<String>,
    words: &mut BTreeSet<String>,
) {
    let Value::Object(fields) = schema else {
        return;
    };
    for (keyword, value) in fields {
        match (keyword.as_str(), value) {
            ("$ref", Value::String(reference)) => {
                let name = reference.trim_start_matches("#/$defs/");
                if seen.insert(name.to_owned()) {
                    words_of(root, &root["$defs"][name], seen, words);
                }
            }
            ("const", Value::String(word)) => {
                words.insert(word.clone());
            }
            ("enum", Value::Array(values)) => {
                words.extend(values.iter().filter_map(Value::as_str).map(str::to_owned));
            }
            ("properties", Value::Object(names)) => {
                for (name, inner) in names {
                    words.insert(name.clone());
                    words_of(root, inner, seen, words);
                }
            }
            ("anyOf" | "oneOf" | "allOf" | "prefixItems", Value::Array(branches)) => {
                for branch in branches {
                    words_of(root, branch, seen, words);
                }
            }
            ("items" | "additionalProperties", inner) => words_of(root, inner, seen, words),
            _ => {}
        }
    }
}

/// The column Carries of `docs/concepts/event.md` says what the kinds of each family hold, both
/// ways: every field of the data of every kind is named in backticks in the row of its family, per
/// kind, and every word in backticks in that row is a field or a value of the kinds of the family,
/// in any version that this build writes.
/// A field that several kinds of a family hold is named with the kinds that hold it after it, as
/// `harness_id` (in called and finished), so that the row says where the field stands and not
/// only how often it is named: a mention alone does not count for such a field, and taking a kind
/// from the list fails although the field is still named elsewhere. So a field added to a kind
/// shows on the page, and a word on the page names what is stored. The check names every field and
/// every word that breaks the rule.
#[test]
fn the_column_carries_names_every_field_of_its_family_and_nothing_else() {
    let root = crate::schema::event().to_value();
    let rows = rows_of_kinds();
    assert!(!rows.is_empty(), "rows of kinds in docs/concepts/event.md");
    let mut breaches = Vec::new();
    for (family, (kinds, carries)) in &rows {
        let at = format!("docs/concepts/event.md, the row of `{family}`, column Carries");
        let mut reachable = BTreeSet::new();
        let mut holders: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for kind in kinds {
            let name = format!("{family}.{kind}");
            let Some(data) = root["$defs"].get(&name) else {
                continue;
            };
            let fields = data["properties"].as_object().into_iter().flatten();
            for (field, _) in fields {
                holders.entry(field.clone()).or_default().push(name.clone());
                if !carries.contains_key(field) {
                    breaches.push(format!(
                        "{at}: the field `{field}` of {name} is not named. Name it in the row in backticks, where the row says what {name} holds"
                    ));
                }
            }
            words_of(&root, data, &mut BTreeSet::new(), &mut reachable);
            // An older version that this build writes beside the latest, under `$defs` by the
            // stored name with `.v` and its number, holds values that the latest may not, as the
            // reasons of the first version of `secret.denied`.
            let older = format!("{name}.v");
            for (_, data) in root["$defs"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(def, _)| def.starts_with(&older))
            {
                words_of(&root, data, &mut BTreeSet::new(), &mut reachable);
            }
        }
        for (field, kinds) in &holders {
            let Some(named) = carries.get(field) else {
                continue;
            };
            let holding: BTreeSet<String> = kinds
                .iter()
                .map(|kind| kind.trim_start_matches(&format!("{family}.")).to_owned())
                .collect();
            for kind in named.kinds.difference(&holding) {
                breaches.push(format!(
                    "{at}: the row names `{field}` in {kind}, which holds no such field. Name after a field only the kinds that hold it"
                ));
            }
            let unnamed: Vec<&String> = holding.difference(&named.kinds).collect();
            if holding.len() > 1 && !unnamed.is_empty() {
                breaches.push(format!(
                    "{at}: the field `{field}` is held by {holding:?}, and the row names it with the kinds {:?} after it, without {unnamed:?}. A field that several kinds hold is named with the kinds that hold it, as `{field}` (in a, b and c), where the row says what they hold, and a mention alone does not count",
                    named.kinds
                ));
            }
        }
        for word in carries.keys().filter(|word| !reachable.contains(*word)) {
            breaches.push(format!(
                "{at}: `{word}` is no field and no value of the kinds of {family}. Write a field or a value of the family in backticks as it is stored, or the word without them"
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The head of the file of the references, which says what its lines are.
const REFERENCES_HEAD: &str = "\
# The references of the kinds (docs/concepts/event.md, the kinds; docs/testing.md). One line for
# each place of the data of each kind that holds an id: the kind, the path of the place, and the
# type of the id. A list item is # in the path, and a variant of an enum is named by its kind in
# parentheses. One line as well for each place that names something by no id, by a name, an
# external id, a fingerprint, the key of a profile, a handle, a body, a class of tools, the
# setting of a dial, a point, a path in a workspace or a folder of a node, which says after its
# type what the place names: a join to the place of each event that it pairs with, the definition
# of which it names, or a label that joins nothing. The file is derived from the types and from
# NAMED in crates/hive-core/src/event/tests/places.rs: the tests write it anew with
# HIVE_GOLDEN=add, under cargo test, and hold it equal to them otherwise. Its diff shows every
# reference that a change adds, moves or takes away.
";

/// The places that hold an id in a schema, by their paths from `path`, each with the type of the
/// id: a reference to a type of `$defs` whose text is a UUID. Beside them, the places whose type
/// names something by no id ([`names_by_no_id`]), each with its type. A type that holds itself is
/// followed once on each path.
fn references_of(
    root: &Value,
    schema: &Value,
    path: &str,
    stack: &mut Vec<String>,
    found: &mut BTreeSet<(String, String)>,
) {
    let Value::Object(fields) = schema else {
        return;
    };
    for (keyword, value) in fields {
        match (keyword.as_str(), value) {
            ("$ref", Value::String(reference)) => {
                let name = reference.trim_start_matches("#/$defs/");
                let target = &root["$defs"][name];
                if target["format"] == "uuid" || names_by_no_id(name) {
                    found.insert((path.to_owned(), name.to_owned()));
                } else if !stack.iter().any(|on| on == name) {
                    stack.push(name.to_owned());
                    references_of(root, target, path, stack, found);
                    stack.pop();
                }
            }
            ("properties", Value::Object(names)) => {
                for (name, inner) in names {
                    references_of(root, inner, &format!("{path}/{name}"), stack, found);
                }
            }
            ("anyOf" | "oneOf" | "allOf", Value::Array(branches)) => {
                for branch in branches {
                    let at = match branch
                        .pointer("/properties/kind/const")
                        .and_then(Value::as_str)
                    {
                        Some(tag) => format!("{path}({tag})"),
                        None => path.to_owned(),
                    };
                    references_of(root, branch, &at, stack, found);
                }
            }
            ("prefixItems", Value::Array(items)) => {
                for (index, item) in items.iter().enumerate() {
                    references_of(root, item, &format!("{path}/{index}"), stack, found);
                }
            }
            ("items", inner) => references_of(root, inner, &format!("{path}/#"), stack, found),
            ("additionalProperties", inner) => {
                references_of(root, inner, &format!("{path}/*"), stack, found);
            }
            _ => {}
        }
    }
}

/// The places of every kind in the order of [`Data::KINDS`], each kind's by their paths: the kind,
/// the path and the type of each place that holds an id or names something by no id, in any
/// version that this build writes. An older version that it writes beside the latest stands under
/// `$defs` by the stored name with `.v` and its number, and may hold a place that the latest does
/// not, as the item of a person in the reason of the first version of `secret.denied`.
fn places_of_kinds(root: &Value) -> Vec<(&'static str, String, String)> {
    let mut places = Vec::new();
    for name in Data::KINDS {
        let mut found = BTreeSet::new();
        references_of(root, &root["$defs"][*name], "", &mut Vec::new(), &mut found);
        let older = format!("{name}.v");
        for (_, data) in root["$defs"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(def, _)| def.starts_with(&older))
        {
            references_of(root, data, "", &mut Vec::new(), &mut found);
        }
        places.extend(found.into_iter().map(|(path, type_)| (*name, path, type_)));
    }
    places
}

/// The text of the file of the references, from the exported schema of the types: its head, and
/// the places of every kind ([`places_of_kinds`]), each that names something by no id with what
/// [`NAMED`] says it names, or `unsaid` where it says nothing.
fn references_text(root: &Value) -> String {
    let mut text = REFERENCES_HEAD.to_owned();
    for (name, path, type_) in places_of_kinds(root) {
        if names_by_no_id(&type_) {
            let what = NAMED
                .iter()
                .find(|(kind, at, _)| *kind == name && *at == path)
                .map_or_else(|| "unsaid".to_owned(), |(_, _, what)| said(what));
            text.push_str(&format!("{name} {path} {type_} {what}\n"));
        } else {
            text.push_str(&format!("{name} {path} {type_}\n"));
        }
    }
    text
}

/// Every place of the data of a kind that names something by no id, by a name, an external id, a
/// fingerprint, the key of a profile, a handle, a body, a class of tools, the setting of a dial, a
/// point, a path in a workspace or a folder of a node ([`names_by_no_id`]), says what it names in
/// [`NAMED`] in `src/event/tests/places.rs`: a join to an event, with the kind and the place it
/// joins, the name of a definition, with what is defined, or a label. The check refuses a place of
/// such a type that the table does not hold, a line of the table whose place is gone or holds no
/// such type, a line said twice, and a join to a place that no kind has with the type of the
/// place that joins. It names every breach.
#[test]
fn every_place_that_names_by_no_id_says_what_it_names() {
    let root = crate::schema::event().to_value();
    let places = places_of_kinds(&root);
    let type_at = |kind: &str, path: &str| {
        places
            .iter()
            .find(|(name, at, _)| *name == kind && at == path)
            .map(|(_, _, type_)| type_.clone())
    };
    let table = "NAMED in crates/hive-core/src/event/tests/places.rs";
    let mut breaches = Vec::new();
    for (kind, path, type_) in &places {
        let said = NAMED
            .iter()
            .filter(|(name, at, _)| name == kind && at == path)
            .count();
        if names_by_no_id(type_) && said != 1 {
            breaches.push(format!(
                "{kind} {path}: a place of the type {type_} that {table} says {said} times. Say once what it names: a join to an event, with the kind and the place it joins, the definition of which it names, or a label"
            ));
        }
    }
    for (kind, path, what) in NAMED {
        let Some(type_) = type_at(kind, path).filter(|type_| names_by_no_id(type_)) else {
            breaches.push(format!(
                "{kind} {path}: in {table}, and no place of the kind that names something by no id. Take the line out, or give the path that the file of the references writes"
            ));
            continue;
        };
        if let What::Join(joined) = what {
            for (other, at) in *joined {
                if type_at(other, at).as_deref() != Some(type_.as_str()) {
                    breaches.push(format!(
                        "{kind} {path}: joins {other} {at} in {table}, which is no place of the type {type_}. Name the place of the event it pairs with, as the file of the references writes it"
                    ));
                }
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every text type of the exported schema that is no UUID and no word of a closed list is counted
/// by [`names_by_no_id`], so that the file of the references writes what each of its places names,
/// or stands in [`LEFT_OUT`] in `src/event/tests/places.rs` with the reason why it names nothing.
/// So a text type added to the schema fails here until it is placed in one of the two. The check
/// names every type that breaks the rule, and every line of the list that is stale.
#[test]
fn every_text_type_of_the_schema_is_counted_or_left_out_with_its_reason() {
    use super::tests::places::LEFT_OUT;
    let root = crate::schema::event().to_value();
    let mut breaches = Vec::new();
    let mut texts = BTreeSet::new();
    for (name, def) in root["$defs"]
        .as_object()
        .expect("the schema defines its types")
    {
        let text = def["type"] == "string"
            || def["type"]
                .as_array()
                .is_some_and(|types| types.iter().any(|type_| type_ == "string"));
        let closed = def.get("enum").is_some() || def.get("const").is_some();
        if text && def["format"] != "uuid" && !closed {
            texts.insert(name.clone());
        }
    }
    for name in &texts {
        let left_out = LEFT_OUT.iter().any(|(left, _)| left == name);
        if names_by_no_id(name) == left_out {
            breaches.push(format!(
                "{name}: a text type of the exported schema that is {}. Count it in names_by_no_id in src/event/tests/places.rs where it names something, a thing of the record, a definition or a label, and say what each of its places names in NAMED there; else put it in LEFT_OUT there with the reason why it names nothing",
                if left_out { "both counted and left out" } else { "neither counted nor left out" }
            ));
        }
    }
    for (name, reason) in LEFT_OUT {
        if !texts.contains(*name) || reason.is_empty() {
            breaches.push(format!(
                "{name}: in LEFT_OUT in src/event/tests/places.rs, and no text type of the exported schema, or without a reason. Take the line out"
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The file of the references, `crates/hive-core/golden/references.txt`, beside the ledger, is the
/// references of the types: for every kind, each place of its data that holds an id, by its path,
/// with the type of the id, and each place that names something by no id with its type and what
/// [`NAMED`] says it names. It is derived, so with `HIVE_GOLDEN=add`, under `cargo test`, the test
/// writes it anew, as the exported schema is. The check names every line that differs.
#[test]
fn the_references_of_the_kinds_are_the_references_of_their_types() {
    let folder = folder::open();
    let root = crate::schema::event().to_value();
    let text = references_text(&root);
    if adding() {
        folder.write_references(&text);
    }
    let file = folder.references().unwrap_or_default();
    let lines = |text: &str| -> BTreeSet<String> {
        text.lines()
            .filter(|line| !line.starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    let (there, derived) = (lines(&file), lines(&text));
    let mut breaches: Vec<String> = derived
        .difference(&there)
        .map(|line| format!("{line}: a reference of the types that the file lacks"))
        .chain(
            there
                .difference(&derived)
                .map(|line| format!("{line}: in the file, and no reference of the types")),
        )
        .collect();
    if breaches.is_empty() && file != text {
        breaches.push("the head or the order of the lines is not the derived one".to_owned());
    }
    assert!(
        breaches.is_empty(),
        "crates/hive-core/golden/references.txt is not the references of the types: run {ADD} to write it anew, and read its diff, where every reference that the change adds, moves or takes away shows. {breaches:#?}"
    );
}
