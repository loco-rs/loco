## 141. Store accessors' dirty methods and `filter_attributes` (AT, D254)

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

**`filter_attributes`.** A model's `Debug` is `inspect`, and `{:#?}` is `pretty_print`. A filtered, non-NULL
value shows as `[FILTERED]`; NULL is never filtered. A model lists its own filters, which replace the default;
`filter_attributes = []` filters nothing.

```rust,ignore
#[model(
    table = "logins",
    filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")]
)]
pub struct Login { /* id, name, password, auth_token */ }

let shown = format!("{login:?}");   // Login { id: .., name: Some("David"), password: [FILTERED], auth_token: [FILTERED] }
assert_eq!(login.attribute_for_inspect(Login::password), "[FILTERED]");
```

| Rails pattern | loco-orm |
|---|---|
| a symbol or string (partial match on the name) | `AttrFilter::name_contains("auth")`, ignoring case; or exactly one column, `AttrFilter::column(Login::password)` |
| a regexp | `AttrFilter::name_where(\|name\| re.is_match(name))` (loco-orm has no regex dependency) |
| a proc | `AttrFilter::rewrite::<M>(\|column, text\| ..)`: the typed `ColumnRef<M>` and the value's `Debug` text; the result is printed as is |
| `ActiveRecord::Base.filter_attributes = [..]` | `filter::set_default([..])`, a guard that restores the previous default when dropped (`.keep()` leaves it set) |

```rust,ignore
let _default = filter::set_default([AttrFilter::column(Plain::name)]);
assert!(format!("{plain:?}").contains("name: [FILTERED]"));
let _default = filter::set_default([AttrFilter::rewrite::<Plain>(|column, text| {
    if column.is(Plain::name) { text.chars().rev().collect() } else { text }
})]);
```

The default is one process-wide value (like Rails' `Base.filter_attributes`), so code that sets it concurrently
must take turns. A real value that spells `"[FILTERED]"` prints quoted, so it is told apart from a mask.

`tests/at_features_b.rs` runs this page on SQLite and Postgres (`guide_store_key_changes`,
`guide_store_saved_key_changes`, `guide_model_filter_attributes`, `guide_default_filter_attributes`,
`guide_name_patterns_and_rewrites`).
