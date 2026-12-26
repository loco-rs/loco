# Storedproc corpus app (D2000)
Tables `authors`, `posts`, `categories`, and views over them: `published_posts` (keyed), `author_stats` (aggregate, no key). PostgreSQL adds the schema `reports` with a view `reports.author_totals` and a materialized view `reports.popular_posts`; on SQLite those steps answer `null` on both sides. Models over views are `#[model(view)]`: read-only by type. Steps S01..S12 follow CONVENTIONS.

| step | covers |
|---|---|
| S01, S02 | a view read like a table; where/order/limit/count/exists/sum |
| S03, S04 | `find` on a keyed view and the miss (`not_found`); an aggregate view with no key |
| S05 | a view follows its base tables (insert, then delete) Cov: S.rows.empty |
| S06 | a materialized view is stale until `REFRESH MATERIALIZED VIEW` (PG) Cov: S.schema.drift |
| S07 | `table_name = "reports.author_totals"`, a schema-qualified view (PG) Cov: C.pg.schema |
| S08 | a query over a subquery: `Post.from(Post.where(..), :posts)` is `from_query` |
| S09, S10 | a common table expression joined to the model; a recursive one (subtree with depths) |
| S11, S12 | a view joined to a table; the columns a view model knows |

Not mirrored: Rails writes through a view model until the database refuses (`create` on a view fails at run time); a Loco view model has no `new`/`change`/`delete`, so the write does not compile (documented in basics §4.1). A SQL function result as a model source (`from("generate_series(..)")`) is PostgreSQL text SQL; the typed form is `from_query` over a select.
