# eagerx (D2612)

What `eager_load` does with `limit` / `offset` / `order` on a has_many (Rails sends a distinct-ids select first, then the join
restricted to those ids) and with a scoped association's join condition. Complements `preload` (D1860). Each step prints
`{"v": result, "q": statements}`. Tables `authors` (a..e), `posts` (status, title, author_id; authors 1 and 2 have several, 3 none).

| Step | Does |
|---|---|
| X01 | `eager_load(:posts).order(:id).limit(2)`: the first two authors, all their posts Cov: S.page.boundaries, S.rel.fanout |
| X02 | the same with `offset(1)` Cov: S.page.boundaries, S.rel.fanout |
| X03 | `eager_load(:posts).where(posts: {status: "draft"}).order(:id).limit(2)` Cov: S.page.boundaries, S.rel.fanout |
| X04 | `eager_load(:posts).order("posts.title").limit(2)` (an order on the joined table under a limit) Cov: S.page.boundaries, S.sort.ties |
| X05 | `eager_load(:published_posts)` (an association scope in the join's ON), with a limit Cov: S.page.boundaries, S.rel.fanout |
| X06 | `eager_load(:posts)` with no limit, `first` Cov: S.rel.fanout |
