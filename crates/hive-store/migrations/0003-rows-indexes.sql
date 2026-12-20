-- The indexes of the filters of the lists over the folded rows. A list reads a family of a mark in
-- the order of its list, after a place (`folded_rows_in_order`); a list narrowed by a column reads
-- the rows of the family that hold its value, in that order, through the index of that column, so
-- that no read walks every row of a family to find the few that it keeps. Each index leads with the
-- mark and the family and ends with the place, `at` and `id`, so that a page of one value is read
-- in the order of its list after its place and stops at its limit. A row that is a key alone, and
-- a row of a family that does not name the column, holds NULL there, and no filter takes a NULL:
-- each index holds the rows that name a value, so that the keys of the events, the most of the
-- rows, add nothing to it. A filter on a set of projects reads the page of each project through
-- its index and merges them (`src/sqlite/folded.rs`).
--
-- A list narrowed by several columns reads through one index. Where a run, an agent or a session
-- is given, the statement writes every other column of the filter as a term that no index takes
-- (`+node`), so that SQLite reads the index of the most selective of them. Every other choice
-- between two of these indexes is left to SQLite, which, with no statistics of the rows, holds
-- them alike and takes the one made last: they are made here from the least selective column to
-- the most, node, project, name, end, run, agent and session, so that a tie goes to the index
-- that reads the fewest rows.

-- The rows of one node.
CREATE INDEX folded_rows_by_node ON folded_rows (mark, family, node, at, id)
    WHERE node IS NOT NULL;
-- The rows of one project, of one of a set of projects.
CREATE INDEX folded_rows_by_project ON folded_rows (mark, family, project, at, id)
    WHERE project IS NOT NULL;
-- The rows of one name.
CREATE INDEX folded_rows_by_name ON folded_rows (mark, family, name, at, id)
    WHERE name IS NOT NULL;
-- The rows that ended at a time or after it, which are read in that range and then put in the
-- order of the list: the range holds the rows that the filter keeps and no other.
CREATE INDEX folded_rows_by_end ON folded_rows (mark, family, ended, at, id)
    WHERE ended IS NOT NULL;
-- The rows of one run.
CREATE INDEX folded_rows_by_run ON folded_rows (mark, family, run, at, id)
    WHERE run IS NOT NULL;
-- The rows of one agent.
CREATE INDEX folded_rows_by_agent ON folded_rows (mark, family, agent, at, id)
    WHERE agent IS NOT NULL;
-- The rows of one session.
CREATE INDEX folded_rows_by_session ON folded_rows (mark, family, session, at, id)
    WHERE session IS NOT NULL;
