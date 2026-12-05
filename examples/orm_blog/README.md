# orm_blog

A medium blog on `loco-orm` (W6-C, `research/orm-eval/coord/w6-plan.md` §3.2): users, posts,
comments, tags (a join table `posts_tags` with no model), pagination, transactions, a worker
(`ReadingTimeWorker`) and a task (`prune_drafts`). No Sea-ORM.

```sh
cargo test                                                     # SQLite
ORM_PG_URL=postgres://orm:orm@localhost/orm_test cargo test    # PostgreSQL
cargo run -- task seed_blog && cargo run -- start
```

| Endpoint | |
|---|---|
| `GET /api/posts?page=&page_size=&tag=&author=` | published, newest first, authors and tags loaded |
| `GET /api/posts/{slug}` | author, tags, approved comments with their authors |
| `POST /api/posts`, `PATCH /api/posts/{id}`, `DELETE /api/posts/{id}` | JWT, author only |
| `POST /api/posts/{id}/publish` | sets `published_at`, queues `ReadingTimeWorker` |
| `POST /api/posts/{id}/comments`, `POST /api/comments/{id}/approve` | JWT |
| `GET /api/tags`, `GET /api/tags/{slug}/posts` | |
| `GET /api/authors/{id}/stats` | `group_by` + `sum` |
| `POST /api/auth/register`, `/login`, `GET /api/auth/current` | JWT |

The friction this app found is `research/orm-eval/coord/w6-friction.md`, rows `C*`.
