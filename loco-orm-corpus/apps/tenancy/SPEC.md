# tenancy: tenant scoping, schemas and prefixes (D1896)

No clock. `members` (tenant_id, email, name; four rows over tenants 1 and 2), `acme_widgets` / `beta_widgets` (prefix per tenant), and on PostgreSQL `t_acme.docs` / `t_beta.docs`
(one table name in two schemas). Rails: `Current` (`CurrentAttributes`), `default_scope { where(tenant_id: Current.tenant_id) }`, `validates :email, uniqueness: { scope: :tenant_id }`,
`table_name_prefix`, `schema_search_path=`. Loco: a `tokio::task_local!` cell for the tenant (`with_tenant` restores it, also on panic), `#[model(default_scope = f)]`,
`#[validate(uniqueness(scope = tenant_id))]`, `#[model(table_prefix = ..)]`, `ConnectOptions::schema_search_path` and `SET LOCAL search_path` in a transaction.

| step | covers |
|---|---|
| T01 | the default scope follows the tenant; `unscoped`; no tenant reads `tenant_id IS NULL` Cov: S.null.heavy |
| T02 | a new row and a created row carry the tenant; `update_all` and `delete_all` stay inside it |
| T03 | uniqueness scoped to the tenant: same email in two tenants, a duplicate and an update to a taken email in one Cov: E.violation.unique |
| T04 | a tenant block restores the previous tenant, also on failure and nested |
| T05 | `find`, `exists`, `where` of another tenant's row: not found; `unscoped` finds it |
| T06 | a table name prefix per tenant |
| T07 | PostgreSQL: the same table in two schemas, `search_path` per tenant, schema names, a qualified name (n_a on SQLite) Cov: C.pg.schema |
| T08 | PostgreSQL: a block switches `search_path` and restores it, nested and after an error (n_a on SQLite) Cov: C.pg.schema |
| T09 | two tasks keep their own tenant Cov: C.conc.2 |

Rust-typed forms rather than new API: the table prefix is part of the model (`#[model(table_prefix)]`, one model per prefix, no run-time setter, guide section 68 area), so a tenant set known at
compile time is a module per tenant; a run-time prefix is not expressible. A block-scoped `search_path` on a shared pool is a transaction with `SET LOCAL` (restored by the transaction, by hand for a nested block);
no `Db::in_schema` was added. The current tenant is application code (a task-local), not part of loco-orm.
Result: 9 steps, 0 differences on SQLite and PostgreSQL; T07 and T08 print `{"n_a": ..}` on both sides on SQLite. Nothing had to be built.
