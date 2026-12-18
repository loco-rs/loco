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

## Subquery and relation filters

`rel` nodes (`exists`, `missing`, `any`) on the `and` spine of a filter are joins in Loco and
Rails (`where.associated` / `where.missing`), so rows repeat per match; the AR side models the
same with a left join and a key test. Under `or`/`not` they are EXISTS subqueries. A one-operand
`or` is its operand in Loco, lift included, and the AR side follows. `insub` negation is only
generated over non-null key columns. The preload/join-count identity is skipped for lifted filters,
whose joins repeat the parent rows.
