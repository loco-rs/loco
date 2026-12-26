# Corpus app: sti (XF, D1872)

Cov: single table inheritance beyond museum: a three-level hierarchy (Vehicle, Car, SportsCar; Truck under an abstract Machine), `sti_name` overridden for Truck (stored `Lorry`), the base query (no type condition) against subclass queries (`type IN (self, descendants)`), subclass-only scopes and validations, `becomes` / `becomes!`, an unknown stored type (`SubclassNotFound`), `find_sti_class` overridden on the base (`Legacy` loads as Car), the type column in `insert_all`, bulk writes through a subclass, and `abstract_class`. XJ (D1852) covers delegated types and a custom inheritance column. Output names the class each row loads as.

| id | what |
|---|---|
| ST01 | reading through the base: each row as its subclass |
| ST02 | `type IN` per class: counts for the base, Car (with SportsCar), SportsCar, Truck Cov: S.rel.fanout |
| ST03 | create through a subclass: the stored type, `sti_name` override |
| ST04 | subclass-only scope; a base scope through a subclass |
| ST05 | subclass-only validations |
| ST06 | `becomes` keeps the type |
| ST07 | `becomes!` sets the type and saves it |
| ST08 | an unknown stored type Cov: S.rel.poly_unknown |
| ST09 | `find_sti_class` override |
| ST10 | an abstract class in the middle |
| ST11 | `insert_all` and the type column Cov: S.bulk.sizes |
| ST12 | update_all / delete_all through a subclass |
| ST13 | destroy through the base |
| ST14 | `where(type:)` is exact, a subclass query is not |
| ST15 | group by type Cov: S.dup.values |
| ST16 | tallies |
