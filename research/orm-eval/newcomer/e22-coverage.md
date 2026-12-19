# e22: docs-site coverage of loco-orm guide features (work in progress)

Docs pages are under `website/src/content/docs/docs/`. Guide sections are in `loco-orm/docs/guide/`.
"missing" means no docs-site page has an example of the feature or links to the guide section for it.

| Feature (guide section) | Docs-site page today | Plan |
|---|---|---|
| belongs_to / has_many / has_one (associations.md §2.1-2.3, basics §9) | add-model §1 declares belongs_to only, with no reads | new how-to `model-associations.md` |
| has_many through (associations.md §2.4) | link only (add-model §4) | example in `model-associations.md` |
| many-to-many / habtm (associations.md §2.6) | add-model §4 | done |
| eager loading / includes (associations-loading.md §14) | link only (add-model §4) | example in `model-associations.md` |
| counter caches (associations.md §2.7, associations-loading §44) | link only | example in `model-associations.md` |
| dependent (associations.md §3.3, §8) | missing | example in `model-associations.md` |
| polymorphic (associations.md §4.1) | missing | example in `model-associations.md` |
| STI / delegated types (associations.md §5-6, models-and-types §53, §128) | missing | link from `model-associations.md` |
| composite keys (associations.md §4.2, models-and-types §89) | missing | link |
| scopes, default scope (querying.md §15, §50) | missing | section in query-data.md |
| batches: find_each / find_in_batches / in_batches (querying.md §2.2, §65) | missing | section in query-data.md |
| validations (basics.md §6, §18; callbacks-and-validations.md) | validate-requests.md covers request DTOs; model `#[validate]` only appears in add-model's snippet | new how-to `model-validations-callbacks.md` |
| callbacks (basics.md §7, §19) | missing | same page |
| enums (models-and-types.md §17, §93) | missing | add-model new section "Store an enum column" |
| transactions (basics.md §10, connections-and-schema §116) | missing | new how-to `transactions-locking.md` |
| locking, optimistic and pessimistic (querying.md §12) | missing | same page |
| fixtures, label-based (fixtures.md) | model-tests.md / seed-data.md cover Loco's `src/fixtures` seed only | section in model-tests.md |
| multiple databases / replicas (basics.md §14, connections §308, §482) | multi-database.md (MultiDb initializer) | add a link to basics §14 plus a replica note |
| migrations (migrations.md) | reference/schema-dsl.md, which links the guide | done |
| querying in general (querying.md) | query-data.md and reference/query-pagination.md, which links the guide | done |
| pagination (basics §17) | paginate.md | done |
| encryption (encryption.md) | missing | link (niche) |
| store / serialized / JSON (models-and-types §143, §534; basics §15) | missing | link |
| soft delete (writes.md §115) | missing | link |
| upsert, find_or_create, dirty tracking, nested attributes (writes.md) | missing | link |
| PostgreSQL types (pg-types.md) | missing | link |
| connections, schema, query log (connections-and-schema.md) | missing | link |
| UUID keys (basics §16) | reference/generators mentions uuid columns | link |

## Final state

Every row above is now covered. Pages: new `model-associations`, `model-validations-callbacks`, `transactions-locking`; new sections in `add-model` (§5 enums), `query-data` (§6 scopes, §7 batches), `model-tests` (§4 label fixtures), `multi-database` (replicas, shards, migrations, links to `basics.md` §14). The niche features (encryption, STI/delegated types, composite keys, JSON stores, soft delete, upsert, nested attributes, PostgreSQL types, connections/schema, UUID keys) are linked from `model-associations` §7 and `query-data`'s Next list, as guide paths. The sidebar lists the three new pages. `skills/loco/recipes/model-and-migration.md` and its template copy have a new "Relations, enums and locks" section (`diff -r` clean).

Every code example runs in `e22-app/tests_models_docs_examples.rs.txt` (12 tests, 42 pass in the app).

## Library issues found (for the coordinator)

1. `#[polymorphic(..)]` generates an enum (`Attachable`) with no `Deserialize`, so a model with one cannot keep the generated `#[derive(serde::Deserialize)]`.
2. `Db::transaction_with` requires `Er: AsDbError`, so a closure cannot return `loco_rs::Error` (it works with `orm::Result`); `Db::transaction` does accept `loco_rs::Error`.
3. `generate migration AddXToPosts status:string!` / `lock_version:int!` write `NOT NULL` with no default (a table with rows fails to migrate); `comments_count:int!` gets `.default(0)`.
4. `t.morph(..)` has no generator field type.
5. Inside `#[model]` attributes, a relation target must be imported with `use` (a `super::x::Y` path in the attribute fails to resolve from the macro's inner module); the guide's `Query<Post>` in `#[scope]` examples must be `ModelQuery<Post>` in an app.
6. `ConnectOptions::replica_url` has no `config/*.yaml` key, so a replica needs a hand-built `Db`.
