# serializex2: `serialize`, second round (D2118)

Same `profiles` table and models as `serialize`. Complements `serialize` (D1924).

| step | covers |
|---|---|
| V01 | a nested JSON document (numbers, booleans, null, arrays, nested hashes): stored compact in key order, read back equal |
| V02 | a YAML document with an array and a nested hash; a NULL column reads `{}` |
| V03 | a stored document of the wrong type (`[1,2]` for `type: Hash`): the read fails (`SerializationTypeMismatch`) |
| V04 | the default of a serialized column is a new value each time: pushing into one does not touch another |
| V05 | a change inside the serialized value is a change; putting it back is none; `attribute_was` |
| V06 | a plain model over the same table reads the stored text |
| V07 | `update_all` and `select(col)` of a serialized column go through the coder |
| V08 | a custom coder: a value equal to `coder.load(nil)` (the empty list) is stored as NULL |

Rails wins (V08): `Type::Serialized#serialize` writes NULL for a value equal to what the coder loads from NULL (`default_value?`); `Coded<C>` now does too (compared by the dump).
Result: 8 steps, 0 differences on SQLite and PostgreSQL; `serialize` 12/12.
