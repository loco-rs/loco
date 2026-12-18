# Corpus app: polymorphicx3 (XJ, D2907)

Cov: `post.commenters`: users through the post's polymorphic comments (one per comment, repeats kept); a preload of the through, and the stored type of a page comment; `joins(:commenters)` with a condition on the joined user, distinct and counted; comments with a condition, the holder preloaded across types, and 2 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| Q01 | `post.commenters`: users through the post's polymorphic comments (one per comment, repeats kept) |
| Q02 | a preload of the through, and the stored type of a page comment |
| Q03 | `joins(:commenters)` with a condition on the joined user, distinct and counted |
| Q04 | comments with a condition, the holder preloaded across types |
| Q05 | `where(holder: [record, record])` with a mixed array and its negation |
| Q06 | `post.commenters << user`: the comment row is made with the holder's type and key |
