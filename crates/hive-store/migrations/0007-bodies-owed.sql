-- The bodies whose files a put wrote and did not sync, as of a job that asks only that what it
-- wrote be written. The row of such a body and its mark here are written in one transaction, and
-- the mark goes in a later one, once the file and its name are synced. The opening after an unclean
-- stop holds the bodies of the marks that it finds to their hash, and no other: a loss of power may
-- have taken the file of one of them, or a part of it.
CREATE TABLE bodies_owed (
    reference TEXT PRIMARY KEY
) STRICT, WITHOUT ROWID;
