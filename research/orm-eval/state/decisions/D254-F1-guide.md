## 141. Attribute predicates (AT, D254)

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

`loco-orm/tests/at_features.rs` runs this page on SQLite and PostgreSQL (`guide_present_on_a_create_shape`,
`guide_present_with_booleans_and_after_a_round_trip`, `guide_predicates_by_type`, `guide_predicate_of_a_computed_column`); the refusal is the probe `tests/ui/at_present_other_model.rs`.
