# Corpus app: polymorphicx3 (XJ, D2907)

Cov: `post.commenters`: users through the post's polymorphic comments (one per comment, repeats kept); a preload of the through, and the stored type of a page comment; `joins(:commenters)` with a condition on the joined user, distinct and counted; comments with a condition, the holder preloaded across types, and 2 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| Q01 | `post.commenters`: users through the post's polymorphic comments (one per comment, repeats kept) Cov: S.rel.poly_unknown, S.dup.values |
| Q02 | a preload of the through, and the stored type of a page comment Cov: S.rel.poly_unknown |
| Q03 | `joins(:commenters)` with a condition on the joined user, distinct and counted Cov: S.rel.poly_unknown, S.dup.values |
| Q04 | comments with a condition, the holder preloaded across types Cov: S.rel.poly_unknown |
| Q05 | `where(holder: [record, record])` with a mixed array and its negation Cov: S.rel.poly_unknown, S.in.single |
| Q06 | `post.commenters << user`: the comment row is made with the holder's type and key Cov: S.rel.poly_unknown |
