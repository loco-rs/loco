# Whereassoc corpus app (D1891, unit XE)
Authors, publishers, books, reviews, a profile per author and polymorphic comments on books and authors. Steps WA01..WA16 stress
`where.associated` / `where.missing` (single, several, through a has_many through, a has_one), joins with hash conditions on the
associated tables (also nested), `merge` of an association's scope, `where(author: record)` / `where(author: relation)` /
`where(author_id: ..)` on belongs_to, the polymorphic forms (a record, an array of records of mixed types, a relation, a type and id),
negation, `nil`, and `exists?` through associations.
