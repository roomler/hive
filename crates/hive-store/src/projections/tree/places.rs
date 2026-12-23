//! The places of the tree: which workspaces are one folder.
//!
//! An event names a workspace by the id that its adapter derived from the folder as the harness
//! reported it, so two spellings of one folder are two workspaces. The record of each workspace,
//! `workspace.recorded`, says the folder as reported and what the file system of its node said of
//! it ([`Recorded`]). This part of the tree reads the records and puts the workspaces of one folder
//! in one place:
//!
//! - **The key of a record** is the key of the spelling (`hive_core::place::Spelling`) of its
//!   resolved folder, and of its folder as reported where it did not resolve, by the rules of the
//!   system that the record names.
//! - **Two records are one place** where they are of one node and have one key, or one source on
//!   a Linux node, and where they are records of one workspace. One place joins every record that
//!   such a chain of pairs reaches.
//! - **A place is shown** by one of its workspaces: the workspace of the earliest start of a
//!   session in the place, by the time of the start and then by the id of the session, and where
//!   the log holds no start of a session in the place, the least id of its workspaces. Each start
//!   that the log holds counts, also one that an earlier start of its session stands before. So the
//!   place is shown by a workspace that events name. Its folder is the resolved folder of a record
//!   of that workspace, or the folder as reported where it did not resolve, spelled by the rules of
//!   its system, and its key is the key of that record. Its checkout and its repository are those
//!   of the first record that says them, the records of the workspaces standing in the order in
//!   which their workspaces would show the place.
//! - **Of several records of one workspace**, which the file system of its node may have answered
//!   otherwise at two times, the first by what each says stands: by the resolved folder, the
//!   source, the checkout and the repository, each as text and none first.
//!
//! The places depend on the set of records and on the starts of the sessions alone, never on the
//! order in which they came and never on the time of a record, which is the time at which Hive
//! first met a folder and so follows the order in which the inputs arrived. A workspace that no
//! record names has no place, and the tree shows it by its own id.
//!
//! The records are the world, and stay whatever folds. Of the starts, the places keep one for
//! each workspace, the earliest that the log names there ([`Places::start`]), and keep it as a
//! group of runs folds (`crate::log::fold`) and comes back. It is the least of the starts that the
//! log holds, so it is the same whatever order they came in, whatever folded and came back
//! between them, and whether a rebuild read the log in one page or in many: a session that came
//! back, or whose later start was replaced by an earlier one, leaves nothing that a rebuild would
//! not hold. A start whose event comes again with another text is taken back
//! ([`Places::take_back`]), so the places keep a few of the earliest with their events.

use core::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

// What the record of a workspace says: the data of the kind `workspace.recorded`, which the tree
// takes as it is.
pub use hive_core::event::workspace::Recorded;
use hive_core::id::{NodeId, SessionId, WorkspaceId};
use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;
use uuid::Uuid;

use super::top::Top;

/// A record as the tree takes it: what it says, at which node, and where its event stands among
/// the events of one fact, by its time and then its id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    /// The time and the id of the event.
    pub said: (Timestamp, Uuid),
    /// The node of the event.
    pub node: NodeId,
    /// What it says.
    pub recorded: Recorded,
}

/// One place: the workspaces whose folders are one folder of one node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// The node.
    pub node: NodeId,
    /// The key of the record that shows it. Each record of the place has this key, or reaches a
    /// record of it through a chain of keys and sources.
    pub key: String,
    /// The folder that shows it.
    pub folder: Folder,
    /// Whether that folder resolved when it was recorded. One that did not was gone, or a file named it
    /// that may not have it asked for (`ingest::places`), so nothing asks for it on the word of the log.
    pub resolved: bool,
    /// The workspace that shows it.
    pub workspace: WorkspaceId,
    /// The top of its checkout, where a record says it.
    pub checkout: Option<Folder>,
    /// The common folder of its repository, where a record says it.
    pub repository: Option<Folder>,
}

/// What joins two records of one node into one place.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Link {
    /// The key of the record.
    Key(String),
    /// The source of the record on a Linux node.
    Source(String),
}

