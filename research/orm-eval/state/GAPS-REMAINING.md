# Gaps that stay

Every `known_gap` mark of the conformance tests was taken off and its ports were run on SQLite and PostgreSQL. These are
the names whose mark stays, with the reason. "passes" means that the port passes without its mark because it goes round
what is missing, so the pass proves nothing. The rows are in `gaps/`.

## Can be built

| gap | what is missing | reason it is open |
|---|---|---|
| `aggregation-list` (passes) | a list of the value objects a model is composed of | the port names them by hand |
| `association-on-selected-column` (passes) | a `belongs_to` over a selected value that is no column | a relation is declared over columns |
| `association-target-memory` | the type of an attached record before the save; a `before_add` that can load the target | hooks get no database |
| `built-record-inverse` | the owner of a record built through an association | `Built::owner` is on another branch; the ports have to use it |
| `deprecated-association-location` | the line that used a deprecated association | needs `#[track_caller]` on the reads |
| `dot-node-classes` (passes) | `Group`, `On`, `Ordering`, `TableAlias`, `Casted` in `to_dot` | the ports draw other classes in their place |
| `hook-without-database` | a validation callback that can read | the callback gets the draft only |
| `includes-select-not-joined` | `includes(..).select(..)` answers a row per post, Rails' `pluck` a row per comment | a joined `pluck` is on another branch; the ports have to use it |
| `keyless-callbacks` (passes) | callbacks on a model without a key | the write code of a model with callbacks reads the key (D4940) |
| `missing-attribute-name` (no port) | `MissingAttribute` for a runtime attribute that was not loaded | the error holds static names |
| `multiple-rows-relation` | the query on `Error::MultipleRows` | the error holds the model's name |
| `nested-target-second-level` (passes) | reading a record nested two levels down before the save | the port reads it after the save |
| `partial-select` (passes) | a relation whose scope selects a column of the join table | the port writes the join out |
| `polymorphic-undeclared-type` (no port) | a row whose polymorphic type is not declared cannot be read | the field is an enum of the declared types (D4940) |
| `private-field-constant` | `responds_to` by name is true for a private field | the model does not list its private fields |
| `raw-bind-as-text` | a number bound against a text column in raw SQL is an error on PostgreSQL | values are sent with their type |
| `raw-insert-text-into-integer` | a text value for an integer column in a raw insert is refused on PostgreSQL | the same |
| `rows-to-xml` | `to_xml` of rows | not decided |
| `statement-name-not-in-event` (passes) | the name of a prepared statement on its event | the driver keeps the name; the port asks the server |
| `through-parent-twice` (no port) | **wrong result without an error**: two `through_parent` over one `belongs_to` write two join records | the second call has to join the first |

## Differences by design or by decision

| gap | difference | reason |
|---|---|---|
| `arel-abstract-boolean` | SQLite booleans are 1 and 0, not `'t'` and `'f'` | the recorded text is that of Arel's test connection |
| `arel-caret` | `bit_xor` is not written `^` | `^` is an error on SQLite and a power on PostgreSQL (D2163) |
| `arel-time-with-zone` | a time in a raw insert has no `+0000` | as Rails' own SQLite adapter |
| `arel-union-parentheses` | the members of a union are derived tables | Rails' text is a syntax error on SQLite |
| `authenticate-by-refusal-slower` | with bcrypt a refusal takes longer than a sign-in | both refusals take the same time, which hides whether the user exists |
| `before-committed-on-all-records` | no setting for the first copy of a record only | a record is a value; Rails' default since 7.1 is what runs here |
| `bulk-schema-introspection-count` | fewer statements than Rails counts | the columns are known without a query |
| `counter-cache-in-memory`, `in-memory-counter` | the counter column of the owner in hand does not move | the write borrows the owner; reload it |
| `failed-migration-message` | the error is the cause, without Rails' sentence before it | the typed cause is kept (D5002) |
| `sqlite-real-decimal-readback` | a decimal SQLite would cut is refused | no silent loss of digits |
| `touch-reads-the-record` | one statement fewer | the row is touched without reading it; the result is the same (D3956) |

Decided and without a mark: an error holds no record (`error.base`, D4878).
