-- The indexes of the folded rows by a run, an agent and a session name the id first, before the
-- mark and the family. The ids are drawn at random or derived, so each id has a place of its own in
-- an index, and with the family before it a group, whose rows of six or seven families name the one
-- run and the one session, wrote a page for each of its rows in each of these indexes. With the id
-- first they stand side by side on one page. Every read of them names the mark, the family and the
-- id, each as one value, so it finds the same rows in the same order as before.

DROP INDEX folded_rows_by_run;
DROP INDEX folded_rows_by_agent;
DROP INDEX folded_rows_by_session;

CREATE INDEX folded_rows_by_run ON folded_rows (run, mark, family, at, id)
    WHERE run IS NOT NULL;
CREATE INDEX folded_rows_by_agent ON folded_rows (agent, mark, family, at, id)
    WHERE agent IS NOT NULL;
CREATE INDEX folded_rows_by_session ON folded_rows (session, mark, family, at, id)
    WHERE session IS NOT NULL;