/// The records of the workspaces, and the places that they make.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Places {
    /// The records of each workspace, by the event of each.
    records: BTreeMap<WorkspaceId, BTreeMap<(Timestamp, Uuid), Record>>,
    /// The workspaces whose records hold each link of a node, which the chains of a place follow.
    /// It is made from the records alone.
    linked: BTreeMap<(NodeId, Link), BTreeSet<WorkspaceId>>,
    /// The earliest start of a session at each workspace, by its time and then by the id of the
    /// session, among every start that the log names there: of a session that stands or that
    /// folded, and also a start that an earlier start of its session stands before.
    first: BTreeMap<WorkspaceId, Top<Reverse<(Timestamp, SessionId)>>>,
}

impl Places {
    /// Takes a record. A record of an event that it holds already changes nothing.
    pub fn take(&mut self, record: Record) {
        let workspace = record.recorded.workspace;
        for link in links(&record.recorded) {
            self.linked
                .entry((record.node, link))
                .or_default()
                .insert(workspace);
        }
        self.records
            .entry(workspace)
            .or_default()
            .insert(record.said, record);
    }

    /// Takes a record, and gives the workspaces whose place shows otherwise after it: by another
    /// workspace, another folder or another checkout, or where it had none. A record joins places
    /// and splits none, so these are among the workspaces of the place of its workspace after it.
    pub fn take_changed(&mut self, record: Record) -> Vec<WorkspaceId> {
        let workspace = record.recorded.workspace;
        let mut reached = BTreeSet::from([workspace]);
        for link in links(&record.recorded) {
            reached.extend(self.linked.get(&(record.node, link)).into_iter().flatten());
        }
        let mut before: BTreeMap<WorkspaceId, Place> = BTreeMap::new();
        for at in reached {
            if before.contains_key(&at) || !self.recorded(at) {
                continue;
            }
            let joined = self.joined(at);
            if let Some(shown) = self.shown(&joined) {
                for each in joined {
                    before.insert(each, shown.clone());
                }
            }
        }
        self.take(record);
        let joined = self.joined(workspace);
        let after = self.shown(&joined);
        joined
            .into_iter()
            .filter(|each| before.get(each) != after.as_ref())
            .collect()
    }

    /// Takes a record that comes again in place of the earlier one of its event, or takes that one
    /// back where none is given, and gives the workspaces whose place shows otherwise after it. A
    /// record taken back may split a place, so every place is looked at: that is the cost of the
    /// world and not of the log, and the record of a workspace is written once.
    pub fn take_again(&mut self, id: Uuid, record: Option<Record>) -> Vec<WorkspaceId> {
        let shown = |places: &Self| -> BTreeMap<WorkspaceId, Place> {
            let recorded = places.records.keys();
            (recorded.filter_map(|workspace| Some((*workspace, places.place(*workspace)?))))
                .collect()
        };
        let before = shown(self);
        for records in self.records.values_mut() {
            records.retain(|(_, held), _| *held != id);
        }
        self.records.retain(|_, records| !records.is_empty());
        let records: Vec<Record> = (core::mem::take(&mut self.records).into_values())
            .flat_map(BTreeMap::into_values)
            .chain(record)
            .collect();
        self.linked.clear();
        for record in records {
            self.take(record);
        }
        let after = shown(self);
        let named: BTreeSet<WorkspaceId> = before.keys().chain(after.keys()).copied().collect();
        (named.into_iter())
            .filter(|workspace| before.get(workspace) != after.get(workspace))
            .collect()
    }

    /// Takes a start of a session at a workspace, every start that the log names, with the id of
    /// its event, and keeps it where it is among the earliest there by its time and then by the id
    /// of its session. Neither a fold takes a start back, which keeps it as the world, nor an
    /// earlier start of its session, so the start kept is the least of the starts of the log at
    /// the workspace, whatever their order and whatever folded and came back between them.
    pub fn start(&mut self, workspace: WorkspaceId, at: Timestamp, session: SessionId, id: Uuid) {
        let kept = self.first.entry(workspace).or_default();
        kept.take(Reverse((at, session)), id);
    }

    /// Whether the earliest start at a workspace is known.
    pub fn knows(&self, workspace: WorkspaceId) -> bool {
        self.first.get(&workspace).is_none_or(Top::known)
    }

