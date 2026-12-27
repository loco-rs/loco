# Newcomer run 1: a blog from the docs only

**Date:** 2026-12-19.
**App:** `loco new --name blog --db sqlite --bg async --assets none`, from this branch's `loco-new`, pointed at this checkout with `LOCO_DEV_MODE_PATH`.
**Sources used:** the docs site (`website/src/content/docs`), `skills/loco`, and loco-orm's guide where the site links to it.

**Not a fresh session.** This run was done by a session that had already worked on this repository, including the docs. Gaps that someone new would hit, and that I stepped over without noticing, are not in this list. A truly fresh run (run 2) is still worth doing.

## What was built

| Piece | How |
|---|---|
| users, sign-up, log-in | the starter's auth suite (unchanged) |
| posts | `generate scaffold posts title:string! content:text! user:references`, plus author-only update and delete (403 for anyone else) |
| comments | `generate model comments body:text! post:references user:references`, plus a hand-written controller: `GET` and `POST /api/posts/{id}/comments` |
| tags | `generate model tags name:string^`, `generate migration CreateJoinTablePostsAndTags`, `#[has_and_belongs_to_many]` on both models, `POST /api/posts/{id}/tags`, `GET /api/posts/{id}/tags`, `GET /api/tags/{name}/posts` |
| background job | `generate worker comment_notifier`: on a new comment, it emails the post's author (not when the author comments) |
| mailer | `generate mailer comment_mailer`, with a `new_comment` email |
| tests | 7 request tests (auth required, 422 on a blank title, author-only edit and delete, comment email, tags), 2 worker tests, 1 many-to-many model test, plus the starter's 32 |

Result: `cargo test` passed 42 of 42, twice in a row (the second run checks that the per-binary SQLite file does not leak state between runs). `cargo clippy --all-targets -- -D warnings` was clean. `cargo loco start` served `/_ping` and the new routes.

## Doc problems (fixed in this branch)

1. **your-first-app.md**, "What you built": it says the reader hit two built-in endpoints (`/api`, `/_ping`), but the page only hits `/_ping`, and `/api` is not an endpoint.
2. **the-tour.md**: the `Comment` model snippet shows `#[model(crate = loco_rs::orm)]` with explicit `created_at`/`updated_at` fields. The generator now writes `#[model(crate = loco_rs::orm, timestamps)]` without them, so the page doesn't match the file it tells you to open. The page now shows the generated form and says what `timestamps` means.
3. **the-tour.md**: both `routes()` snippets use `.add("/", get(list))`. With the current router this prints a note at boot and in `cargo loco routes` ("routes have no handler identity, so path() cannot build their URLs"). The generated controllers use `.get("/", list)`. The snippets now use verb methods. The `posts` snippet also dropped the scaffold's `PATCH` route, which is now back.
4. **add-model.md**: same model-snippet drift as 2. The page also said a generated app's tests snapshot whole models. They don't: the generated tests snapshot only the fields they check, and say why.
5. **Many-to-many is missing from the site.** Nothing on the docs site shows `has_and_belongs_to_many`, `push` or `related`. I had to go to loco-orm's guide. add-model.md now has a "Link two models many-to-many" section: generator commands, declaring the relation on both models, then link, read, query by tag, and unlink. Each claim in it is checked by a test in the blog app.
6. **loco-orm guide, associations-loading.md**: the habtm paragraph says `attach` and `detach` write the join rows. No such methods exist. Its own example uses `assoc(..).push` and `assoc(..).delete`, and the text now says that.
7. **send-email.md**: step 1 is `cargo loco generate mailer auth`, but every app with a database already has an `auth` mailer, so following the page literally collides with the starter. The page now generates `notifications`, and it says how to add a second email to a mailer (the usual next step; the page never covered it).
8. **send-email.md**: "a worker process must be running to actually send anything". That is true for `BackgroundQueue` only. With `--bg async`, which the tutorials use, mail goes out from the server process.
9. **reference/errors.md**: model and ORM validation failures were listed as **400** with the 1.x body. They are **422** with `{"error":"unprocessable_entity", ...}`; the blog test `a_blank_title_is_rejected` confirms it. 400 is opt-in with `errors.validation_response: bad_request`. handle-errors.md and query-pagination.md repeated the 400; both are fixed.
10. **validate-requests.md**: "Without the block (an app upgraded from 1.x), the status is 400". This is wrong: the default (`ValidationResponse::default()`) is `unprocessable_entity`. Getting 400 needs `validation_response: bad_request` (or `legacy`).
11. **request-tests.md** only shows `loco_rs::testing::prelude::request::<App, _, _>`. The generated app's tests use `crate::support::request` and `crate::support::boot_test` (`tests/support/mod.rs`, one SQLite file per test binary, or a PostgreSQL database per test), plus `init_user_login` and `auth_header` from `prepare_data.rs`. The page didn't mention any of them, so you can't tell which to copy. It now has a paragraph and an example, and the example passes in the blog app.
12. The same `.add(uri, get(handler))` style was in skills/loco `recipes/endpoint.md` (which recommends `.get` a few lines later), `recipes/middleware.md`, and the site's oauth-sign-in, verify-webhooks and live-updates pages. All now use verb methods. skills/loco `recipes/model-and-migration.md` has the same model-snippet drift as 2. The template copy under `loco-new/base_template/.claude/skills/loco/` is kept identical.

## Library problems

Fixed in this branch (loco-rs `src/`):

- **Email subjects kept the newline that ends `subject.t`.** Every generated template ends with one, so every subject was `"...\n"`. lettre then encodes the header (`Subject: =?utf-8?b?...?=`), and a test looking for the subject text fails. `Template::render` now trims the subject (`src/mailer/template.rs`). A new test was added, and four snapshots that recorded the `\n` were updated.
- **The built-in `/_ping`, `/_health` and `/_readiness` routes were registered with `.add(uri, get(..))`.** So every app printed the "3 routes have no handler identity" note at boot and in `cargo loco routes`, about routes the app didn't write (`src/controller/monitoring.rs`). They now use `.get(..)`.

For the coordinator (in loco-gen or the starter template, outside what I edit):

- **The scaffold's `update` and `remove` check only that a JWT is present, not who owns the row.** `create` stores `user_id` from the token, but any signed-in user can then edit or delete anyone's post. Either generate an ownership check when the scaffold has a `user:references` field, or say on the generators page that you must add one.
- **The starter's `truncate` hook lists only `User`, and the generators never add new models to it.** After `generate model`, the hook silently stops clearing your tables, and once a child table has a foreign key to `users`, truncating `users` alone fails. Hooks.md says the default hook "empties every table", but the starter overrides it. Either generate the hook with every model (children first) or drop the override.
- **`generate worker` prints "Run with `cargo loco start --worker`" even in a `BackgroundAsync` app**, where that isn't needed.
- **`generate scaffold` writes no request test.** The tour says it generates "tests"; it writes only the model test.
- **Join tables have no model, so there is no typed way to clear one in `truncate`.** I used `raw::execute("DELETE FROM posts_tags")`.
- **`cargo loco db migrate` in development prints every SQL statement at DEBUG**, with ANSI colours, about 15 lines per migration. The useful "migration finished" lines are hard to find.

## Compiler errors

I hit two, and both read well:

- A missing `use loco_rs::controller::ErrorDetail;`. It was my mistake: handle-errors.md shows the import.
- A missing field in the generated worker test after changing `WorkerArgs`. That's expected after editing the args.

No `#[model]` or relation macro error came up. The habtm declarations, `assoc(..).push`, `related(..)`, `joins(..)` and `.set(Model::col, v)` compiled the first time.
