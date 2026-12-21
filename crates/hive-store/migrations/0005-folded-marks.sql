-- The folded rows name their mark by a number. Each mark stands once in `folded_marks`, and a
-- group and a row hold the number of their mark in place of its 32 bytes, so that the key of
-- every row and every index of the rows, each of which leads with the mark, is smaller by some
-- 30 bytes: the writer that hooks share writes a folded group into fewer pages.
--
-- The rows hold no key of an event any more. A group was found by the key of each of its events
-- only so that an event that comes again elsewhere found the group that held it. The log keeps
-- the run and the session that each earlier change of an id stated (`moved`, migration 0001),
-- and the fold finds the group by them (`Reader::earlier`), through the keys of its runs and
-- sessions that its rows hold. The keys of the events were the most of the rows.
--
-- The rows stand in a table with row ids, and their key is a unique index of its own. A table
-- `WITHOUT ROWID` keeps each row in the tree of its key, where SQLite keeps no more than about a
-- kilobyte of a row on a page of 4 KiB and moves the rest onto a page of its own: the answers of a
-- folded group, a tree of some 2 KB among them, took a page of overflow each, and the rows of a
-- group took twice to three times the bytes of their data. In a table with row ids a page holds a
-- row whole up to some 4 KB, and each index holds the row id of a row in place of its key. The
-- index of the rows of a group so names the mark after the group itself, where the key of the
-- table gave it before, so that the removal of the rows of a group under a mark, and the check of
-- the foreign key of the rows, still find them by the group and the mark (migration 0004).
--
-- The keys that find a group stand in a table of their own, `folded_keys`, by the key, the mark
-- and the group, and the row of a group lists its keys. As rows of `folded_rows` they were more
-- than a third of the rows, each with an entry in the key of the table, the index of the order,
-- the index of the rows of a group and the index of the keys, for a text and an id.
--
-- The data of the rows of a group stands once for the group, in `folded_data`, as one stream of
-- the data of its rows in turn, and each row names where its data starts in the stream and how many
-- bytes it takes. The form of the stream says how it was written: 0, the data as it is, as this
-- migration copies the rows that it finds, and as the store keeps the data of a group of more than
-- 8 MiB; 1, the stream deflated in the wrapper of zlib (RFC 1950), whose Adler-32 checksum the read
-- checks, as the store writes a group. A row alone deflates to about half, as most of its bytes are
-- ids; the rows of a group repeat each other's ids and views, and their stream deflates to about a
-- fifth.
--
-- With the keys apart, a row of an answer is one of its family and key under its mark, which the
-- key of the table says, and the index of the answers of migration 0003 goes.
--
-- The tables are made again under their names with the number in place of the mark, the groups,
-- the keys, the rows and their data are copied over but the keys of the events, and the indexes of
-- migrations 0002 to 0004 are made again over them, each as it was but those of the keys and the
-- answers.

CREATE TABLE folded_marks (
    number INTEGER PRIMARY KEY,
    mark BLOB NOT NULL UNIQUE CHECK (length(mark) = 32)
) STRICT;

INSERT INTO folded_marks (mark) SELECT DISTINCT mark FROM folded_groups ORDER BY mark;

ALTER TABLE folded_rows RENAME TO folded_rows_before;
ALTER TABLE folded_groups RENAME TO folded_groups_before;
DROP INDEX folded_keys;

-- Each folded group under the number of its mark: the run that names it, the position of the
-- fold, its change and its check, and its keys, a JSON array of their texts in order. An event of
-- the group at a later change brings it back.
CREATE TABLE folded_groups (
    mark INTEGER NOT NULL REFERENCES folded_marks (number),
    "group" BLOB NOT NULL CHECK (length("group") = 16),
    change INTEGER NOT NULL CHECK (change > 0),
    "check" INTEGER NOT NULL,
    keys TEXT NOT NULL,
    PRIMARY KEY (mark, "group")
) STRICT, WITHOUT ROWID;

-- Each key that finds a group under a mark. It names no foreign key: SQLite would check one at
-- each removal of a group through an index by the group, which the keys need nowhere else. The
-- store removes the keys of a group by the list of its row, with the row.
CREATE TABLE folded_keys (
    key TEXT NOT NULL,
    mark INTEGER NOT NULL,
    "group" BLOB NOT NULL,
    PRIMARY KEY (key, mark, "group")
) STRICT, WITHOUT ROWID;

