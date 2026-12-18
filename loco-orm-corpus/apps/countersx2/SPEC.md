# Corpus app: countersx2 (XJ, D2902)

Cov: a nullable counter column: `update_counters` counts from NULL as zero; `reset_counters(.., touch: true)`: the live count is written and `updated_at` moves; `reset_counters` without touch leaves `updated_at`; `update_counters(touch: [:updated_at, :bumped_at])`, and 7 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| C01 | a nullable counter column: `update_counters` counts from NULL as zero Cov: S.null.heavy |
| C02 | `reset_counters(.., touch: true)`: the live count is written and `updated_at` moves |
| C03 | `reset_counters` without touch leaves `updated_at` |
| C04 | `update_counters(touch: [:updated_at, :bumped_at])` |
| C05 | `reset_counters(post, :tags)`: a has_many through resets the counter of its through association Cov: S.rel.fanout |
| C06 | a post created for an author: the author counts it and `bumped_at` is the touch column Cov: S.null.heavy |
| C07 | a post moved: from one author to none, then to another Cov: S.null.heavy |
| C08 | the join model: creating and destroying `PostTag` moves `post_tags_count` Cov: S.rel.fanout |
| C09 | a comment with no post counts nowhere; destroying a post's comment counts it down Cov: S.null.heavy |
| C10 | an unowned post gets an owner: the author counts it and is touched Cov: S.null.heavy |
| C11 | `reset_counters` of the author's posts after a knock, with touch |
