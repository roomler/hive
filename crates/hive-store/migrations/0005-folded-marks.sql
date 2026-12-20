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
-- The tables are made again under their names with the number in place of the mark, the rows
-- are copied over but the keys of the events, and the indexes of migrations 0002 to 0004 are made
-- again over them, each as it was.

CREATE TABLE folded_marks (
    number INTEGER PRIMARY KEY,
    mark BLOB NOT NULL UNIQUE CHECK (length(mark) = 32)
) STRICT;

INSERT INTO folded_marks (mark) SELECT DISTINCT mark FROM folded_groups ORDER BY mark;

ALTER TABLE folded_rows RENAME TO folded_rows_before;
ALTER TABLE folded_groups RENAME TO folded_groups_before;

-- Each folded group under the number of its mark: the run that names it, and the position of the
-- fold, its change and its check. An event of the group at a later change brings it back.
CREATE TABLE folded_groups (
    mark INTEGER NOT NULL REFERENCES folded_marks (number),
    "group" BLOB NOT NULL CHECK (length("group") = 16),
    change INTEGER NOT NULL CHECK (change > 0),
    "check" INTEGER NOT NULL,
    PRIMARY KEY (mark, "group")
) STRICT, WITHOUT ROWID;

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
    data TEXT,
    PRIMARY KEY (mark, family, key, "group"),
    FOREIGN KEY (mark, "group") REFERENCES folded_groups (mark, "group")
) STRICT, WITHOUT ROWID;

INSERT INTO folded_groups (mark, "group", change, "check")
SELECT m.number, g."group", g.change, g."check"
FROM folded_groups_before g JOIN folded_marks m ON m.mark = g.mark;

INSERT INTO folded_rows (mark, family, key, "group", at, id, project, run, agent, session, node,
    name, ended, data)
SELECT m.number, r.family, r.key, r."group", r.at, r.id, r.project, r.run, r.agent, r.session,
    r.node, r.name, r.ended, r.data
FROM folded_rows_before r JOIN folded_marks m ON m.mark = r.mark
WHERE NOT (r.family = 'key' AND substr(r.key, 1, 6) = 'event/');

DROP TABLE folded_rows_before;
DROP TABLE folded_groups_before;

-- The indexes of migrations 0002, 0003 and 0004, each as it was, over the number of the mark.
CREATE UNIQUE INDEX folded_answers ON folded_rows (mark, family, key) WHERE family <> 'key';
CREATE INDEX folded_groups_by_group ON folded_groups ("group");
CREATE INDEX folded_rows_in_order ON folded_rows (mark, family, at, id);
CREATE INDEX folded_rows_of_group ON folded_rows ("group");
CREATE INDEX folded_keys ON folded_rows (key) WHERE family = 'key';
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
