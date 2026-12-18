//! The daemon that the smoke in the pseudo-terminal and the budgets read: the program `hive daemon`
//! of this build, started by the kit as a person starts it (`hive_testkit::runner::server::Daemon`),
//! over a home whose store already holds a golden log.
//!
//! The kit's daemon starts on a home of its own that it makes. Before it starts the program, it
//! hands the folder of that home to the test ([`Daemon::start_with`]), which writes the ids of the
//! home and appends every line of the log to its store, in the order of the log and in one batch,
//! as the test of the views of the daemon fills its homes (`tests/daemon/examples.rs`). The store
//! closes before the daemon opens it, and the daemon then answers the views of its own projections
//! over the log.
//!
//! The ids of the home name a node of its own ([`NODE`]), which no golden log names: the
//! installation of the home ([`node_of`]) names that node, where the mock server of the kit names
//! the node of the log's installation. A test that asks the node tells the daemon from the mock.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::Command;
use std::time::Duration as Wait;

use hive::cli::client::read_answer;
use hive::daemon::ids::write_ids;
use hive_api::contract::views::Installation;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{NodeId, ProjectId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_store::contract::Writer as _;
use hive_store::ingest::Home as Ids;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::server::{Daemon, Server};

/// The node of the ids of a home that a test fills: no node of a golden log.
pub(crate) fn node() -> NodeId {
    NodeId::new(Timestamp::MIN, [0x5a; RANDOM_BYTES])
}

/// The daemon of this build over a home whose store holds the golden log of the folder `log`,
/// once it serves, within `wait`.
pub(crate) fn daemon(log: &Path, wait: Wait) -> Daemon {
    let log = GoldenLog::read(log)
        .unwrap_or_else(|why| panic!("the golden log of {} reads: {why}", log.display()));
    Daemon::start_with(wait, |home| {
        fill(home, &log);
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("hive daemon serves the home of the test: {why}"))
}

/// Writes the ids of `home`, whose node is [`node`] and whose person is that of the installation of
/// `log`, and appends every line of `log` to its store in one batch. The store closes before the
/// daemon opens it.
fn fill(home: &Path, log: &GoldenLog) {
    let ids = Ids {
        node: node(),
        person: log.views.installation.person,
        unfiled: ProjectId::new(Timestamp::MIN, [0x5b; RANDOM_BYTES]),
    };
    write_ids(home, &ids).unwrap_or_else(|why| panic!("the ids of the home are written: {why}"));
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(11)).expect("seeded entropy draws");
    let mut store = SqliteStore::open(
        home,
        made,
        &Roots::of_this_process(),
        hive::cli::db::pause(),
    )
    .unwrap_or_else(|why| panic!("the store of the home opens: {why}"))
    .store;
    let appended = store
        .append(log.texts.clone())
        .unwrap_or_else(|why| panic!("the store takes the lines of the log: {why}"));
    assert_eq!(
        appended.len(),
        log.texts.len(),
        "the store says what became of each line of the log"
    );
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
}

/// The node that the installation of the server of `home` names: `GET /v1/installation`, with the
/// token of the server, each step of the socket within `wait`.
pub(crate) fn node_of(server: &dyn Server, wait: Wait) -> NodeId {
    let address = server.address();
    let mut stream = TcpStream::connect(address)
        .unwrap_or_else(|why| panic!("no connection to the server of the test: {why}"));
    stream.set_read_timeout(Some(wait)).expect("a timeout");
    stream.set_write_timeout(Some(wait)).expect("a timeout");
    let request = format!(
        "GET /v1/installation HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        server.token()
    );
    stream
        .write_all(request.as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answered = read_answer(&answer).unwrap_or_else(|| {
        panic!(
            "the answer does not read: {}",
            String::from_utf8_lossy(&answer)
        )
    });
    assert_eq!(
        answered.status,
        200,
        "GET /v1/installation: {}",
        String::from_utf8_lossy(&answered.body)
    );
    let installation: Installation = serde_json::from_slice(&answered.body)
        .unwrap_or_else(|why| panic!("the installation is JSON: {why}"));
    installation.node
}
