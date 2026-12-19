# storex: `store` / `store_accessor`, second round (D2113)

`accounts`: `settings` (`store :settings, accessors: [:color, :size], coder: JSON` over text), `options` (`store_accessor :options, :language, :sound` over a json column), `extras` (`store :extras, coder: JSON`, arbitrary keys). Seeded: `seeded` (a document in every column) and `blank` (NULLs). Complements `serialize` (D1924: prefix/suffix, first dirty steps). Loco: a store is a typed struct in `Option<AsText<Serialized<Settings>>>` (text) or `Option<Json<Options>>` (json column) or `AsText<Serialized<Map>>` (arbitrary keys); a key is `Key::text_serialized(Account::settings, |s| s.color.clone())`.

| step | covers |
|---|---|
| Z01 | a key written through the store: the others survive, the stored document; writing into a NULL store Cov: S.json.null, S.json.structure |
| Z02 | the same on a json column, including a `false` value Cov: S.json.structure, S.bool.repr |
| Z03 | per-key dirty tracking: `color_changed?` / `_was` / `_change`, the other key unchanged, `settings_changed?`; the saved forms; assigning the same value is no change |
| Z04 | a store with arbitrary keys: add a key, delete one, the stored document; an in-place edit is dirty |
| Z05 | replacing a whole store, and clearing it (the empty store is stored as NULL) Cov: S.json.null, S.null.heavy |
| Z06 | `stored_attributes` and reading a store by key name (D2115) |

Built (Z05, Rails wins): the empty store is NULL (`Serialized<T>` already did this for maps; typed stores use it too), and `Key::text_serialized` reads a key of an `AsText<Serialized<T>>` store (`Key::text_json` is the form that keeps `{}`).
Built (D2115): `Account::stored_attributes()` (`#[column(stored(color, size))]`) and `Stored::stored("key")` / `stored_keys()`. A json-column store reads string keys only in Rails (`options["language"]`), as here.
Result: 6 steps, 0 differences on SQLite and PostgreSQL.
