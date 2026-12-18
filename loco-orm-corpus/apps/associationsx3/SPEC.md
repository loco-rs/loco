# associationsx3: associations over a key that is not `id` (D2109)

`writers` (id, `uid`) and `articles` (`writer_uid` nullable, title, position, published). Seeded: three writers (`w1` ann with three articles, `w2` bob with one, `w3` cy with none) and two articles with no writer (`NULL` and a `w9` that does not exist). `Writer has_many :articles, foreign_key: :writer_uid, primary_key: :uid, inverse_of: :writer`; `has_one :latest` (order position desc) and `:top_published` (published, order position) on the same key; `Article belongs_to :writer, foreign_key: :writer_uid, primary_key: :uid, optional: true, inverse_of: :articles`. Loco: `#[has_many(.., foreign_key = writer_uid, primary_key = uid, inverse_of = writer)]`, `#[has_one(.., scope = |q| ..)]`, `#[belongs_to(.., primary_key = uid, inverse_of = articles)]` over an `Option<String>` key.

| step | covers |
|---|---|
| K01 | reads, counts, `joins`, a preload and `where(writer:)` over the custom key; `exists?` Cov: S.key.string |
| K02 | `create`, `build` and `<<` store the owner's uid, not its id Cov: S.key.string |
| K03 | optional belongs_to: linked, NULL and dangling keys, a preload of the mixture, assigning and clearing Cov: S.null.heavy, S.rel.poly_unknown |
| K04 | `inverse_of`: the loaded child reads its owner with no statement; a fresh child costs a read (statements counted) |
| K05 | `has_one` with an order and with a scope; an order change after a new row; preloaded Cov: S.sort.ties, S.null.heavy |
| K06 | a loaded collection stays stale until `reload`; `reset` unloads; `size` costs no statement when loaded, one when not Cov: S.rows.empty |

Unrepresentable (`{"n_a": ..}`, Rails checking its claim first): K04 `owner.equal?(ann)`: a loaded child holds a copy of its owner, never the same object.
Result: 6 steps, 0 differences on SQLite and PostgreSQL. No library change was needed.
