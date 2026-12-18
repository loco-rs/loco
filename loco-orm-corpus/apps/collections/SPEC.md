# collections — the has_many collection API and what each form sends (D1884)

Shelves, books (optional shelf, `pages >= 0` check), readers and loans (books have many readers
through loans). Fixed NOW 2026-03-01 12:00Z; no DB clock. Steps print values and, where the form
matters, `[value, {statements by kind}]` counted through `Db::on_statement` (Loco) and
`sql.active_record` (ActiveRecord); transaction control and schema reads are not counted.

| step | covers |
|---|---|
| C01 | build (unsaved), create, create! failing a check (`check_violation`), `<<` an existing book Cov: E.violation.check, S.dup.values |
| C02 | `size` / `length` / `count` on an unloaded and a loaded collection, with statement counts |
| C03 | `empty?` / `any?` / `many?` unloaded and loaded, on a full and an empty shelf Cov: S.rows.empty, S.rows.single |
| C04 | `first` / `last` / `first(2)` unloaded and loaded; the empty shelf Cov: S.rows.empty |
| C05 | `delete` vs `destroy` on a has_many through: join rows go, readers stay Cov: S.dup.values |
| C06 | `replace` (nullifies the leaver), `loaded?` across load / reset / reload |
| C07 | association extensions: a block method and `extend:` (a trait on the relation here) |

Loco has no implicit loading: "loaded" is an explicit `Collection` value (`assoc(..).load(db)`).