    /// Whether the earliest start at every workspace is known.
    pub fn known(&self) -> bool {
        self.first.values().all(Top::known)
    }

    /// The workspaces of which a start that is kept is of one of these events.
    pub fn started_by(&self, ids: &BTreeSet<Uuid>) -> Vec<WorkspaceId> {
        (self.first.iter())
            .filter(|(_, kept)| ids.iter().any(|id| kept.holds(*id)))
            .map(|(workspace, _)| *workspace)
            .collect()
    }

    /// Takes back the starts of these events at a workspace, and says whether the earliest of
    /// those that are left is known.
    pub fn take_back(&mut self, workspace: WorkspaceId, ids: &BTreeSet<Uuid>) -> bool {
        let Some(kept) = self.first.get_mut(&workspace) else {
            return true;
        };
        ids.iter().for_each(|id| kept.take_back(*id));
        let known = kept.known();
        if kept.is_empty() {
            self.first.remove(&workspace);
        }
        known
    }

    /// How many entries the places hold: each record, each link and the start kept at each
    /// workspace.
    pub fn held(&self) -> usize {
        let records: usize = self.records.values().map(BTreeMap::len).sum();
        let linked: usize = self.linked.values().map(BTreeSet::len).sum();
        records + linked + self.first.len()
    }

    /// Whether a record of the workspace came.
    pub fn recorded(&self, workspace: WorkspaceId) -> bool {
        self.records.contains_key(&workspace)
    }

    /// The place of a workspace, where a record of it came.
    pub fn place(&self, workspace: WorkspaceId) -> Option<Place> {
        self.records.get(&workspace)?;
        self.shown(&self.joined(workspace))
    }

    /// The workspaces of a place, in the order of their ids: none where it is not a place of the
    /// records that came.
    pub fn workspaces(&self, place: &Place) -> Vec<WorkspaceId> {
        if !self.recorded(place.workspace) {
            return Vec::new();
        }
        let joined = self.joined(place.workspace);
        if self.shown(&joined).as_ref() != Some(place) {
            return Vec::new();
        }
        joined.into_iter().collect()
    }

    /// Drops every record and every start.
    pub fn reset(&mut self) {
        self.records.clear();
        self.linked.clear();
        self.first.clear();
    }

    /// The earliest start at a workspace that the log names.
    fn first(&self, workspace: WorkspaceId) -> Option<(Timestamp, SessionId)> {
        self.first.get(&workspace)?.first().map(|first| first.0)
    }

    /// The workspaces of the place of a workspace: every workspace that a chain of links of one
    /// node reaches from it, itself among them.
    fn joined(&self, workspace: WorkspaceId) -> BTreeSet<WorkspaceId> {
        let mut joined = BTreeSet::from([workspace]);
        let mut next = vec![workspace];
        while let Some(at) = next.pop() {
            let records = self.records.get(&at).into_iter().flat_map(BTreeMap::values);
            for record in records {
                for link in links(&record.recorded) {
                    let others = self.linked.get(&(record.node, link)).into_iter().flatten();
                    for other in others {
                        if joined.insert(*other) {
                            next.push(*other);
                        }
                    }
                }
            }
        }
        joined
    }

    /// The place of these workspaces, shown by the workspace of the earliest start of a session
    /// among them, or by the least of them where no session started in one, and by the first
    /// record of that workspace by what it says: `None` where none holds a record.
    fn shown(&self, joined: &BTreeSet<WorkspaceId>) -> Option<Place> {
        let mut records: Vec<&Record> = joined
            .iter()
            .filter_map(|workspace| self.records.get(workspace))
            .flat_map(BTreeMap::values)
            .collect();
        records.sort_by_cached_key(|record| {
            let workspace = record.recorded.workspace;
            let first = self.first(workspace);
            let says =
                |folder: &Option<Folder>| folder.as_ref().map(|folder| folder.as_str().to_owned());
            let recorded = &record.recorded;
            (
                (first.is_none(), first, workspace),
                [
                    says(&recorded.resolved),
                    says(&recorded.source),
                    says(&recorded.checkout),
                    says(&recorded.repository),
                ],
                // Only between two records of one workspace that say the same.
                (record.node, record.said),
            )
        });
        let first = records.first()?;
        let checked_out = records
            .iter()
            .find(|record| record.recorded.checkout.is_some());
        let recorded = &first.recorded;
        let folder = recorded.resolved.as_ref().unwrap_or(&recorded.folder);
        let spelling = Spelling::of(recorded.system, folder);
        Some(Place {
            node: first.node,
            key: spelling.key().to_owned(),
            folder: spelling.folder().unwrap_or_else(|_| folder.clone()),
            resolved: recorded.resolved.is_some(),
            workspace: recorded.workspace,
            checkout: checked_out.and_then(|record| record.recorded.checkout.clone()),
            repository: checked_out.and_then(|record| record.recorded.repository.clone()),
        })
    }
}

