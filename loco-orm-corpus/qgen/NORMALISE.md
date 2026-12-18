# Cross-dialect normalisation (closed list)

The cross-dialect oracle compares Loco on SQLite with Loco on PostgreSQL over identical rows.
Only these native differences are normalised; any other difference is a finding.

| Rule | Difference | Treatment |
|---|---|---|
| N1 | NULL ordering: first on SQLite, last on PostgreSQL | order on a nullable column: compare as a set; not compared when paged |
| N2 | text collation: binary on SQLite, locale-based on PostgreSQL | order on a text column: compare as a set; not compared when paged |
| N3 | LIKE: ASCII case-insensitive on SQLite, case-sensitive on PostgreSQL; backslash escapes only on PostgreSQL | not compared when a pattern has a letter or a backslash |

## Write sequences

- N4: ids of created rows are engine-dependent (postgres sequences never roll back, sqlite reuses the max id).
  `norm_dump` ranks ids above the seeded counts as `n<rank>`; key-column filters never name an id above the seeded rows
  (`qseq.clamp`); the cross-dialect oracle skips sequences with a rollback, or a create after a delete on the same table.
- N5: an empty filter write (`{"and": []}`) is passed as `.all_rows()`; loco-orm refuses it otherwise, by design.
