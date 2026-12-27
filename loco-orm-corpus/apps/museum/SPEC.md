# Museum corpus app (KPI 17 round 2, D1042)
Galleries, artworks (STI by a `kind` column, status enum, optimistic lock, touch and counter cache to the
gallery), loans, polymorphic notes (on galleries and artworks). Steps M01..M10: polymorphic belongs_to /
has_many as, STI, enums, optimistic locking, scopes with arguments, batches (find_each, find_in_batches,
in_batches), touch, dependent destroy chains.
