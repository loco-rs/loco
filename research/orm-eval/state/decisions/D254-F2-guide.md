## 141. Store accessors' dirty methods (AT, D254)

**A store key.** Rails' `store :settings, accessors: [:color, :homepage]` is a field of the typed document
`Json<Settings>`. Dirty tracking stays per column; a *key* is a typed projection of the document, declared once
as a const next to the model. `prefix:` and `suffix:` are the const's name.

```rust,ignore
#[model(table = "users")]
pub struct Member {
    pub id: Id<Member>,
    pub settings: Option<Json<Settings>>,
    pub spouse: Option<Json<Spouse>>,
}

impl Member {
    pub const COLOR: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.color.clone());
    pub const HOMEPAGE: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.homepage.clone());
    pub const PARTNER_NAME: Key<Self, Spouse, Option<String>> = Key::new(Self::spouse, |s| s.name.clone());
}
```

`Key::new` takes the column constant and a non-capturing accessor: a column that is not a `Json<T>` column of the
model does not compile, and a key of one model does not fit another model's changeset. A changeset (and the
create shape) answers the six dirty methods Rails generates per accessor:

| Rails | loco-orm |
|---|---|
| `color_changed?` | `change.will_save_change_to_key(Member::COLOR)` |
| `color_change` | `change.attribute_change_key(Member::COLOR)`: `Some((was, now))` or `None` |
| `color_was` | `change.attribute_was_key(Member::COLOR)` |
| `saved_change_to_color?` | `saved.saved_change_to_key(Member::COLOR)` |
| `saved_change_to_color` | `saved.saved_key_change(Member::COLOR)` |
| `color_before_last_save` | `saved.key_before_last_save(Member::COLOR)` |

```rust,ignore
let change = john.change().settings(Json(Settings { color: Some("red".into()), homepage: None }));
assert!(change.will_save_change_to(Member::settings));            // the column
assert!(change.will_save_change_to_key(Member::COLOR));           // the key
assert!(!change.will_save_change_to_key(Member::HOMEPAGE));       // a sibling key is not changed
assert_eq!(
    change.attribute_change_key(Member::COLOR),
    Some((Some("black".to_owned()), Some("red".to_owned())))
);
```

A key is changed when the column is and the accessor reads a different value from the stored and the new
document: replacing the whole document with one that reads the same color changes the column and not the key, and
assigning the stored value back changes neither. A NULL document reads as `T::default()` (Rails' empty store), so
`Member::new()` has `attribute_was_key(COLOR) == None` and nullifying the store is `(Some("black"), None)`.

```rust,ignore
let saved = john.change().settings(Json(red)).update_saved(&db).await?;
assert!(saved.saved_change_to_key(Member::COLOR));
assert_eq!(saved.saved_key_change(Member::HOMEPAGE), None);
assert_eq!(saved.key_before_last_save(Member::COLOR), Some("black".to_owned()));
```

`tests/at_features_b.rs` runs this page on SQLite and Postgres (`guide_store_key_changes`,
`guide_store_saved_key_changes`).
