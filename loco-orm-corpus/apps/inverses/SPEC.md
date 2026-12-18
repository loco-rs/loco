# Corpus app: inverses (D1913)

Cov: `inverse_of`: books preloaded with their author read the author back with no further statement; no inverse (Rails `inverse_of: false`): each read of the parent is its own statement; a lazily read has_many with an inverse: the parent is in hand for every child; the other direction is not filled (no `has_many_inversing`): `book.author` does not load `author.books`, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| V01 | `inverse_of`: books preloaded with their author read the author back with no further statement Cov: S.rel.fanout |
| V02 | no inverse (Rails `inverse_of: false`): each read of the parent is its own statement |
| V03 | a lazily read has_many with an inverse: the parent is in hand for every child Cov: S.rel.fanout |
| V04 | the other direction is not filled (no `has_many_inversing`): `book.author` does not load `author.books` |
| V05 | a has_one inverse |
| V06 | a scope disables the automatic inverse; an explicit `inverse_of` brings it back |
| V07 | a polymorphic inverse: notes preloaded through `as: :subject` know their subject Cov: S.rel.poly_unknown |
| V08 | introspection: which relations have an inverse |
| V09 | building a child through the parent: the key is the parent's, no statement |
