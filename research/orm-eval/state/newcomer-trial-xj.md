# Newcomer trial XJ (D1842): a Rails developer builds a bug tracker from the guide alone

App: `loco-orm-corpus/apps/trial_xj` (projects, issues, comments, labels as habtm, assignees, state machine,
search, pagination, soft delete, two counter caches, a second migration that renames, widens and re-defaults
columns over seeded rows). 13 steps (T01..T13) mirrored in `ruby/run.rb`. `corpus_diff.py trial_xj`: 0 differences
on SQLite and on PG (`--pg`). Sources used: `loco-orm/docs/guide/*.md` and rustdoc (`cargo doc`). Tests and `src`
were not read for API; I did copy `main.rs` / `gen.rs` / `steps.rs` skeletons of `apps/library` (harness
contract, CONVENTIONS §13), and peeked at its `schema.rs` header once (saw `t.foreign_key(..)`, `t.check(..)`).

Times are my own estimate of what each item cost a newcomer, in minutes.

## Result in one paragraph

The guide is good enough to build the whole app: the first compile of 4 models and 2 migrations needed 3 edits;
the 13 steps compiled with 2 edits (one of them a rustc lifetime issue of mine). The real finds came from the
Ruby mirror, not the compiler: one Loco defect (soft delete deleted habtm join rows, so `restore` lost the labels),
one undocumented behaviour (bulk soft `delete_all` moves no counter cache), and about a dozen doc errors.

## Friction log

| # | Where | What happened | Class | Cost | Status |
|---|---|---|---|---|---|
| 1 | basics §2.2 | The `#[soft_delete]` bullet is printed three times, one copy says "(planned, deferred: soft-delete)" while querying §115 says it is built | wrong doc | 3 | fixed |
| 2 | basics §5.4 | "`delete` borrows the record" then two paragraphs later "`delete` consumes the value: a deleted `Book` cannot be used afterwards". Signature is `&self` | wrong doc | 4 | fixed |
| 3 | associations §2.6 | "The workaround has one advantage" refers to nothing (a `through` model is not a workaround) | stale text | 1 | fixed |
| 4 | basics §2.2 | Counter cache: text shows the bare flag on `has_many`; I wrote it on `belongs_to` too. Error: ``counter_cache` takes a name: write `counter_cache = name``. Clear message, but the guide never says the child side needs the name, and §2.7 lists the field in the struct while §2.2 says it is added for you | doc gap | 6 | fixed (basics §2.2) |
| 5 | basics §4 | A column called `key`: ``field `key` collides with a model verb; rename the field and keep the column with `#[column(name = "key")]` `` Excellent message, the guide had warned; still bit me because a Rails app calls it `key` | expected | 3 | none needed |
| 6 | macro | I guessed `#[model(timestamps = none)]`. Error lists the allowed options but NOT `timestamps`, `record_timestamps`, `validate`, `implicit_order`, which the macro accepts and basics §2.2 documents | wrong error text | 5 | fixed (message + 2 `.stderr`) |
| 7 | cascade | After one bad `#[model]`, every model that names it errors with ``E0425 cannot find type `Issue` in this scope`` at the `#[has_many(..)]` line, which sends you to the wrong place | confusing error | 4 | listed (R3) |
| 8 | basics §3, §17 | Nothing says how `#[db_enum(text)] InProgress` is stored. Only querying.md line ~13146 (STI) says `snake_case`. The migration `CHECK` list has to match | doc gap | 8 | fixed (basics §2.2) |
| 9 | basics §6, §12 | `ValidationErrors` is named but is neither in the prelude nor at the crate root: ``error[E0433]: cannot find `ValidationErrors` in `loco_orm` `` / ``use of undeclared type`` . It lives at `loco_orm::error::ValidationErrors`, found with `cargo doc` | doc gap + missing re-export | 8 | doc fixed, re-export listed (R2) |
| 10 | querying §49, §63, §115 | Examples start with `# let dev: Dev = any();` and a 40-name hidden `use loco_orm::{Graph, Clause, ..}` line. A reader copying the visible lines cannot tell which imports or which value is needed | doc style | 10 | listed (R4) |
| 11 | querying §14 | The eager-loading example is printed twice, identical | doc | 1 | listed |
| 12 | many | Examples cite `tests/*.rs` and decision ids (`D95`, `SO, D215`) in prose; a newcomer is told not to open tests | doc style | n/a | listed (R5) |
| 13 | §115 | "`delete_all` does the same in bulk" but a bulk soft delete moves no counter cache (`projects.issues_count` 7, live rows 6). Rails' `delete_all` does not either, but the guide says counters follow `delete`/`restore` | doc gap | 12 | fixed (§115) |
| 14 | §115 / write.rs | **Loco defect.** Soft `delete` of an issue deleted its `issues_labels` join rows, so `restore` returned a record with no labels, and a join over habtm counted 4 where Rails counts 5. Rails: a soft delete is an `UPDATE`, the habtm `destroy` callback never runs. Only the corpus diff showed it (no compiler hint) | defect | 25 | fixed, test `xj_trial.rs` |
| 15 | corpus | Copying the SQLite file with `cp` after `setup` loses the `-wal`: "no such table: projects". CONVENTIONS says so; the ORM guide does not | gotcha | 3 | listed |
| 16 | rustc | `let f = \|db: &Db\| async move { .. db .. }` fails with "lifetime may not live long enough". Rust, not Loco; a helper `async fn` is the answer | Rust | 4 | none |
| 17 | tooling | The guide is a doctest (`--features guide`); a plain `cargo test --doc` lists 25 tests and none of it | tooling | 3 | listed |
| 18 | guess | Rails names I tried that do not exist: `find_or_create_by(cond, db)` (it takes two arguments), `pluck`, `take`, `where_not`, `not_eq`, `destroy_all` on the model, `find_each(db, \|\|)`. All have a mapping in querying §1's table, which I skipped by starting at §2. | my miss | 6 | none |

