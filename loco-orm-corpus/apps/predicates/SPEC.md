# Predicates corpus app (D1905)
One table `items(id, a, b, name)`: twelve rows with NULLs in `a`, `b` and `name`, names holding `%`, `_`, backslash, `!` and a quote. Rails and Loco read the same file; every step returns the ids that match, in id order. Steps P01..P18 follow CONVENTIONS.

| step | covers |
|---|---|
| P01..P04 | `where(a: range)`: endless, beginless, exclusive, closed (`BETWEEN`), no bounds, string ranges, `where.not` of a range (NULL rows stay out) |
| P05, P06 | `where.not(a: [1, 2])` (NOT IN leaves the NULL rows out); `where.not(a: [1, nil])`, `[nil]`, `nil` |
| P07, P08 | `where.not(a: nil, b: 1)` is NOT (a IS NULL AND b = 1): NAND, not NOR; chained `where.not` is AND of NOTs |
| P09..P12 | `or` (shared conditions), `or` then `where`, `where.not` with `or`, `and`, a negated OR group |
| P13 | `where(a: [1, nil])`, `[nil]`, `[]`, plain, `[2, 3, nil]` Cov: S.in.null_member, S.in.empty |
| P14..P17 | LIKE escaping: `contains`/`starts_with`/`ends_with` with `%`, `_`, backslash, `!`, quote; own wildcards and `ESCAPE '!'`; `ilike` vs `like`; `NOT LIKE` and NULL names |
| P18 | ranges, lists and negation together |

Loco forms: `in_range(..)` (any Rust range), `in_list_nullable([Some(1), None])`, `!cond`, `a | b`, `Query::or/and`, `like/ilike/contains/..`.
