//! The list of `hive secrets`: one row for each handle of the node, within [`WIDTH`] columns. A
//! row is made of the record alone, which holds no value, so no row can show one.
//!
//! | Column | Shows |
//! |---|---|
//! | `HANDLE` | the handle |
//! | `BACKEND` | `system` for the store of the system, `file` for the encrypted file |
//! | `DELIVERY` | `environment`, `helper` or `brokered` |
//! | `SCOPE` | `every` where each list reaches every one; else the projects and nodes counted and the roles named, up to two |
//! | `GUARD` | `guarded` where the matcher finds the value, `unseen` where it holds no prints of it yet, and `unguarded` for a value too short to be found |

use hive_core::event::secret::{Delivery, Guard};
use hive_core::handle::{Backend, Reach, Scope};
use hive_vault::handles::Record;

use crate::cli::out::text::{Align, Column, Table, WIDTH, printable};

/// The columns of the list.
const COLUMNS: [Column; 5] = [
    Column {
        head: "HANDLE",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "BACKEND",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "DELIVERY",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "SCOPE",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "GUARD",
        align: Align::Left,
        shrinks: false,
    },
];

/// What the list says where the vault holds no handle.
pub const EMPTY: &str = "The vault of this node holds no handle.\n";

/// The list of `records`, in their order.
pub fn render(records: &[Record]) -> String {
    if records.is_empty() {
        return EMPTY.to_owned();
    }
    let mut table = Table::new(&COLUMNS);
    for record in records {
        table.row(vec![
            printable(record.handle.as_str()).into_owned(),
            backend(record.backend).to_owned(),
            delivery(record.delivery).to_owned(),
            scope(&record.scope),
            guard(record).to_owned(),
        ]);
    }
    table.render(WIDTH)
}

/// The word of a backend.
fn backend(backend: Backend) -> &'static str {
    match backend {
        Backend::System => "system",
        Backend::File => "file",
    }
}

/// The word of a delivery.
fn delivery(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::Environment => "environment",
        Delivery::Helper => "helper",
        Delivery::Brokered => "brokered",
    }
}

/// The word of the guard of a record.
fn guard(record: &Record) -> &'static str {
    match (record.guard, record.seen) {
        (Guard::TooShort, _) => "unguarded",
        (Guard::Guarded, false) => "unseen",
        (Guard::Guarded, true) => "guarded",
    }
}

/// A scope in a few words: `every`, or the lists that do not reach every one.
fn scope(scope: &Scope) -> String {
    let mut parts = Vec::new();
    if let Reach::Only { only } = &scope.projects {
        parts.push(counted(only.len(), "project"));
    }
    if let Reach::Only { only } = &scope.roles {
        parts.push(match only.as_slice() {
            [one] => printable(one.as_str()).into_owned(),
            [one, two] => format!("{},{}", printable(one.as_str()), printable(two.as_str())),
            more => counted(more.len(), "role"),
        });
    }
    if let Reach::Only { only } = &scope.nodes {
        parts.push(counted(only.len(), "node"));
    }
    if parts.is_empty() {
        "every".to_owned()
    } else {
        parts.join(", ")
    }
}

/// `count` of `what`: `1 node`, `2 nodes`.
fn counted(count: usize, what: &str) -> String {
    if count == 1 {
        format!("1 {what}")
    } else {
        format!("{count} {what}s")
    }
}