Things that worked first time and are worth saying: `with(..)` preloads (no N+1, typed accessors), `paginate`
(page 0 and past-the-end behave like kaminari), `ilike`, `group_by(..).select((col, count()))`, `assoc(..).push/delete/replace/set_ids/clear`
on a habtm, `Project::counters([id]).add(..)` / `.reset(..)`, `update_all` + `.no_touch()`, the second migration's `rename_column`
and `change(..).from(..)` over seeded rows on SQLite (table rebuild) and PG, and every constraint error label
(`UniqueViolation`, `ForeignKeyViolation`, `Validation`, `NotFound`).

## Rails has it, Loco does not (or not the same)

- `with_count` / `includes(..).size` without a query: documented "Not built" (querying §14); the counter cache is the answer.
- Rails enum generates `issue.open?`, `Issue.in_progress`: not generated by design (§17). I wrote a 5-line `may_become` instead of an AASM-like DSL.
- `has_and_belongs_to_many` `<<` on an unsaved record: no unsaved state, so no.
- A state machine helper has no home in the guide (Rails has none either; AASM is a gem). §517 shows the pattern.

## Ranked list of what is left (not cheap)

1. **R1** bulk soft `delete_all` / `restore_all` could offer `.counted()` that moves the counter cache once per owner (Rails parity is "no", usability says "yes"). Needs a design call.
2. **R2** re-export `ValidationErrors` (and `ErrorKind`) at the crate root / prelude: the guide names it 20 times. One line in `lib.rs`; shared file, left for the coordinator.
3. **R3** one bad `#[model]` should still emit its struct so later models do not report E0425 noise (macro change, trybuild blessing for 1.98).
4. **R4** replace the hidden 40-name `use` line and `any()` in querying §49/§63/§115 with the three names each snippet needs.
5. **R5** strip `tests/*.rs` and `Dxxx` ids from prose, or move them to a "Provenance" footnote.
6. **R6** a "start here" page: Rails method -> Loco method for the 40 methods a first app uses (querying §1 has the table, but basics does not link it).
7. **R7** the `SQLite -wal` copy gotcha belongs in the testing/fixtures guide.

## Addendum (D1890, normalizes app)
| # | Where | What happened | Class | Cost | Status |
|---|---|---|---|---|---|
| 19 | macro | A nullable column with `normalize = f` where `f: fn(String) -> String` fails with ``error[E0308]: mismatched types expected `String`, found `Option<_>` `` pointing at the `#[model]` line, not at the field or at `f`. The guide says only "a nullable column's `f` may return `None`" (it must) | confusing error | 6 | listed |
