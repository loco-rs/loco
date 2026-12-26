# Corpus app: habtm (XF, D1869)

Cov: `has_and_belongs_to_many` (join table naming, `<<`, duplicates, delete, clear, `ids=`, destroying either side cleans the join rows), `has_many :through` (`source`, polymorphic `source_type`), a through over a through, scopes on through associations, creating through a join, and the writes Rails refuses (`HasManyThroughNestedAssociationsAreReadonly`, `HasManyThroughCantAssociateThroughHasOneOrManyReflection`). A write that Loco refuses at compile time (D220) prints `{"refused":true}` like the Ruby `rescue`.

Domain: schools have departments, departments have courses, courses and students are many-to-many (`courses_students`, no key), tags attach to courses and students through polymorphic taggings. Every list is ordered by id.

| id | what |
|---|---|
| HB01 | the join table name Rails derives; the seeded links |
| HB02 | `<<` and duplicates Cov: S.dup.values |
| HB03 | `delete` removes every join row of the pair Cov: S.dup.values |
| HB04 | `clear`, `ids=`, `replace` Cov: S.dup.values, S.in.empty |
| HB05 | destroying either side cleans the join rows |
| HB06 | through reads: school courses, department students (a record reached twice comes back twice) Cov: S.dup.values, S.rel.fanout |
| HB07 | through of through, distinct |
| HB08 | `source` and polymorphic `source_type` Cov: S.rel.poly_unknown |
| HB09 | the writes Rails refuses |
| HB10 | a scope on a through association |
| HB11 | counts, exists and joins over through |
| HB12 | create through a join model |
| HB13 | write through a `source_type` association Cov: S.rel.poly_unknown |
| HB14 | ids readers |
| HB15 | joins and grouping over habtm |
| HB16 | tallies |
