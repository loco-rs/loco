# The app (same in all three stacks)

A small publishing app: users, posts, comments, tags. JSON API for posts. SQLite, no auth.
Every stack implements exactly this and exactly the tests listed at the end (same names, same assertions).

## Schema (final, after all migrations)

| table | columns |
|---|---|
| users | id, name (not null), email (not null, unique index), created_at, updated_at |
| posts | id, author_id (fk users, not null, indexed), title (not null), slug (not null, unique index), **content** text (not null), published_at (nullable, indexed), comments_count integer not null default 0, created_at, updated_at |
| comments | id, post_id (fk posts, not null, indexed), author_id (fk users, not null), body text (not null), created_at, updated_at |
| tags | id, name (not null, unique index), created_at, updated_at |
| posts_tags | post_id, tag_id (join table, no model, unique index on the pair) |

## Migrations (5, in order)

1. create users
2. create posts (the text column is called `body` at this point)
3. create comments
4. create tags and the posts_tags join table
5. **rename `posts.body` to `posts.content`** (the migration that changes a column; reversible)

## Models

- **User**: `name` presence. `email` presence, format `^[^@\s]+@[^@\s]+$`, unique. has_many posts (as author), has_many comments (as author).
- **Post**: belongs_to author (User). has_many comments, `dependent: destroy` (deleting a post deletes its comments).
  has_and_belongs_to_many tags (join table `posts_tags`).
  Validations: `title` present and at most 200 chars; `content` present; `slug` present and unique.
  Callback: before validation, on create, when `slug` is blank, `slug = parameterize(title)` (lowercase, runs of non-alphanumerics become one `-`, trimmed of `-`). "Hello, World!" becomes `hello-world`.
  Scopes: `published` (published_at not null and <= now), `recent` (published_at desc, then id desc), `tagged(name)` (posts that have a tag of that name).
  `publish` sets published_at to now and saves.
  `Post.feed(page, per_page, tag=None)`: `published.recent`, filtered by tag when given, **author and tags eager loaded**, paginated; returns the page of posts and the total count (of the filtered set).
  `Post.create_with_tags(attrs, tag_names)`: in ONE transaction creates the post, then finds-or-creates each tag by name and attaches it; if any step is invalid, nothing is persisted (no post, no tags) and the validation errors are returned.
- **Comment**: belongs_to post with a **counter cache** (`posts.comments_count` is +1 on create, -1 on destroy), belongs_to author (User). `body` presence.
- **Tag**: `name` present, at most 30 chars, unique.

## JSON API (all under /api, JSON in and out, no auth)

Post JSON (`post_json`): `{"id","title","slug","content","published_at" (RFC 3339 or null),"comments_count","author":{"id","name"},"tags":["name",...]}`
(tags sorted by name). Show adds `"comments":[{"id","body","author":{"id","name"}}]` (oldest first).

| request | response |
|---|---|
| `GET /api/posts?page=1&per_page=20&tag=rust` | 200 `{"data":[post_json...],"meta":{"page","per_page","total","total_pages"}}`. Published only, newest first. Defaults page=1, per_page=20. |
| `GET /api/posts/{id}` | 200 `{"data":post_show_json}` (any status); 404 `{"error":"not found"}` |
| `POST /api/posts` body `{"title","content","author_id","tags":[...],"publish":bool}` | 201 `{"data":post_json}` created through `create_with_tags` (published when `publish` is true); 422 `{"errors":{"<field>":["<message>",...]}}` |
| `PATCH /api/posts/{id}` body with any of `title`, `content` | 200 `{"data":post_json}`; 422 as above; 404 |
| `DELETE /api/posts/{id}` | 204, comments deleted too; 404 |
| `POST /api/posts/{id}/comments` body `{"author_id","body"}` | 201 `{"data":{"id","body","author":{"id","name"}}}`; 422 as above; 404 when the post is missing |

Tests assert the error *field names* in `errors`, never the message text.

## Tests (same list in every stack)

Model tests
1. `user_rejects_bad_or_duplicate_email`
2. `post_requires_title_content_and_limits_title_length`
3. `post_slug_is_generated_from_title_and_must_be_unique`
4. `published_scope_excludes_drafts_and_future_posts`
5. `recent_scope_orders_newest_first`
6. `comment_counter_cache_follows_create_and_destroy`
7. `tags_attach_to_posts_and_tagged_scope_finds_them`
8. `feed_loads_authors_and_tags_and_paginates`   (page 2 of per_page 2 over 5 published posts: right rows, total 5; author and tags available without further queries is exercised by reading them)
9. `create_with_tags_rolls_back_everything_on_failure`  (one valid new tag, one 31-char tag: no post, no tag persisted; the error is reported)
10. `destroying_a_post_destroys_its_comments`
11. `migration_renames_body_to_content_and_is_reversible`  (migrate down one: `posts` has `body`, not `content`; up again: `content`)

Request tests
12. `index_lists_published_newest_first_with_author_tags_and_comment_count`
13. `index_paginates`
14. `index_filters_by_tag`
15. `show_returns_post_with_comments`
16. `show_missing_is_404`
17. `create_makes_post_with_slug_and_tags`
18. `create_invalid_is_422_and_persists_nothing`
19. `update_changes_title_and_content`
20. `delete_removes_post_and_comments`
21. `comment_create_bumps_comments_count`
22. `comment_create_on_missing_post_is_404`

Test data is created in code through each stack's own idiom (no shared fixtures). Each test starts from an empty database.
