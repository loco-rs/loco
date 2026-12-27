# Stinames corpus app (D2002)
Owners and vehicles over one table with a custom inheritance column `kind`: base rows (NULL), `Fleet::Car` / `Fleet::Truck` (full class names), `SportsCar` stored as "Sports" (`sti_name` override), "Legacy" read as a `Car` (`find_sti_class` override, never written), `Boat` stored as "Boat" (`store_full_sti_class = false`). Rails side: classes in a `Fleet` module under an abstract `ApplicationRecord`. Loco side: a `#[db_enum]` of the stored names (`#[stored]`, `#[also]`), one model per class (`sti(column = kind, kinds = [..])`) and a `#[sti_enum]` family. Steps I01..I14 follow CONVENTIONS.

| step | covers |
|---|---|
| I01..I03 | the base reads each row as its class (legacy and overridden names); a subclass reads its own stored name and its descendants' (not the legacy one); base rows |
| I04 | a create writes the class's own stored name |
| I05 | `find` through a class that covers the row, one that does not, and the legacy row from the base Cov: S.rel.poly_unknown |
| I06 | `becomes` keeps the stored name; `becomes!` (`becomes_as_changes`) writes it on save |
| I07 | an association to a subtype: the type condition in the join and in `related` |
| I08..I11 | conditions and bulk writes through a subclass touch its rows only; `unscoped` keeps the type condition; deleting |
| I12, I13 | a stored name changed under the class; a stored name no class answers to (`SubclassNotFound` / decode error from the base, ignored by the subclass) |
| I14 | rows per stored name Cov: S.dup.values |

Not mirrored: `abstract_class` (a Rust family has no table-less base class), `descendants` (the family is closed and listed in `kinds`), `store_full_sti_class` as a switch (the stored text is the `#[stored]` string).
