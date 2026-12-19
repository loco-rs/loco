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

## Status when stopped

- Nothing is written on the docs site yet.
- A test app is at `/home/user/scratch-e22/blog`. It is outside the repo and will be gone with the container. Recreate it as the task brief says. The model, migration and test drafts are copied in `e22-app/`. The models compile and migrate. `tests/models/docs_examples.rs` (one test per planned section) has never been compiled.
- Gotchas found:
  - In an app, `Query` from `loco_rs::prelude` is axum's extractor. A `#[scope]` fn must take and return `ModelQuery<Post>`, not `Query<Post>` as the guide shows.
  - A model with a `#[polymorphic(..)]` field can't keep the generated `#[derive(serde::Deserialize)]`: the generated `Attachable` enum doesn't implement Deserialize. This may be a library gap.
  - `generate migration AddXToPosts status:string!` and `lock_version:int!` write NOT NULL columns with no default, so the migration needs `.default(..)` added by hand. `comments_count:int!` gets `.default(0)` automatically.
  - `t.morph("attachable")` has no generator field type, so it is added to the migration by hand.
  - loco-rs maps loco-orm errors to HTTP statuses: Validation and Aborted give 422, Stale and UniqueViolation give 409, NotFound gives 404 (`src/controller/mod.rs` `orm_error_response`).
- The sidebar is listed by hand in `website/astro.config.*` (around line 97). Add new how-to slugs there.
- Guide links on the site are backticked repo paths, such as `loco-orm/docs/guide/associations-loading.md`, not URLs.
