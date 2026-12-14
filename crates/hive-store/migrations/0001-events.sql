-- The first schema of the store: the events, the changes, the names of runs, the record of each
-- difference, the bodies and the roll-ups. A migration only goes forward: a later file adds to
-- this one and never changes it. The opening of the store runs each migration that a file lacks,
-- in one transaction, and sets `PRAGMA user_version` to the number of the last
-- (`src/sqlite/schema.rs`).

-- The store: one row. Its id, the number of its last change, and the counts of `Counts` that no
-- table holds row by row. `clean` is 1 where the last writer stopped cleanly, and the opening
-- checks the file where it is 0.
CREATE TABLE store (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    id BLOB NOT NULL CHECK (length(id) = 16),
    last INTEGER NOT NULL DEFAULT 0,
    held INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    -- The mark of the kinds that the build which read the held events last reads: the SHA-256 of
    -- their names and versions. An opening whose mark is another reads every held event again,
    -- and `unread` counts the events that it cannot read. NULL until the first opening ends.
    kinds BLOB CHECK (kinds IS NULL OR length(kinds) = 32),
    replaced INTEGER NOT NULL DEFAULT 0,
    kept_out INTEGER NOT NULL DEFAULT 0,
    refused INTEGER NOT NULL DEFAULT 0,
    contested INTEGER NOT NULL DEFAULT 0,
    clean INTEGER NOT NULL DEFAULT 0 CHECK (clean IN (0, 1))
) STRICT;

-- Every change and its check, kept for good: the change of a replaced event and of an event that
-- a roll-up removed among them, so that a position of either is still judged
-- (`Stale::Diverged`).
CREATE TABLE changes (
    change INTEGER PRIMARY KEY,
    "check" INTEGER NOT NULL
) STRICT;

-- The event each id holds, at the change that it took, with what its text states of its envelope
-- as `Stated::of` reads it. `first` is the first change at which the id held an event, which a
-- read compares with its cursor (`Stored::again`). `text` is the text that came, byte for byte.
CREATE TABLE events (
    change INTEGER PRIMARY KEY REFERENCES changes (change),
    id BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
    first INTEGER NOT NULL CHECK (first <= change),
    at INTEGER,
    kind TEXT,
    version INTEGER,
    source TEXT,
    node BLOB,
    run BLOB,
    agent BLOB,
    session BLOB,
    turn BLOB,
    unread INTEGER NOT NULL CHECK (unread IN (0, 1)),
    text TEXT NOT NULL
) STRICT;

CREATE INDEX events_of_run ON events (run, change) WHERE run IS NOT NULL;
CREATE INDEX events_of_session ON events (session, change) WHERE session IS NOT NULL;
-- The events whose id held an earlier change: the candidates of a notice that an id left a scope.
CREATE INDEX events_again ON events (change) WHERE first < change;

-- What each change of an id that is no longer its last stated of its run and its session, for the
-- notice that an id left a scope (`Entry::Left`).
CREATE TABLE moved (
    id BLOB NOT NULL,
    change INTEGER NOT NULL,
    run BLOB,
    session BLOB,
    PRIMARY KEY (id, change)
) STRICT, WITHOUT ROWID;

-- The record of a difference between the events of one id, kept for every id whose texts
-- differed, whatever a roll-up removes. `parts` holds one bit for each part of `Part`: kind 1,
-- data 2, tree 4, node 8, actor 16, text 32.
CREATE TABLE differences (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    count INTEGER NOT NULL,
    parts INTEGER NOT NULL,
    first TEXT NOT NULL
) STRICT;

-- The names of runs, each held for good by the run that first held it.
CREATE TABLE names (
    project BLOB NOT NULL CHECK (length(project) = 16),
    name TEXT NOT NULL,
    run BLOB NOT NULL CHECK (length(run) = 16),
    PRIMARY KEY (project, name)
) STRICT, WITHOUT ROWID;

-- Each reference that the store made for a body that passed, and whether the body was removed
-- since (`BlobError::Removed`). The body is a file under `blobs/` beside the database.
CREATE TABLE bodies (
    reference TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1))
) STRICT, WITHOUT ROWID;

-- Each roll-up: the change of its summary, and the least first change of the ids whose events it
-- removed (`events.first`). Its span runs from `least` to `at`, `at` left out. A read gives a
-- position of a change inside a span with a check derived from the change's own and the check of
-- the summary of the latest roll-up whose span holds the change. A read after a position of such a
-- change with its own check, or with a check derived from an earlier roll-up, is `Stale::Pruned`.
CREATE TABLE pruned (
    at INTEGER PRIMARY KEY REFERENCES changes (change),
    least INTEGER NOT NULL CHECK (least < at)
) STRICT;

-- The latest roll-up over the changes from `least` on: of the roll-ups that no later roll-up
-- covers from the start of its span, each start with the change of its summary. Their starts and
-- their summaries rise together, and the latest roll-up whose span holds a change is the row with
-- the greatest `least` at or before the change, where its `at` comes after the change. A roll-up
-- removes the rows from its own `least` on, which its span covers, and adds its own, so the lookup
-- of a read takes one row by its key, however many roll-ups the store made.
CREATE TABLE latest (
    least INTEGER PRIMARY KEY,
    at INTEGER NOT NULL REFERENCES pruned (at),
    CHECK (least < at)
) STRICT;

-- Each id whose event a roll-up removed, with the change of the summary that stands for it. A
-- later text of the id is kept out and counted, as a repeat is (`Appended::Kept`), so that the
-- store never holds the id again beside its summary.
CREATE TABLE removed (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    at INTEGER NOT NULL REFERENCES pruned (at)
) STRICT, WITHOUT ROWID;
