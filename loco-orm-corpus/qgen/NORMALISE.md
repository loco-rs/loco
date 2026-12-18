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
- N8 (known divergence, not normalised; owner CORE-2, delete when fixed): a grouped `distinct` sum or average. Rails sends `SUM(DISTINCT col)` / `AVG(DISTINCT col)` per group; `Query::group(..).sum/average` in loco-orm ignores `distinct()` (the plain `Query::sum/average` honour it). A failing `gagg` case with `distinct` and fn sum or avg is an xfail only if the same tree without `distinct` agrees between the sides (and, for a loco/AR mismatch, Loco answers the distinct tree exactly as it answers the plain one); `distinct` is then the whole difference. Anything else stays a finding.
- N7 (known divergence, not normalised; owner CORE-2, delete when fixed): SQLite timestamps compare as text. Rails writes a whole-second value as `2024-06-15 12:00:00` and loco-orm as `2024-06-15 12:00:00.000000`, so an equality or boundary filter written by one and read by the other can miss. A failing SQLite case that touches `published_at` is counted as an xfail in `result.json` (`known_divergences`) instead of a finding only if the same case passes when the AR side is rerun with the divergence normalised away (`QGEN_N7=1`: AR binds and stores loco-orm's format); any case that still fails is a finding; see `KNOWN_DIVERGENCES` in `qgen.py`. PostgreSQL is not affected.

## Joins and `has_many :through`

Nothing is normalised. `authors.comments` is a `has_many :through posts` (Loco `through = posts`,
Rails `has_many :through`); it is used in joins, left joins and preloads, never in sub-filters (no
foreign key to correlate on). Aggregates (`agg`, `gagg`) and grouped counts run over a join too: a
has_many join repeats the parent row once per child, and both sides must count and sum the repeats.
The `rowcount` role (group counts add up to the row count) carries the join.

## Enum columns

`posts.status` is a `#[db_enum]` on the Loco side (stored text, `CHECK` in both DDLs) and a string-backed
`enum :status` in ActiveRecord. Nothing is normalised: filters (`eq`, `ne`, `in`), creates, `update_all`,
ordering, `group` keys and aggregates by status are compared as they come. The generator draws only
declared values: Loco's typed API cannot name an undeclared one, while Rails would accept it in a `where`
(and match nothing), so that difference is outside what the two sides can be asked.

## Write sequences through associations

Nothing is normalised. Sequences add two step kinds: `destroy` (record-by-record delete, callbacks
and `dependent` relations included: Loco `destroy_all` against Rails `destroy_all`) and `assoc`
(for every row matching the filter, ordered by id, the size of a `has_many` or `has_many :through`
association read through the association itself: `related(..)` against `record.assoc.count`).
`authors -> posts -> comments` are `dependent = delete` in Loco and `dependent: :destroy` in Rails;
`delete` (`delete_all`) must not cascade on either side. `destroy` is treated like `delete` for the
cross-dialect id-reuse exclusion and joins the count-then-write identity.

## counter_cache

`authors.posts_count` is a Rails `counter_cache` on `posts.author_id`
(loco-orm: `has_many(.., counter_cache = posts_count)` plus
`belongs_to(.., counter_cache = posts_count)`). It is seeded consistent, never
supplied by `create` steps (both sides use the column default), and compared
through the table dump after every sequence. Steps that move it: `create` and
`destroy` on posts, and `reassign` (per-row `author_id` update, so the cache is
decremented on the old author and incremented on the new one). Nothing is
normalised: any difference in the cache value is a finding.

## has_one through

`comments.post_author` is `has_one :post_author, through: :post, source: :author` (loco-orm: `has_one(post_author: Author, through = post, source = author)`). It is joined (inner/left), preloaded (`includes`) and read after writes through `assoc`. A comment without a reachable author yields no id on both sides (loco-orm `Option`, Rails `nil`); nothing else is normalised.
