# dbdefaults: database-side defaults (functions, sequences, NOT NULL), second round (D2103)

One table `things` made by raw DDL: `label` (NOT NULL DEFAULT 'none'), `rank` (NOT NULL DEFAULT 0), `seq` (PostgreSQL: `nextval` of a sequence; SQLite: none), `born` (`DEFAULT CURRENT_DATE`), `code` (`DEFAULT upper('abc')`), `flag`, `ratio` (1.5), `price` (decimal 9.99). Complements `defaults` (D1904). `born` is compared as present, not by date.
Loco: `#[column(default, initial = f)]` states a static default (Rails reads it from the table); a function or sequence default is `#[column(default_function)]`, filled by the database and read back through `RETURNING`.

| step | covers |
|---|---|
| G01 | `new`: static defaults present, function and sequence defaults nil |
| G02 | `create`: function defaults (`CURRENT_DATE`, `upper('abc')`) come back |
| G03 | an explicit value beats the default; an explicit nil on a function-default column is no change, so the column is left out of the `INSERT` and the default fills it (Rails partial inserts); on a column with a static default it is NULL |
| G04 | an update to nil is NULL, not the default; reload |
| G05 | a reload picks up an outside change |
| G06 | a rolled-back transaction still consumes a sequence value (PostgreSQL; SQLite has none) |
| G07 | `create_many`: every omitted column takes its default |
| G08 | NOT NULL with an explicit NULL is refused by the database |

Unrepresentable (`{"n_a": ..}`): assigning nil to a NOT NULL column (a `String`).
Built (G03): a `#[column(default_function)]` column (a function or sequence the database fills) holds nil until given a value, so `.code(None)` leaves it out of the `INSERT` (Rails' partial inserts: nil to nil is no change, `attribute_names_for_partial_inserts`).
Result: 8 steps, 0 differences on SQLite and PostgreSQL.
