-- The index of the rows of a group, keyed by the group alone. An entry of an index of a table
-- `WITHOUT ROWID` holds the primary key after its own columns, here the mark, the family and the
-- key, so the index still finds the rows of a group under a mark, and its entries are those of the
-- index on (mark, "group") of migration 0002 in another order.
--
-- At each delete of the row of a group, SQLite checks the foreign key of the rows through a plan of
-- its own, which no statement can name. Over a table `WITHOUT ROWID`, outside a `SELECT`, it counts
-- no other index as holding what it reads, and with no statistics it took the primary key from
-- `mark` alone over the index on (mark, "group"): the check walked every row of the mark, so the
-- removal of a group that comes back grew with every group folded. Past the columns of an index of
-- its own, SQLite takes an equality on a column of the primary key to find one row, so the check
-- and each removal of the rows of a group now read this index, by the group and the mark.
DROP INDEX folded_rows_of_group;
CREATE INDEX folded_rows_of_group ON folded_rows ("group");
