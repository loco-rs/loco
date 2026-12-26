# KPI 9 trial 12 (MG): multi-model tasks, newcomer12_01..12

4 fresh guide-only Sonnet solvers, 3 tasks each, >=3 models and >=3 assertions per task.

First compile and pass, repo unmodified: 4/12 (33%): 01, 03, 04, 05. Target (85%) NOT met.
After one repair per failing file: 12/12.

Failure classes
- E (07, 08, 09): child struct without the `belongs_to` fk field (macro error "needs a field"); creates used `.recipe(id)`, the relation name, not `recipe_id`.
- F (10, 11, 12): `Model::find_by(..).await?.required()?`; `required` existed only on `Result<Option<_>>`.
- G (07, 08, 09): `t.timestamps()` in the migration but no `created_at`/`updated_at` fields: NOT NULL violation at run time.
- H (11): counter_cache column without `#[column(default)]`.
- I (02, 06, 08, 12): invented names: `ProductNew`, `id.get()` in a sort key, `Query::<M>::sum(col, db)`, `Ticket::with_deleted()`, `Error::UnfilteredWrite` as a unit variant, `Draft::get(..).trim()` (it is an Option).

Fixes (D1970)
- F: `Required` is implemented for `Option<M>` too.
- E: create shape of a lone-fk `belongs_to` also has the relation-named setter; the missing-field error names the field to add.
- E/G/H: basics 2.2 says the struct lists fk, timestamp and counter columns.
- I: left to the compiler messages; not API gaps.

Repairs: 02 (`widget` macro, then separate upsert), 06 (`id.to_string()` key), 07/08/09 (fk and timestamp fields, `.query().sum`), 10 (`.await.required()`), 11 (`#[column(default)]`), 12 (`.unwrap_or_default()`, `query().with_deleted()`).
