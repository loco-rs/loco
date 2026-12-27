# Throughx corpus app (D1929, unit XE)
`has_many :through` in every shape Rails has: a join model with attributes (doctors, appointments, patients), a scope on the join relation
and on the through relation itself (confirmed appointments, vip patients), `source` and `source_type` over a polymorphic join (tags on posts
and videos), a through of a through (country -> cities -> people -> pets), and the writes: `<<` (the join row is created), `create`,
`delete` / `destroy` (the join rows go, the target stays), `clear`, `replace`, `ids=`, `source_type` writes, and the counts and sums through.
Steps THX01..THX14 print the rows and the verbs of the statements sent, as findcreate does.
