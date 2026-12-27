# Corpus app: habtmx2 (XJ, D2901)

Cov: reads through the named join table, the scoped association, the other side; `<<` twice adds two join rows; `delete` removes every join row of the pair (writer 3 holds work 3 twice); `collection_singular_ids=` with a repeated id, then replace, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| X01 | reads through the named join table, the scoped association, the other side Cov: S.rel.fanout |
| X02 | `<<` twice adds two join rows Cov: S.dup.values |
| X03 | `delete` removes every join row of the pair (writer 3 holds work 3 twice) Cov: S.dup.values |
| X04 | `collection_singular_ids=` with a repeated id, then replace Cov: S.dup.values, S.in.empty |
| X05 | clear, and the join table afterwards Cov: S.rows.empty |
| X06 | push onto the scoped association: the unpublished work is linked, the scope hides it Cov: S.soft.deleted_mix |
| X07 | create through the association adds the join row |
| X08 | destroying a writer or a work takes their join rows |
| X09 | joins and grouping over the named table Cov: S.dup.values, S.rel.fanout |
