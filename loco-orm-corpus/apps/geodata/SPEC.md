# Corpus app: geodata (XF, D1837)

Cov: PG-heavy column types queried through the ORM: `text[]` and `integer[]` (contains, overlaps, any, whole-value update), `inet` and `cidr` (within, holds, masklen), `uuid` ordering and distinct counts, `jsonb` containment and `->>`, a native enum type, plus group/having/pluck/calculate on both dialects over a portable `regions` table with a JSON `meta` column. SQLite has no arrays, inet, cidr or native enums: the `sites` steps print `{"n_a":"sqlite"}` there (the table is PostgreSQL only).

`NOW` is not used (no timestamps). Steps run in id order on one database per side.

## Steps
| id | what |
|---|---|
| GD01 | add four regions; count per kind |
| GD02 | group by kind having count > 1: count and population sum |
| GD03 | pluck name and population for a band, ordered; distinct kinds |
| GD04 | calculate: sum, min, max, avg of population; count distinct kind |
| GD05 | JSON meta: text and number at a key, as filters |
| GD06 | PG: insert six sites (arrays, inet, cidr, uuid, jsonb, enum); read back |
| GD07 | PG: array contains, overlaps, any |
| GD08 | PG: inet within and holds a cidr, masklen |
| GD09 | PG: jsonb contains and `->>`, grouped by tier having count |
| GD10 | PG: group by enum value having count, count distinct region |
| GD11 | PG: pluck uuid, inet, arrays ordered by uuid |
| GD12 | PG: replace an array, change an enum, update_all by array predicate |
| GD13 | PG: pluck across a join to regions |
| GD14 | PG: sum of region population grouped by enum through a join |
| GD15 | PG: delete by array overlap; counts |
| GD16 | final tallies |
| GD17 | JSON meta scalars off a `json` (not jsonb) column: a number written `1e2` (regions 7) and a duplicate key (region 8, last wins) |

Reference script note: on PostgreSQL `sites.attrs` is a `json` column, and `attrs @> $1::jsonb` is not valid for `json`, so run.rb casts it (`attrs::jsonb @> ..`). The schema stays `t.json`, so the loco-orm json-column path is still exercised. Regions 7 and 8 (kind `lake`) were added to the seed for GD17.
