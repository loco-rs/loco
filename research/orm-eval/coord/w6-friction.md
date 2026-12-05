# W6 friction log

One row per friction, appended by W6-A/B/C (see `w6-plan.md` §3.3). Input of API audit 2.
Severity H = needed `__private`, `raw`, a hand-written `impl`, or >3 lines for a one-line Rails idiom;
M = surprising name/argument order/import; L = papercut.

| # | app:file:line | wanted (Rails / Eloquent) | had to write | sev H/M/L | proposed ORM API |
|---|---|---|---|---|---|
| A1 | loco-rs:src/validation.rs `orm_error_code` | the error type of each validation failure (`errors.details[:title]` → `[{error: :blank}]`) when turning `ValidationErrors` into the 422 body | a prefix match of the default message text (`"can't be blank"` → `blank`), because `ValidationErrors::entries()` is `pub(crate)` and `kinds_on` needs a typed column | M | `ValidationErrors::details() -> impl Iterator<Item = (&str, &ErrorKind, &str)>` (name, kind, message) |
| A2 | loco-rs:src/orm/db.rs `connect` | `database.yml` `pool`, `timeout`, and the SQLite `pragmas:` map applied to every connection | nothing: a non-empty `sqlite.pragmas` is an `Err`, and the WAL / `synchronous` / `mmap_size` defaults Loco sets under Sea-ORM are lost | H | `ConnectOptions::pragma(name, value)` (SQLite; `Error::Configuration` on PostgreSQL) and `connect_timeout(Duration)` (G3) |
| A3 | loco-rs:src/orm/db.rs `create` | `rails db:create` | a hand-built admin URL, `CREATE DATABASE "name" WITH …` through `raw::execute`, and a match on SQLSTATE `42P04` for "already exists" | M | `Db::create_database(url)` / `Db::drop_database(url)` (PostgreSQL; SQLite creates/removes the file), `Error::DatabaseExists` |
| A4 | loco-rs:src/orm/db.rs `truncate` | `Post.delete_all` in a generic helper | a `where Db: loco_orm::exec::Suits<<M as Model>::Write>` clause: `M: Writable` alone does not let `delete_all(&Db)` compile (G10) | M | `Writes<M>` blanket (audit F21) so `E: Executor` + `M: Writable` is enough |
| A5 | loco-rs:src/orm/db.rs `seed` | `rails db:seed` loading fixtures with their ids | an `Err` (G4); apps seed with `M::new()….create(db)` | H | `Writable::insert_records` + `Db::reset_key_sequence::<M>()` (G4) |
| A6 | loco-rs:tests/orm_seam `Note` | `Note.find(id)` then `.update` with timestamps on a travelling clock | the clock reads the wall until it first travels, then stands still: the test asserts a range, not an exact hour | L | `FixedClock`/`Clock::freeze` on `ctx.clock` at boot in tests, or document "travel = freeze" |
| A7 | loco-rs:tests/orm_seam | `Db: Debug` | `match` instead of `unwrap_err()` on `Result<Db, _>` | L | `impl Debug for Db` (pool counters, dialect) |
| A8 | loco-rs:tests/orm_seam | `loco_orm::Error: Clone` for table-driven tests | a 12-line `clone` helper rebuilding each variant | L | `#[derive(Clone)]` on `Error` (its payloads are all `Clone`) or `Error::kind()` |
| A9 | loco-rs:src/prelude.rs | one prelude with no ambiguous names | an explicit `pub use loco_orm::prelude::select` because `testing-html` also exports a `select` (HTML selector) | L | rename the testing helper `select_html` (loco-rs side) |
| A10 | loco-rs:tests/orm_seam | `use loco_orm::migrate::State` next to axum's `State` | an `as MigrationState` alias | L | rename `migrate::State` to `MigrationState` (it is not in the prelude, so only code naming it is hit) |
| A11 | loco-rs:src/orm/db.rs `format_status` | `rails db:migrate:status` table | a 12-line formatter over `Vec<Status>` | L | `impl Display for Status` / `Migrator::status_table()` |
