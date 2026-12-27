# defaults: database defaults, attribute defaults, read-back (D1904)

No clock (the clock default is only checked as recent). One table, `items`: `qty` default 5, `status` default `'new'`, `note` default NULL, `token` (a uuid on PostgreSQL, 32 hex digits on
SQLite) and `stamped_at` (`CURRENT_TIMESTAMP`) with database function defaults, and `total = qty * 2` generated (STORED on PostgreSQL, VIRTUAL on SQLite). The table starts empty.
Rails: `attribute :color, :string, default: "red"`, `attribute :ticket, default: -> { .. }`, and `BigItem` with `attribute :qty, :integer, default: 10`. Loco: `#[column(default, initial = f)]`
(the schema default written where Rails reads it from the table), `#[transient] #[column(initial = f)]`, `#[column(generated)]`. `token` and `stamped_at` are masked in the table dump (random, clock).

| step | covers |
|---|---|
| F01 | `new`: schema defaults and attribute defaults are present, function defaults and the generated column are not; nothing saved Cov: S.col.db_default |
| F02 | `create`: function defaults come back through `RETURNING`; the generated column comes back on PostgreSQL, not on SQLite (nil until a reload) Cov: S.col.db_default |
| F03 | an explicit nil beats the default Cov: S.col.db_default, S.null.heavy |
| F04 | an attribute default over the schema default (`qty` 10), stored Cov: S.col.db_default |
| F05 | an update does not refresh a generated column (stale until `reload`) Cov: S.col.db_default |
| F06 | `new` saves nothing, `save` does |
| F07 | a default proc runs per instance |
| F08 | the defaults a class reports (`column_defaults`; a transient is `~name`) |

Rails-faithful, built: after an `INSERT` loco-orm reads a generated column back as NULL on SQLite (Rails' adapter does not read it), and after an `UPDATE` a record keeps the generated value it was loaded with
(Rails: stale until `reload`). Both change what `create` and `update` return for a `#[column(generated)]` field (tests `generated_columns` and `kpi12_sval` updated).
A schema default is not read from the database by `new()`: the model states it with `initial`, the typed form of Rails reading `column_defaults` from the table.
Result: 8 steps, 0 differences on SQLite and PostgreSQL.
