//! The ids that a home keeps across its starts: its node, its person and the project that it keeps
//! for work that no project declares, in the file [`IDS_FILE`].
//!
//! No event states them as the home's own, so the store does not keep them. The first start of a
//! home draws them and writes the file before it opens the store, and every later start reads them
//! from it ([`kept`]). So a restart keeps the node that the daemon writes into its events and that
//! the run tree names as the home, the person of the door and of `GET /v1/installation`, and the
//! project under which the ingest files a run of unfiled work.
//!
//! The file is written as `api.json` is, readable by its owner alone
//! (`home::write_own_file`), and read as every file of the home is read, where it is the user's
//! own. A file that is there and does not read ends the start with an error that names it: a start
//! that drew new ids in its place would give the home a second node, a second person and a second
//! project for unfiled work beside those of its log. A person who moves the file away starts the
//! home with new ids.

use std::io;
use std::path::Path;

use hive_core::clock::Draw;
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_store::ingest::Home;
use serde_json::{Value, json};

use super::home::{read_own, write_own_file};

/// The name of the file of the home that keeps its ids.
pub const IDS_FILE: &str = "ids.json";

/// The most bytes of [`IDS_FILE`] that a start reads: far over the three ids that it holds.
const IDS_MOST: usize = 4 * 1024;

/// The ids of the home: those of [`IDS_FILE`], or, where the home has no such file yet, three that
/// `made` draws, which it writes into the file before it gives them. The error of a file that does not read says
/// where it lies, for the person who starts the daemon.
pub fn kept(home: &Path, mut made: impl FnMut() -> io::Result<Draw>) -> io::Result<Home> {
    let kept = read_ids(home).map_err(|error| {
        let file = home.join(IDS_FILE);
        io::Error::new(
            error.kind(),
            format!("{error}. The file is {}", file.display()),
        )
    })?;
    if let Some(kept) = kept {
        return Ok(kept);
    }
    let ids = Home {
        node: made()?.id(NodeId::new),
        person: made()?.id(PersonId::new),
        unfiled: made()?.id(ProjectId::new),
    };
    write_ids(home, &ids)?;
    Ok(ids)
}

/// Reads [`IDS_FILE`] of a home: `None` where the home has none. A file that is not the user's own,
/// or that does not hold the three ids, is an error that names it, and never the path of the home: these words
/// are the reason of a closed sanitizer too (`GET /v1/installation`), and a path can hold the name of a person.
pub fn read_ids(home: &Path) -> io::Result<Option<Home>> {
    let file = home.join(IDS_FILE);
    let bytes = match read_own(&file, IDS_MOST) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("the ids of the home in its {IDS_FILE} do not read: {error}"),
            ));
        }
    };
    let value = serde_json::from_slice::<Value>(&bytes).ok();
    let text = |name: &str| {
        value
            .as_ref()
            .and_then(|value| value.get(name))
            .and_then(Value::as_str)
    };
    let node = text("node").and_then(|text| text.parse::<NodeId>().ok());
    let person = text("person").and_then(|text| text.parse::<PersonId>().ok());
    let unfiled = text("unfiled").and_then(|text| text.parse::<ProjectId>().ok());
    match (node, person, unfiled) {
        (Some(node), Some(person), Some(unfiled)) => Ok(Some(Home {
            node,
            person,
            unfiled,
        })),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the ids of the home in its {IDS_FILE} do not read: the file holds no node, person and project for unfiled work. Move it away to start the home with new ids"
            ),
        )),
    }
}

/// Writes [`IDS_FILE`] of a home, readable by its owner alone, as `api.json` is written.
pub fn write_ids(home: &Path, ids: &Home) -> io::Result<()> {
    let text = json!({
        "node": ids.node.to_string(),
        "person": ids.person.to_string(),
        "unfiled": ids.unfiled.to_string(),
    });
    let bytes = serde_json::to_vec(&text).map_err(io::Error::other)?;
    write_own_file(home, IDS_FILE, &bytes).map(|_| ())
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;

    /// The ids that the seed `seed` draws.
    fn drawn(seed: u64) -> impl FnMut() -> io::Result<Draw> {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(seed);
        move || draw(&clock, &entropy).map_err(io::Error::other)
    }

    #[test]
    fn the_first_start_draws_the_ids_of_the_home_and_every_later_start_reads_them() {
        let home = TestHome::new("ids").expect("a home of the test");
        let first = kept(home.folder(), drawn(7)).expect("the first start draws the ids");
        assert_eq!(
            read_ids(home.folder()).expect("the file reads"),
            Some(first),
            "the first start keeps what it drew"
        );
        let again = kept(home.folder(), drawn(8)).expect("a later start reads the ids");
        assert_eq!(
            again, first,
            "a later start reads the ids of the home, whatever it would draw"
        );
    }

    #[test]
    fn a_file_of_the_ids_that_does_not_read_ends_the_start_and_names_the_file() {
        let home = TestHome::new("ids-bad").expect("a home of the test");
        write_own_file(home.folder(), IDS_FILE, br#"{"node":"none"}"#).expect("a file");
        let error = kept(home.folder(), drawn(7))
            .expect_err("a file of the ids that does not read is no home without ids");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains(&home.folder().join(IDS_FILE).display().to_string()),
            "the error names the file: {error}"
        );
    }

    /// A file that cannot be read, as a folder in its place, and one that holds no ids say which file it is and not where the
    /// home lies.
    #[test]
    fn the_ids_that_do_not_read_say_no_path() {
        let broken = TestHome::new("ids-broken").expect("a home of the test");
        write_own_file(broken.folder(), IDS_FILE, b"{}").expect("a file");
        let closed = TestHome::new("ids-closed").expect("a home of the test");
        std::fs::create_dir(closed.folder().join(IDS_FILE)).expect("a folder");
        for home in [broken, closed] {
            let error = read_ids(home.folder())
                .expect_err("no ids read")
                .to_string();
            assert!(error.contains(IDS_FILE), "{error}");
            let name = home.folder().file_name().expect("the home has a name");
            assert!(!error.contains(&*name.to_string_lossy()), "{error}");
        }
    }
}
