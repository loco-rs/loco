# ID-MAP: provisional spec ids to taxonomy ids

Source of truth: `loco-orm-corpus/maturity/taxonomy.toml` (S = `[[S]].id`, C and E = keys of `[C.values]` / `[E.values]`, prefixed). One old id may expand to several taxonomy ids. Counts are occurrences in that app's SPEC.md before conversion. Checked by `check_format.py`.

## C and E (same in every app)

| old | taxonomy |
|---|---|
| C.txn | C.tx |
| C.savepoint_1 | C.savepoint.d1 |
| C.savepoint_2 | C.savepoint.d2 |
| C.savepoint_5 | C.savepoint.d5 |
| C.concurrent_2 | C.conc.2 |
| C.concurrent_8 | C.conc.8 |
| C.concurrent_32 | C.conc.32 |
| E.drop_before | E.conn.drop_before_stmt |
| E.drop_mid_stmt | E.conn.drop_mid_stmt |
| E.drop_mid_result | E.conn.drop_mid_result |
| E.drop_mid_txn | E.conn.drop_mid_tx |
| E.drop_commit | E.conn.drop_during_commit |
| E.serialization | E.serialization_failure |
| E.sqlite_busy | E.sqlite.busy |
| E.unique_race | E.race.unique |
| E.fk_race | E.race.fk |
| E.pool_exhausted | E.pool.exhausted |
| E.server_restart | E.server.restart |
| E.migration_interrupted | E.migration.interrupted |
| C.pool, C.replica, C.stmt_timeout, C.cancel, C.pool_size_1, E.none, E.deadlock, E.lock_timeout | unchanged (already in taxonomy) |

## S, per app

### saas

| old | taxonomy | uses | note |
|---|---|---|---|
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 7 |  |
| S.ident | S.ident.reserved | 4 |  |
| S.key_kinds | S.key.composite2 | 4 |  |
| S.empty | S.rows.empty | 4 |  |
| S.ties | S.sort.ties | 7 |  |
| S.json | S.json.null, S.json.structure | 5 |  |
| S.single | S.rows.single | 2 |  |
| S.null_heavy | S.null.heavy | 3 |  |
| S.string_edge | S.str.empty_ws, S.str.quoting, S.str.like_meta, S.str.limit, S.str.large_1mb | 3 |  |
| S.int_bounds | S.int.bounds, S.int.overflow | 3 |  |
| S.decimal | S.dec.precision | 4 |  |
| S.time | S.time.dst, S.time.range, S.time.precision | 3 |  |
| S.in_list | S.in.empty, S.in.single, S.in.over_bind_limit | 3 |  |
| S.large | S.rows.large_1e5, S.rows.large_1e6 | 5 |  |
| S.float | S.float.special | 1 |  |
| S.blob | S.blob.edge | 1 |  |
| S.deep_tree | S.tree.self_ref_50 | 1 |  |
| S.wide | S.wide.120cols | 1 |  |

### commerce

| old | taxonomy | uses | note |
|---|---|---|---|
| S.single | S.rows.single | 2 |  |
| S.null_heavy | S.null.heavy | 2 |  |
| S.ties | S.sort.ties | 4 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 3 |  |
| S.string_edge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 2 |  |
| S.int_bounds | S.int.bounds, S.int.overflow | 2 |  |
| S.decimal | S.dec.precision | 8 |  |
| S.time | S.time.dst, S.time.precision | 2 |  |
| S.json | S.json.null, S.json.structure | 2 |  |
| S.in_list | S.in.empty, S.in.single, S.in.over_bind_limit | 3 |  |
| S.key_kinds | S.key.composite2, S.key.string | 3 |  |
| S.large | S.rows.large_1e5 | 3 |  |
| S.empty | S.rows.empty | 3 |  |
| S.float | S.float.special | 1 |  |
| S.blob | S.blob.edge | 1 |  |
| S.ident | S.ident.reserved | 1 |  |
| S.deep_tree | S.tree.self_ref_50 | 1 |  |
| S.wide | S.wide.120cols | 1 |  |

### cms

