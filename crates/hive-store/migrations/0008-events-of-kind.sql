-- The index of the events by their kind. A read of some kinds (`Reader::of_kinds`) finds the changes
-- of their events in it, and with a kind given they stand in it in the order of their changes: an
-- entry of an index ends with the row id, which is the change, so the index does not name it a second
-- time. An event whose row holds no kind has an entry too, since a read of a kind judges it by its
-- text. Without the index a read of the few events of a kind went through the rows of the whole log.
CREATE INDEX events_of_kind ON events (kind);
