# Corpus app: views (D1880)

Cov: the published view, in its second definition (price > 0). Order: total by id; a grouped view with a join inside. Order: total by author id; find on a keyed view; filter, order, limit and pages over a view. Order: total, and 8 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| V01 | the published view, in its second definition (price > 0). Order: total by id |
| V02 | a grouped view with a join inside. Order: total by author id |
| V03 | find on a keyed view |
| V04 | filter, order, limit and pages over a view. Order: total Cov: S.page.boundaries |
| V05 | a view follows its tables: writes to books and sales show in the views at once |
| V06 | aggregates over a view |
| V07 | an association from a table to a view (has_many) and from a view to a table (belongs_to) |
| V08 | joins from tables to views and back, and a filter by a view-backed relation |
| V09 | reflection: views are data sources, not tables. Order: sorted |
| V10 | an empty view result is an empty list, not an error Cov: S.rows.empty |
| V11 | a materialized view is stale until refreshed (PostgreSQL); SQLite has none |
| V12 | the schema dump lists the views. Order: sorted by name Cov: S.schema.drift |
