# Corpus app: wherex (XF, D2508)

Cov: endless/beginless ranges; arrays containing nil; hash conditions keyed by joined table names; `where.not` over several keys (NAND); `where` with an enum label; `where.missing` / `where.associated` over several associations.

| id | what |
|---|---|
| WH01 | ranges: `1990..`, `..1990`, `...1990`, `1990...2000`, `1990..2000` Cov: S.time.range |
| WH02 | arrays with nil: `[x, nil]`, `[nil]`, `not` of both, a plain list Cov: S.in.null_member, S.null.in_predicate |
| WH03 | conditions on joined tables: `where(authors: {..}, books: {..})` Cov: S.rel.fanout |
| WH04 | `where.not(a: 1, b: 2)` is `NOT (a AND b)`, NULLs included Cov: S.null.in_predicate |
| WH05 | enum labels: one, several, `not` Cov: S.enum.values |
| WH06 | `missing(:reviews, :loans)`, `associated(:reviews, :loans)`, a mix Cov: S.rel.fanout |
| WH07 | the table |
