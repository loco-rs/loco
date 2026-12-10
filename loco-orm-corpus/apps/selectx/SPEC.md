# Corpus app: selectx (XF, D2507)

Cov: `select` with aliases read back as attributes; select across a join exposing columns of both tables; `from(subquery)`; PostgreSQL `DISTINCT ON`; `annotate`; `optimizer_hints`; `select` with `count`.

| id | what |
|---|---|
| SX01 | aliased expressions (`price * pages AS total`, `upper(title) AS shout`, grouped `COUNT(*) AS n`) |
| SX02 | select across a join: columns of books and authors |
| SX03 | `from(subquery)`: rows, count and sum over a limited subquery |
| SX04 | `DISTINCT ON` (PostgreSQL; SQLite answers unsupported) |
| SX05 | `annotate` and `optimizer_hints`: comments in the SQL, rows unchanged |
| SX06 | `select` with `count`: one column counts the non-null values, `distinct` counts the distinct ones |
| SX07 | partial select: `attribute_names`, `has_attribute?`, `MissingAttributeError` text |
| SX08 | `reselect` replaces the select list |
| SX09 | `distinct` with an `order` on a non-selected column: an error on PostgreSQL, rows on SQLite |

