# Joinsx corpus app (D1923)
Countries, authors (one without a country, one without posts), posts, comments (two spam; a comment has a post and a commenter, an author, so one query can reach `authors` twice). Rails and Loco read the same file; every step returns rows as arrays in an order the step fixes. Steps J01..J18 follow CONVENTIONS.

| step | covers |
|---|---|
| J01..J03 | nested joins (`joins(posts: :comments)`), siblings (`joins(:author, :comments)`), three levels ending at `authors` again (`commenters_comments`, `join_alias`) |
| J04, J05 | `left_joins` to find the missing; a left join counted per group (zero stays) |
| J06, J07 | joins written as SQL (`join_on` / `left_join_on` with an extra ON condition), together with an association join |
| J08, J09 | an association's own scope inside the join (`joins(:visible_comments)`, nested, left) |
| J10, J11 | `merge(Comment.spammy)` of the joined model (`merge_joined`), on an inner and on a left join |
| J12, J13 | `distinct` with joins, `count` of rows and distinct, `distinct` with an order on a joined column |
| J14, J15 | one table joined twice (`authors`, `authors_posts`): each filtered, and compared with each other |
| J16..J18 | where/order/limit over a join; counts over joins; a belongs_to chain inner and left |

SQL text of left joins (`LEFT OUTER JOIN`) is compared by the conformance equivalence files, not here: this app compares rows.
