# orm_blog

A medium blog on `loco-orm`: users, posts,
comments, tags (a join table `posts_tags` with no model), pagination, transactions, a background job
(`ReadingTimeJob`) and a task (`prune_drafts`).

```sh
cargo test                                                     # SQLite
ORM_PG_URL=postgres://orm:orm@localhost/orm_test cargo test    # PostgreSQL
cargo run -- task seed_blog && cargo run -- start
```

| Endpoint | |
|---|---|
| `GET /api/posts?page=&page_size=&tag=&author=` | published, newest first, authors and tags loaded, as `{ results, pagination }` |
| `GET /api/posts/{slug}` | author, tags, approved comments with their authors; a draft for its author only |
| `POST /api/posts`, `PATCH /api/posts/{id}`, `DELETE /api/posts/{id}` | signed in, author only |
| `POST /api/posts/{id}/publish` | sets `published_at`, queues `ReadingTimeJob` |
| `POST /api/posts/{id}/comments`, `POST /api/comments/{id}/approve` | signed in |
| `GET /api/tags`, `GET /api/tags/{slug}/posts` | |
| `GET /api/authors/{id}/stats` | `group_by` + `sum` |
| `POST /api/auth/register`, `/login` | start a session (`models/session.rs`) and answer a JWT that names it |
| `GET /api/auth/current` | the signed-in user (`CurrentUser<User>`) |
| `DELETE /api/auth/logout` | ends the session; its token stops working |