| old | taxonomy | uses | note |
|---|---|---|---|
| S.deep_tree | S.tree.self_ref_50 | 5 |  |
| S.large | S.rows.large_1e5, S.str.large_1mb | 5 | Includes S.str.large_1mb; the 64 KiB TEXT boundary has no taxonomy id. |
| S.ties | S.sort.ties | 3 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 4 |  |
| S.string_edge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 3 |  |
| S.null_heavy | S.null.heavy | 2 |  |
| S.json | S.json.null, S.json.structure | 4 |  |
| S.blob | S.blob.edge | 5 |  |
| S.int_bounds | S.int.bounds | 4 |  |
| S.time | S.time.dst, S.time.precision | 3 |  |
| S.single | S.rows.single | 2 |  |
| S.empty | S.rows.empty | 4 |  |
| S.decimal | S.dec.precision | 1 |  |
| S.float | S.float.special | 1 |  |
| S.in_list | S.in.empty, S.in.single, S.in.over_bind_limit | 1 |  |
| S.ident | S.ident.reserved | 1 |  |
| S.key_kinds | S.key.composite2 | 1 |  |
| S.wide | S.wide.120cols | 1 |  |

### social

| old | taxonomy | uses | note |
|---|---|---|---|
| S.ties | S.sort.ties | 4 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 3 |  |
| S.string_edge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 3 |  |
| S.null_heavy | S.null.heavy | 2 |  |
| S.in_list | S.in.empty, S.in.single, S.in.over_bind_limit | 3 |  |
| S.key_kinds | S.key.composite2 | 2 |  |
| S.large | S.rows.large_1e6 | 2 |  |
| S.deep_tree | S.tree.self_ref_50 | 3 | PARTIAL: spec depth 200 exceeds S.tree.self_ref_50 (ceiling 50). |
| S.single | S.rows.single | 2 |  |
| S.time | S.time.precision | 2 |  |
| S.empty | S.rows.empty | 3 |  |
| S.decimal | S.dec.precision | 1 |  |
| S.float | S.float.special | 1 |  |
| S.blob | S.blob.edge | 1 |  |
| S.json | S.json.null, S.json.structure | 1 |  |
| S.int_bounds | S.int.bounds | 1 |  |
| S.ident | S.ident.reserved | 1 |  |
| S.wide | S.wide.120cols | 1 |  |

### analytics

| old | taxonomy | uses | note |
|---|---|---|---|
| S.wide | (none) | 5 | NO MATCH: 30 columns; taxonomy only has S.wide.120cols. Spec text reads `no-taxonomy-id:wide-30col`. |
| S.ident | S.ident.reserved | 3 |  |
| S.null_heavy | S.null.heavy | 2 |  |
| S.ties | S.sort.ties | 3 |  |
| S.time | S.time.dst, S.time.range, S.time.precision | 3 |  |
| S.float | S.float.special | 5 |  |
| S.int_bounds | S.int.bounds, S.int.overflow | 5 |  |
| S.decimal | S.dec.precision | 2 |  |
| S.json | S.json.structure | 3 |  |
| S.unicode | S.uni.normalization, S.uni.astral | 3 |  |
| S.string_edge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 3 |  |
| S.in_list | S.in.empty, S.in.single, S.in.over_bind_limit | 4 |  |
| S.large | S.rows.large_1e6 | 5 | PARTIAL: spec scale 10^7 is beyond the taxonomy row shapes. |
| S.single | S.rows.single | 3 |  |
| S.empty | S.rows.empty | 4 |  |
| S.key_kinds | S.key.composite2 | 1 |  |
| S.blob | S.blob.edge | 1 |  |
| S.deep_tree | S.tree.self_ref_50 | 1 |  |

### jobs

| old | taxonomy | uses | note |
|---|---|---|---|
| S.empty | S.rows.empty | 2 |  |
| S.single | S.rows.single | 2 |  |
| S.nullheavy | S.null.heavy | 2 |  |
| S.ties | S.sort.ties | 2 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 2 |  |
| S.stredge | S.str.empty_ws, S.str.quoting, S.str.like_meta, S.str.large_1mb | 2 |  |
| S.intbound | S.int.bounds | 2 |  |
| S.json | S.json.null, S.json.structure | 2 |  |
| S.inlist | S.in.empty, S.in.single, S.in.over_bind_limit | 2 |  |
| S.key.int | S.key.integer | 2 |  |
| S.large | S.rows.large_1e6 | 2 |  |
| S.selfref50 | S.tree.self_ref_50 | 2 |  |
| S.time | S.time.precision | 2 |  |

