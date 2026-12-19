## D417a — star-vs-columns equivalences for `associations__join_model__test_has_many` (L29)

Protected file: `loco-orm-conformance/manifest/sql-equivalences.d/in.toml` (own commit).

Porting the `exists-probe-alias` row: Rails' `assert_includes relation, record` on an unloaded relation
sends the two fixture reads (`SELECT "authors".* ..`, `SELECT "categories".* ..`) and then the
`SELECT 1 AS "one" .. LIMIT` probe. The probe already matches exactly (loco-orm `Query::contains`).
The two fixture reads differ only in `.*` vs the explicit column list, so 4 entries (sqlite and postgres,
two statements each) use the closed reason `star-vs-columns`. No new reason is introduced.
