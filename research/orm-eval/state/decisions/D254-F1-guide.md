## 141. Attribute predicates and `composed_of` assignment (AT, D254)

**Attribute predicates.** Rails' `title?` and `attribute_present?(:title)` are two methods on a record, a create
shape or any value. The column is its typed marker, never a string.

- `row.present(Topic::title)` is `attribute_present?`: `false` for NULL and for an empty string, an empty JSON
  document (`{}`, `[]`) or an empty byte string; `0` and `false` are present, and so is `"  "`.
- `row.predicate(Topic::title)` is `title?`: `false` for NULL, `false`, a zero number and a blank string; `true`
  for anything else (so `"false"` and `"0"` in a text column are `true`: the column is text).
- `use loco_orm::Attribute;` gives the same two methods on a value: `value.present()`, `value.predicate()`, for
  every column type and for `Option` of one. A typed projection of a computed column (`1 = 2`) is a value,
  so `select((Topic::id, val(1).eq(val(2))))` answers `is_test?` as `.predicate()` on the second field.
- A column of another model does not compile.

```rust,ignore
use loco_orm::prelude::*;

let shape = Item::new().title("hello there!".to_owned()).qty(0);
assert!(shape.present(Item::title));
assert!(shape.present(Item::qty));                 // 0 is present
assert!(!shape.present(Item::doc));                // never set
let spaces = Item::new().title("  ".to_owned());
assert!(spaces.present(Item::title));              // attribute_present? does not strip
assert!(!spaces.predicate(Item::title));           // title? does
```

```rust,ignore
let stored = Item::new().active(false).create(&db).await?;
let found = Item::find(stored.id, &db).await?;
assert!(found.present(Item::active));              // false is a value
assert!(!found.predicate(Item::active));           // and is not true
```

```rust,ignore
for (value, expected) in [(None, false), (Some(0), false), (Some(1), true)] {
    let row = Item::new().qty(value).create(&db).await?;
    assert_eq!(Item::find(row.id, &db).await?.predicate(Item::qty), expected);
}
let rows = Item::query()
    .select((Item::id, sql::val(1).eq(sql::val(2)), sql::val(2).eq(sql::val(2))))
    .all(&db)
    .await?;
assert!(!rows[0].1.predicate() && rows[0].2.predicate());
```

**Assigning a value object.** `composed_of` could be read (`Address::compose(&row)`) and filtered
(`Address::matches`); it can now be written. An aggregate that is assignable implements `ComposedWrite`, whose
`decompose` lists one typed `Part` per mapped column (`Part::new(Customer::balance, 100)`; a column of another
model, a key or a read-only column does not compile; `Part::null(col)` needs a nullable column). The changeset
then has:

| Rails | loco-orm |
|---|---|
| `customer.address = address` | `change.compose(&address)` |
| `customer.address = nil` (`allow_nil: true`) | `change.compose_none::<Address>()`, needs `impl ComposedNil` |
| `customer.fullname = "Barnoit Gumbleau"` (`converter:`) | `change.compose_from::<Fullname, _>("Barnoit Gumbleau")`, needs `impl Convert<Customer, &str>` |
| a converter that may answer nil | `change.compose_from_nil::<Gps, _>(input)`, needs `impl ConvertNil<Customer, &str>`; `None` writes NULL |
| `customer.address` after assigning | `change.composed::<Address>()` |

Rails raises `NoMethodError` for nil assigned to an aggregate without `allow_nil` and for a value with no
converter; here the call does not compile. `compose_none` takes no input, so no converter runs for nil
(`gps_conversion_was_run` stays unset). The setters write ordinary columns: `changes()`, `attribute(col)`
and the `UPDATE` see them, and `query.change().compose(&v).update_all(db)` writes a value object to many rows.

```rust,ignore
impl ComposedWrite<Customer> for Address {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            Part::new(Customer::address_street, self.street.clone()),
            Part::new(Customer::address_city, self.city.clone()),
            Part::new(Customer::address_country, self.country.clone()),
        ]
    }
}
impl ComposedNil<Customer> for Address {
    fn nil() -> Vec<Part<Customer>> {
        vec![
            Part::null(Customer::address_street),
            Part::null(Customer::address_city),
            Part::null(Customer::address_country),
        ]
    }
}

let change = row.change().compose(&elm);
assert_eq!(change.composed::<Address>(), Some(elm));   // in memory, before the write
let saved = change.update(&db).await?;
let cleared = saved.change().compose_none::<Address>().update(&db).await?;
```

```rust,ignore
impl Convert<Customer, &str> for Fullname {
    fn convert(input: &str) -> Self { /* split at the first space */ }
}
let change = row.change().compose_from::<Fullname, _>("Barnoit Gumbleau");   // name = "Barnoit GUMBLEAU"
let gps = row.change().compose_from_nil::<Gps, _>("");                       // "" is nil: gps_location = NULL
```

Not covered: the create shape (`Customer::new().compose(..)`); `Composed`/`ComposedWrite` are written by hand, as `Composed` is.

`loco-orm/tests/at_features.rs` runs this page on SQLite and PostgreSQL (`guide_present_on_a_create_shape`,
`guide_present_with_booleans_and_after_a_round_trip`, `guide_predicates_by_type`, `guide_predicate_of_a_computed_column`,
`guide_compose_writes_every_mapped_column`, `guide_compose_none_writes_null`, `guide_compose_from_runs_the_converter`,
`guide_a_converter_may_answer_nil_and_nil_runs_none`, `compose_in_update_all`); the refusals are the probes `tests/ui/at_*.rs`.
