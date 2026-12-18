# composedof: value objects over columns (D1894)

No clock. `customers`: balance (`balance_cents`, `balance_currency`), address (`address_street`, `address_city`), `location` (text). Four customers.
Rails: `composed_of :balance` (constructor, converter, no `allow_nil`), `composed_of :address` (`allow_nil: true`, converter), `attribute :location, GpsType.new`; the
value objects are `Data.define` (immutable). Loco: `impl Composed / ComposedWrite / ComposedNil / Convert` for plain structs, and `Attr<GpsType>` (`AttributeType`).

| step | covers |
|---|---|
| V01 | reading: `allow_nil` composes nil only when every mapped column is NULL; without it the constructor always runs Cov: S.null.heavy, S.null.all |
| V02 | the constructor receives the mapped columns, NULLs included, and fills them in Cov: S.null.heavy |
| V03 | assigning value objects writes every mapped column; the changed columns |
| V04 | nil to an `allow_nil` aggregate Cov: S.null.heavy |
| V05 | the converter: a number, a string |
| V06 | `where` with a value object, a list of them, nil, an empty list Cov: S.in.empty, S.null.in_predicate |
| V07 | immutability: a changed copy leaves the record as it was |
| V08 | one value object written to several rows Cov: S.dup.values |
| V09 | the attribute API as the modern form: a custom type casts a struct to text, `where`, dirty tracking |

V07's `attempt_refused` is type-guaranteed on the Loco side (a value read from a row is owned, a copy is the only thing that can change) and prints `true`.
Result: 9 steps, 0 differences on SQLite and PostgreSQL. Nothing had to be built: every form already exists (guide section 68 and 141, `AttributeType`).