### legacy

| old | taxonomy | uses | note |
|---|---|---|---|
| S.ident | S.ident.reserved, S.ident.odd | 2 |  |
| S.key.string | S.key.string | 2 |  |
| S.key.comp2 | S.key.composite2 | 2 |  |
| S.key.comp3 | S.key.composite3 | 2 |  |
| S.wide | S.wide.120cols | 2 |  |
| S.nullheavy | S.null.heavy | 2 |  |
| S.ties | S.sort.ties | 2 |  |
| S.unicode | S.uni.normalization, S.uni.astral | 2 |  |
| S.stredge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 2 |  |
| S.decimal | S.dec.precision | 2 |  |
| S.float | S.float.special | 3 |  |
| S.time | S.time.range | 2 |  |
| S.intbound | S.int.bounds | 2 |  |
| S.empty | S.rows.empty | 2 |  |
| S.deeptree | S.tree.eager_depth | 2 | PARTIAL: depth 6 mapped to S.tree.eager_depth. |
| S.large | S.rows.large_1e6 | 2 |  |

### ledger

| old | taxonomy | uses | note |
|---|---|---|---|
| S.decimal | S.dec.precision | 2 |  |
| S.key.string | S.key.string | 2 |  |
| S.key.comp2 | S.key.composite2 | 2 |  |
| S.key.comp3 | S.key.composite3 | 2 |  |
| S.ties | S.sort.ties | 2 |  |
| S.nullheavy | S.null.heavy | 2 |  |
| S.unicode | S.uni.astral, S.uni.bidi_invisible | 2 |  |
| S.empty | S.rows.empty | 2 |  |
| S.single | S.rows.single | 2 |  |
| S.time | S.time.range | 2 |  |
| S.large | S.rows.large_1e6 | 2 |  |
| S.deeptree | S.tree.eager_depth | 2 | PARTIAL: depth 4 mapped to S.tree.eager_depth. |

### booking

| old | taxonomy | uses | note |
|---|---|---|---|
| S.time | S.time.dst, S.time.range, S.time.offset | 15 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 3 |  |
| S.stredge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 3 |  |
| S.nullheavy | S.null.heavy | 3 |  |
| S.ties | S.sort.ties | 3 |  |
| S.key.comp2 | S.key.composite2 | 7 |  |
| S.decimal | S.dec.precision | 2 |  |
| S.empty | S.rows.empty | 3 |  |
| S.large | S.rows.large_1e6 | 3 |  |

### messaging

| old | taxonomy | uses | note |
|---|---|---|---|
| S.key.uuid | S.key.uuid | 6 |  |
| S.ties | S.sort.ties | 6 |  |
| S.key.comp2 | S.key.composite2 | 2 |  |
| S.unicode | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | 5 |  |
| S.stredge | S.str.empty_ws, S.str.quoting, S.str.like_meta | 3 |  |
| S.nullheavy | S.null.heavy | 3 |  |
| S.json | S.json.structure | 3 |  |
| S.blob | S.blob.edge | 3 |  |
| S.inlist | S.in.empty | 2 |  |
| S.intbound | S.int.bounds | 2 |  |
| S.large | S.rows.large_1e6 | 4 |  |
| S.selfref50 | S.tree.self_ref_50 | 1 | PARTIAL: spec marks it n/a; id kept as declaration only. |
| S.empty | S.rows.empty | 1 |  |
| S.time | S.time.dst, S.time.range, S.time.precision, S.time.offset | 1 |  |

## Spec ids with no (or only a partial) taxonomy match

- analytics S.wide (30 columns): no match.
- social S.deep_tree (depth 200): exceeds the S.tree.self_ref_50 ceiling.
- legacy S.deeptree (depth 6), ledger S.deeptree (depth 4): mapped to S.tree.eager_depth, partial.
- analytics S.large (10^7 rows): beyond the taxonomy row shapes.
- cms 64 KiB TEXT boundary: no taxonomy id.
- messaging S.selfref50: spec says n/a.
- D31 (MySQL dropped): analytics.35 lost its `E.deadlock` tag, since the deadlock was MySQL-only. Taxonomy ids that only MySQL steps used are not checked here.
