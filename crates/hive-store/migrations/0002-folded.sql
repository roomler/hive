-- The folded groups and their rows. A group of runs that ended past the hold folds: its answers are
-- written here as rows, and its state leaves the memory of the daemon. A late event that names it
-- brings it back from the log, and its rows are removed once it stands in memory again
-- (`src/log/fold.rs`). The rows are a projection that is dropped and rebuilt from the events, as
-- the other projections are: no row is a source of truth.
--
-- Each group and each row carries a mark: the SHA-256 of the build, the price table, the zone, the
-- version of each projection and the mark of the kinds that wrote it (`Mark`). Rows of another
-- mark are written again under the current one, apart, and the old ones are removed once the new
-- ones are whole, so a read names the mark it reads.

-- Each folded group under a mark: the run that names it, and the position of the fold, its change
-- and its check. An event of the group at a later change brings it back.
CREATE TABLE folded_groups (
    mark BLOB NOT NULL CHECK (length(mark) = 32),
    "group" BLOB NOT NULL CHECK (length("group") = 16),
    change INTEGER NOT NULL CHECK (change > 0),
    "check" INTEGER NOT NULL,
    PRIMARY KEY (mark, "group")
) STRICT, WITHOUT ROWID;

-- The rows of a folded group, by family: a family is one kind of answer, such as the runs of a
-- list, or the keys that find a group (`key`). The key of an answer is unique within its family
-- and mark, such as `run/<id>`. A key that finds a group, such as `harness/<harness>/<id>`, is held
-- once for each group that it finds under a mark: two sessions of two groups may state one harness
-- id. `at` and `id` are the place of the row in the order of its list, a time in milliseconds, the
-- largest integer for an item without one, then an id; a page starts after a place, so the place of
-- an answer is unique within its family. The columns after them are those that the filters of the
-- lists name. `data` is the answer as the API gives it, and NULL for a row that is a key alone.
CREATE TABLE folded_rows (
    mark BLOB NOT NULL,
    family TEXT NOT NULL,
    key TEXT NOT NULL,
    "group" BLOB NOT NULL,
    at INTEGER NOT NULL,
    id BLOB NOT NULL CHECK (length(id) = 16),
    project BLOB CHECK (project IS NULL OR length(project) = 16),
    run BLOB CHECK (run IS NULL OR length(run) = 16),
    agent BLOB CHECK (agent IS NULL OR length(agent) = 16),
    session BLOB CHECK (session IS NULL OR length(session) = 16),
    node BLOB CHECK (node IS NULL OR length(node) = 16),
    name TEXT,
    ended INTEGER,
    data TEXT,
    PRIMARY KEY (mark, family, key, "group"),
    FOREIGN KEY (mark, "group") REFERENCES folded_groups (mark, "group")
) STRICT, WITHOUT ROWID;

-- An answer is one row under its mark, whatever group holds it.
CREATE UNIQUE INDEX folded_answers ON folded_rows (mark, family, key) WHERE family <> 'key';
-- The marks under which a group is folded, which a bring-back and a removal look up by the group.
CREATE INDEX folded_groups_by_group ON folded_groups ("group");
-- A family in the order of its list, read after a place.
CREATE INDEX folded_rows_in_order ON folded_rows (mark, family, at, id);
-- The rows of a group, which a fold writes again and a bring-back removes.
CREATE INDEX folded_rows_of_group ON folded_rows (mark, "group");
-- The keys that find a group, under any mark: a group folded under an older mark is folded still.
CREATE INDEX folded_keys ON folded_rows (key) WHERE family = 'key';