/// What joins a record to the others of its node: its key, and its source on a Linux node.
fn links(recorded: &Recorded) -> Vec<Link> {
    let folder = recorded.resolved.as_ref().unwrap_or(&recorded.folder);
    let key = Link::Key(Spelling::of(recorded.system, folder).key().to_owned());
    let source = recorded
        .source
        .as_ref()
        .filter(|_| recorded.system == System::Linux)
        .map(|source| Link::Source(source.as_str().to_owned()));
    [Some(key), source].into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::strategy::config;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// A time of the tests: a second after their start.
    fn time(second: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + second * 1000).expect("a time")
    }

    /// A node of the tests.
    fn node(number: u8) -> NodeId {
        NodeId::new(time(0), [number; RANDOM_BYTES])
    }

    /// Spellings of the folders of the tests on each system: several of one folder, and one of
    /// another folder, with the folders of a Linux node that only a source joins.
    fn spellings(system: System) -> Vec<&'static str> {
        match system {
            System::Windows => vec![
                r"C:\src\shop",
                r"c:\SRC\Shop\",
                "/c/src/shop",
                r"\\localhost\c$\src\shop",
                r"D:\src\shop",
            ],
            System::MacOs => vec![
                "/var/shop",
                "/private/var/shop",
                "/Private/VAR/Shop/",
                "/Users/dev/shop",
            ],
            System::Linux => vec![
                "/home/dev/src/shop",
                "/home/dev/src//shop/",
                "/home/dev/bound/shop",
                "/srv/shop",
            ],
        }
    }

    /// The sources of the mounts of a Linux node: the folder of two bind mounts, and another.
    const SOURCES: [&str; 2] = ["259:3 /dev/src/shop", "259:3 /srv/shop"];

    /// What one record of the tests says, before its node and its event are drawn.
    #[derive(Clone, Debug)]
    struct Drawn {
        node: u8,
        folder: &'static str,
        resolved: Option<&'static str>,
        source: Option<&'static str>,
        checkout: Option<&'static str>,
        second: i64,
    }

    /// A record of one of two nodes, of the system of that node: a folder, what it resolved to,
    /// its source where it is of Linux and resolved, at times a checkout, at one of a few times so
    /// that two records share a time.
    fn drawn(systems: [System; 2]) -> impl Strategy<Value = Drawn> {
        (0..2_u8).prop_flat_map(move |node| {
            let system = systems[usize::from(node)];
            let folder = select(spellings(system));
            let resolved = proptest::option::of(select(spellings(system)));
            let source = proptest::option::of(select(SOURCES.to_vec()));
            let checkout = proptest::option::of(select(spellings(system)));
            (folder, resolved, source, checkout, 0..4_i64).prop_map(
                move |(folder, resolved, source, checkout, second)| Drawn {
                    node,
                    folder,
                    source: source.filter(|_| system == System::Linux && resolved.is_some()),
                    resolved,
                    checkout,
                    second,
                },
            )
        })
    }

    /// The records of the drawn ones, of these systems, each with an event of its own.
    fn records(systems: [System; 2], drawn: &[Drawn]) -> Vec<Record> {
        (0_u8..)
            .zip(drawn)
            .map(|(number, drawn)| {
                let system = systems[usize::from(drawn.node)];
                let node = node(drawn.node);
                let folder = Folder::new(drawn.folder).expect("a folder");
                let some =
                    |text: Option<&str>| text.map(|text| Folder::new(text).expect("a folder"));
                Record {
                    said: (time(drawn.second), Uuid::from_bytes([number; 16])),
                    node,
                    recorded: Recorded {
                        workspace: folder.workspace(node),
                        system,
                        resolved: some(drawn.resolved),
                        source: some(drawn.source),
                        checkout: some(drawn.checkout),
                        repository: some(drawn.checkout.map(|_| "/repository")),
                        folder,
                    },
                }
            })
            .collect()
    }

    /// A start of a session of the tests: the record whose workspace it names, its second and the
    /// session.
    type Start = (usize, i64, u8);

    /// The session of a start of the tests.
    fn session(number: u8) -> SessionId {
        SessionId::new(time(0), [number; RANDOM_BYTES])
    }

    /// What the places take: a record, or the start of a session at the workspace of a record.
    #[derive(Clone, Debug)]
    enum Input {
        Record(Record),
        Start(WorkspaceId, Timestamp, SessionId),
    }

    /// The records and the starts as inputs, the records first.
    fn inputs(records: &[Record], starts: &[Start]) -> Vec<Input> {
        let started = starts.iter().map(|(at, second, number)| {
            let workspace = records[*at % records.len()].recorded.workspace;
            Input::Start(workspace, time(*second), session(*number))
        });
        records
            .iter()
            .cloned()
            .map(Input::Record)
            .chain(started)
            .collect()
    }

    /// The places of the inputs, taken in this order.
    fn places_of(inputs: &[Input]) -> Places {
        let mut places = Places::default();
        for input in inputs {
            match input {
                Input::Record(record) => places.take(record.clone()),
                Input::Start(workspace, at, session) => {
                    // One event for each start of the case.
                    let of = [
                        &workspace.to_string(),
                        &at.to_string(),
                        &session.to_string(),
                    ]
                    .map(String::as_str)
                    .concat();
                    let id = of.bytes().fold(7_u128, |id, byte| {
                        id.wrapping_mul(0x0100_0193).wrapping_add(byte.into())
                    });
                    places.start(*workspace, *at, *session, Uuid::from_u128(id));
                }
            }
        }
        places
    }

    /// The workspaces that are one place, as the rules say it and read slowly: each workspace
    /// starts as a group of its own, and each pair of records of one node with one key or one
    /// Linux source joins the groups of their workspaces, until no pair joins two groups more.
    fn groups(records: &[Record]) -> Vec<BTreeSet<WorkspaceId>> {
        let key = |record: &Record| {
            let recorded = &record.recorded;
            let folder = recorded.resolved.as_ref().unwrap_or(&recorded.folder);
            Spelling::of(recorded.system, folder).key().to_owned()
        };
        let workspaces: BTreeSet<WorkspaceId> = records
            .iter()
            .map(|record| record.recorded.workspace)
            .collect();
        let mut groups: Vec<BTreeSet<WorkspaceId>> = workspaces
            .into_iter()
            .map(|workspace| BTreeSet::from([workspace]))
            .collect();
        loop {
            let mut merged = false;
            for one in records {
                for other in records {
                    let one_source = one.recorded.system == System::Linux
                        && one.recorded.source.is_some()
                        && one.recorded.source == other.recorded.source;
                    let joins = one.node == other.node && (key(one) == key(other) || one_source);
                    let at = |workspace| groups.iter().position(|group| group.contains(&workspace));
                    let (Some(a), Some(b)) =
                        (at(one.recorded.workspace), at(other.recorded.workspace))
                    else {
                        continue;
                    };
                    if joins && a != b {
                        let taken = groups.remove(a.max(b));
                        groups[a.min(b)].extend(taken);
                        merged = true;
                    }
                }
            }
            if !merged {
                return groups;
            }
        }
    }

    /// The systems of two nodes, records of them, starts of sessions at their workspaces, of which
    /// some share a time, and an order to take the records and the starts in.
    fn case() -> impl Strategy<Value = ([System; 2], Vec<Drawn>, Vec<Start>, Vec<usize>)> {
        proptest::array::uniform2(hive_core::strategy::system()).prop_flat_map(|systems| {
            let starts = proptest::collection::vec((0..12_usize, 0..3_i64, 0..6_u8), 0..6);
            (proptest::collection::vec(drawn(systems), 1..12), starts).prop_flat_map(
                move |(drawn, starts)| {
                    let order: Vec<usize> = (0..drawn.len() + starts.len()).collect();
                    (
                        Just(systems),
                        Just(drawn),
                        Just(starts),
                        Just(order).prop_shuffle(),
                    )
                },
            )
        })
    }

    /// What a record says, in the order in which the records of one workspace stand.
    fn says(record: &Record) -> [Option<&str>; 4] {
        let recorded = &record.recorded;
        [
            &recorded.resolved,
            &recorded.source,
            &recorded.checkout,
            &recorded.repository,
        ]
        .map(|folder| folder.as_ref().map(Folder::as_str))
    }

    proptest! {
        #![proptest_config(config())]

        /// Records of one node with one key or one source are one place, and a chain of them is,
        /// whatever order the records and the starts came in. A place is shown by the workspace of
        /// its earliest start of a session, by time and then session, or by its least workspace
        /// where no session started in it, never by the time of a record; that workspace's record
        /// is the first by what it says, and the checkout is that of the first record that says
        /// one, the records standing by their workspaces in that order.
        #[test]
        fn records_of_one_key_or_one_source_are_one_place_in_any_order(
            (systems, drawn, starts, order) in case()
        ) {
            let records = records(systems, &drawn);
            let given = inputs(&records, &starts);
            let places = places_of(&given);
            let shuffled: Vec<Input> = order.iter().map(|at| given[*at].clone()).collect();
            prop_assert_eq!(
                &places_of(&shuffled),
                &places,
                "the places depend on the set of records and starts alone: Places::take in crates/hive-store/src/projections/tree/places.rs"
            );
            let mut retimed = records.clone();
            for (record, later) in retimed.iter_mut().zip(0_i64..) {
                record.said.0 = time(100 - later);
            }
            let retimed = places_of(&inputs(&retimed, &starts));
            for record in &records {
                let workspace = record.recorded.workspace;
                prop_assert_eq!(
                    retimed.place(workspace),
                    places.place(workspace),
                    "the time of a record decides nothing: Places::shown in crates/hive-store/src/projections/tree/places.rs"
                );
            }
            let first_start = |workspace: WorkspaceId| {
                given
                    .iter()
                    .filter_map(|input| match input {
                        Input::Start(at, time, session) if *at == workspace => Some((*time, *session)),
                        _ => None,
                    })
                    .min()
            };
            for group in groups(&records) {
                let mut held: Vec<&Record> = records
                    .iter()
                    .filter(|record| group.contains(&record.recorded.workspace))
                    .collect();
                held.sort_by_key(|record| {
                    let workspace = record.recorded.workspace;
                    let first = first_start(workspace);
                    ((first.is_none(), first, workspace), says(record))
                });
                let first = &held[0].recorded;
                let checked_out = held.iter().find(|record| record.recorded.checkout.is_some());
                let folder = first.resolved.as_ref().unwrap_or(&first.folder);
                let spelling = Spelling::of(first.system, folder);
                let place = Place {
                    node: held[0].node,
                    key: spelling.key().to_owned(),
                    folder: spelling.folder().expect("each folder of the tests spells as a folder"),
                    resolved: first.resolved.is_some(),
                    workspace: first.workspace,
                    checkout: checked_out.and_then(|record| record.recorded.checkout.clone()),
                    repository: checked_out.and_then(|record| record.recorded.repository.clone()),
                };
                for workspace in &group {
                    prop_assert_eq!(
                        places.place(*workspace),
                        Some(place.clone()),
                        "each workspace of a chain of one key or one source of one node is in the place of the chain, shown by the workspace of its earliest session or its least workspace: Places::place in crates/hive-store/src/projections/tree/places.rs"
                    );
                }
                prop_assert_eq!(
                    places.workspaces(&place),
                    group.iter().copied().collect::<Vec<_>>(),
                    "the workspaces of a place are those of its chain, in the order of their ids"
                );
            }
            let unknown = WorkspaceId::new(time(9), [0xee; RANDOM_BYTES]);
            prop_assert_eq!(places.place(unknown), None, "a workspace that no record names has no place");
        }
    }
}