-- The stream of the data of the rows of a group, in the form that it names (above), and the bytes
-- of the data that it holds once inflated.
CREATE TABLE folded_data (
    mark INTEGER NOT NULL,
    "group" BLOB NOT NULL,
    form INTEGER NOT NULL CHECK (form IN (0, 1)),
    size INTEGER NOT NULL CHECK (size >= 0),
    data BLOB NOT NULL,
    PRIMARY KEY (mark, "group"),
    FOREIGN KEY (mark, "group") REFERENCES folded_groups (mark, "group")
) STRICT;

-- The rows of a folded group under the number of its mark, as migration 0002 says of them.
CREATE TABLE folded_rows (
    mark INTEGER NOT NULL,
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
    data_start INTEGER CHECK (data_start IS NULL OR data_start >= 0),
    data_length INTEGER CHECK ((data_start IS NULL) = (data_length IS NULL) AND
        (data_length IS NULL OR data_length >= 0)),
    UNIQUE (mark, family, key),
    FOREIGN KEY (mark, "group") REFERENCES folded_groups (mark, "group")
) STRICT;

INSERT INTO folded_groups (mark, "group", change, "check", keys)
SELECT m.number, g."group", g.change, g."check",
    (SELECT json_group_array(r.key ORDER BY r.key) FROM folded_rows_before r
     WHERE r.mark = g.mark AND r."group" = g."group" AND r.family = 'key'
         AND substr(r.key, 1, 6) <> 'event/')
FROM folded_groups_before g JOIN folded_marks m ON m.mark = g.mark;

INSERT INTO folded_keys (key, mark, "group")
SELECT r.key, m.number, r."group"
FROM folded_rows_before r JOIN folded_marks m ON m.mark = r.mark
WHERE r.family = 'key' AND substr(r.key, 1, 6) <> 'event/';

-- The data of the rows of a group stands in the order of their family and key, in the form 0, which
-- the migration deflates after this SQL but where it holds more than 8 MiB: the start of the data
-- of a row is the bytes of the data of the rows of its group before it.
INSERT INTO folded_rows (mark, family, key, "group", at, id, project, run, agent, session, node,
    name, ended, data_start, data_length)
SELECT m.number, r.family, r.key, r."group", r.at, r.id, r.project, r.run, r.agent, r.session,
    r.node, r.name, r.ended,
    CASE WHEN r.data IS NULL THEN NULL ELSE coalesce(sum(octet_length(r.data)) OVER (
        PARTITION BY r.mark, r."group" ORDER BY r.family, r.key
        ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) END,
    octet_length(r.data)
FROM folded_rows_before r JOIN folded_marks m ON m.mark = r.mark
WHERE r.family <> 'key';

INSERT INTO folded_data (mark, "group", form, size, data)
SELECT m.number, r."group", 0, sum(octet_length(r.data)),
    CAST(group_concat(r.data, '' ORDER BY r.family, r.key) AS BLOB)
FROM folded_rows_before r JOIN folded_marks m ON m.mark = r.mark
WHERE r.family <> 'key' AND r.data IS NOT NULL
GROUP BY m.number, r."group";

DROP TABLE folded_rows_before;
DROP TABLE folded_groups_before;

-- The indexes of migrations 0002, 0003 and 0004, each as it was, over the number of the mark, but
-- the index of the rows of a group, which names the mark itself, and the indexes of the keys and of
-- the answers, which the table of the keys and the key of the rows hold now (above).
CREATE INDEX folded_groups_by_group ON folded_groups ("group");
CREATE INDEX folded_rows_in_order ON folded_rows (mark, family, at, id);
CREATE INDEX folded_rows_of_group ON folded_rows ("group", mark);
CREATE INDEX folded_rows_by_node ON folded_rows (mark, family, node, at, id)
    WHERE node IS NOT NULL;
CREATE INDEX folded_rows_by_project ON folded_rows (mark, family, project, at, id)
    WHERE project IS NOT NULL;
CREATE INDEX folded_rows_by_name ON folded_rows (mark, family, name, at, id)
    WHERE name IS NOT NULL;
CREATE INDEX folded_rows_by_end ON folded_rows (mark, family, ended, at, id)
    WHERE ended IS NOT NULL;
CREATE INDEX folded_rows_by_run ON folded_rows (mark, family, run, at, id)
    WHERE run IS NOT NULL;
CREATE INDEX folded_rows_by_agent ON folded_rows (mark, family, agent, at, id)
    WHERE agent IS NOT NULL;
CREATE INDEX folded_rows_by_session ON folded_rows (mark, family, session, at, id)
    WHERE session IS NOT NULL;
