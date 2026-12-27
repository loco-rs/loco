# scopingx: default scopes beyond reads (D2106)

`accounts` (name, tenant_id, balance; `default_scope(all_queries: true) { where(tenant_id: 1) }`, rows for tenants 1 and 2), `owners` and `tickets` (`default_scope { where(open: true) }`, scopes `everything` = `unscope(where: :open)` and `closed` = `unscope(where: :open).where(open: false)`). Complements `scopes` (D1855) and `scopesx2` (D2601).

| step | covers |
|---|---|
| W01 | `all_queries`: a record's own `UPDATE` carries the scope (a record the scope hides is not written; one it shows is) |
| W02 | `reload` of a hidden record is not found; `find` too; `unscoped.find` finds it |
| W03 | `destroy` / `delete` of a hidden record remove nothing |
| W04 | `update_all` through the default scope vs `unscoped.update_all` (every row) |
| W05 | a default scope's `where` sets the attribute of `new` and `create`; an explicit value wins; `unscoped.new` has none |
| W06 | `where(..).scoping { create }`, nested `scoping`, `unscoped` inside |
| W07 | an association over a default scope: `unscope`, a scope that unscopes, `unscoped` |
| W08 | `unscope` inside a scope and the order of chaining; `rewhere` |

Unrepresentable (`{"n_a": ..}`, Rails checking its claim first): W01 and W03 outside the scope. Rails answers `true` (`destroy` / `delete`: the record) and writes nothing; here `update` returns the stored record and `delete` its count, so a row the scope hides is `NotFound`. A new row of a model with a default-scoped required column is made through the scope (`Ticket::query().create(..)`), since `Ticket::new()` requires `open`.
Result: 8 steps, 0 differences on SQLite and PostgreSQL. No library change: this round found the scope behaviour already faithful; the guide sentence "NotFound to write, as in Rails" now says what Rails does.
