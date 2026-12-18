# Corpus app: inheritance (D1852)

Cov: every asset read as its own class. Order: total by id; counts per class: a subtype counts its descendants; create through a subtype writes its own kind; the base writes none; find: through the base each row comes back as its class; through a wrong subtype it is not found, and 14 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| I01 | every asset read as its own class. Order: total by id |
| I02 | counts per class: a subtype counts its descendants |
| I03 | create through a subtype writes its own kind; the base writes none |
| I04 | find: through the base each row comes back as its class; through a wrong subtype it is not found |
| I05 | becomes keeps the stored kind; becomes! changes it and the change is saved |
| I06 | bulk writes through a subtype touch only its kinds |
| I07 | a discriminator the family does not know |
| I08 | delete_all through a subtype keeps the siblings |
| I09 | an association to a subtype reads the subtype's kinds only |
| I10 | STI under an abstract class: the base_class is Article, Content has no table |
| I11 | delegated_type reads. Order: total by entry id |
| I12 | delegated_type writes |
| I13 | polymorphic over STI: what is stored, and what loads. Order: total by note id |
| I14 | a note written for a subtype stores the base class name |
| I15 | two subtypes in one query (`or`). Order: total by id |
| I16 | rows per kind (NULL included). Order: total by kind, NULL first |
| I17 | a subtype column and the kind of an update |
| I18 | a polymorphic reference whose target row is gone: `optional()` loads it as nil (Rails' default) |
