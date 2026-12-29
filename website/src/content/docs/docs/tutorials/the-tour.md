---
title: The Tour
description: "A faster, end-to-end walkthrough: a model with a relation, a hand-wired controller route, a background job, and a task — in one sitting."
sidebar:
  order: 2
---

This tour moves faster than [Your First App](/docs/tutorials/your-first-app) and assumes you've already installed `loco` and generated at least one app. In one pass, you'll touch the four pieces that make up almost every Loco feature: **models**, **controllers**, **jobs**, and **tasks**. Each section links to the reference page that documents its full surface — this page only shows you the working path.

## Set up

```sh
loco new tour_app --db sqlite --bg async --assets none
cd tour_app
```

<div class="infobox">
Picking a database (<code>--db sqlite</code>) also gives this app sign-in by email and password and a password reset, with <code>routes.layer(RequireAuthentication)</code> in <code>src/routes.rs</code> closing every route that is not listed as open. That is covered separately in <a href="/docs/tutorials/saas-with-auth">Build a small authenticated app</a>. This tour ignores it and builds its own resources alongside it.
</div>

## Models and controllers: a scaffold, and a plain model with a relation

Generate a `posts` scaffold — model, migration, views, CRUD controller, and tests in one step (without authentication):

```sh
$ cargo loco generate scaffold post title:string! content:text --no-auth
```

Now generate a `comments` **model only** (no controller yet — you'll hand-write that one) that belongs to a post, using the `references` field type:

```sh
$ cargo loco generate model comment content:text post:references
```

Each command writes a migration into `src/migrations/` and lists it in `src/migrations/mod.rs`; neither one touches the database. Apply both:

```sh
$ cargo loco db migrate
```

Open the comments migration and you'll see the relation as a plain data description, not hand-rolled SQL:

```rust
// src/migrations/mYYYYMMDD_HHMMSS_create_comments.rs
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
            t.text("content").null();
            t.references("post_id", "posts").foreign_key(true);
            t.timestamps();
        });
    }
}
```

`post:references` became a required `post_id` column with a foreign key to `posts`. There is one `change`, not an `up`/`down` pair: the migrator works out how to reverse it. The model side is just as direct. `src/models/comment.rs` is a plain struct, and that struct *is* the model — there's no generated entity layer behind it:

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(post: Post)] // adds `pub post_id: Id<Post>`
pub struct Comment {
    pub id: Id<Comment>,
    pub content: Option<String>,
}
```

`timestamps` in `#[model(..)]` stands for the `created_at` and `updated_at` columns `t.timestamps()` made; the model keeps them up to date and you read them as `comment.created_at`. The generator also added the `#[has_many(..)]` line to `Post`, so the relation exists from both sides:

```rust
// src/models/post.rs
#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[has_many(comments: crate::models::comment::Comment)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
}
```

See [Schema & ColType DSL](/docs/reference/schema-dsl) for every column type a migration supports.

## Controllers: a generated one, and one you wire by hand

`posts` already has a full CRUD controller from its scaffold. `comments` only has a model so far — `scaffold` generates model *and* controller together, while `model` only builds the data layer. Reach for `controller` when you already have a model and just need a thin API on top:

```sh
$ cargo loco generate controller comments index --no-auth
```

This stubs the `index` action you name, returning an empty body — it has no idea about your model's columns. First write what a comment looks like on the wire, in `src/views/comments.rs`, and add `pub mod comments;` to `src/views/mod.rs`:

```rust
use serde::Serialize;

use crate::models::comment::Comment;

/// What a comment looks like on the wire — the model itself is never serialized.
#[derive(Serialize)]
pub struct CommentView {
    pub id: i64,
    pub post_id: i64,
    pub content: Option<String>,
}

impl CommentView {
    pub fn new(comment: &Comment) -> Self {
        Self {
            id: comment.id.into_inner(),
            post_id: comment.post_id.into_inner(),
            content: comment.content.clone(),
        }
    }
}
```

Then replace `src/controllers/comments.rs` entirely with a small, purpose-built API: comments can only be **added** through a shallow route, and **listed** through a nested route under their post — never fetched singly, updated, or deleted:

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{models::comment::Comment, views::comments::CommentView};

#[derive(Deserialize)]
pub struct CommentParams {
    pub content: Option<String>,
    pub post_id: i64,
}

pub async fn create(Json(params): Json<CommentParams>) -> Result<Response> {
    let comment = Comment::new()
        .set(Comment::content, params.content)
        .set(Comment::post_id, Id::new(params.post_id))
        .create()
        .await?;

    format::render()
        .status(StatusCode::CREATED)
        .json(CommentView::new(&comment))
}
```

Now add the nested read on the `posts` side. In `src/controllers/posts.rs` (generated by the scaffold), replace the `use crate::{..}` line:

```rust
use crate::{
    models::{comment::Comment, post::Post},
    views::{comments::CommentView, posts::PostView},
};
```

and add a handler that loads a post's comments at the end of the file:

```rust
// `Record` loads the post the path's `{id}` names, or answers 404.
pub async fn comments_for_post(Record(post): Record<Post>) -> Result<Response> {
    let comments = Comment::filter(Comment::post_id.eq(post.id))
        .order(Comment::id)
        .all()
        .await?;

    format::json(comments.iter().map(CommentView::new).collect::<Vec<_>>())
}
```

The generated `tests/requests/comments.rs` tests the `index` you just removed; delete it, with its `mod` line in `tests/requests/mod.rs`.

Then draw the routes in `src/routes.rs`. Replace the two `allow_unauthenticated` blocks the generators wrote for `posts` and `comments` with one:

```rust no-syntax-check="routes to the handlers that `generate scaffold` wrote"
pub fn draw(routes: &mut RouteSet) {
    routes.allow_unauthenticated(|routes| {
        routes.namespace("api", |api| {
            api.resources(resources!(controllers::posts, except: [new, edit]));
            api.post("/comments", controllers::comments::create);
            api.get(
                "/posts/{id}/comments",
                controllers::posts::comments_for_post,
            );
        });
    });
    routes.layer(RequireAuthentication);
    // ... the auth routes
}
```

Try it:

```sh
cargo loco start
```

```sh
$ curl -X POST -H "Content-Type: application/json" -d '{"title":"Tour post","content":"hi"}' localhost:5150/api/posts
{"id":1,...}

$ curl -X POST -H "Content-Type: application/json" -d '{"content":"nice post","post_id":1}' localhost:5150/api/comments
{"id":1,...}

$ curl localhost:5150/api/posts/1/comments
[{"id":1,"post_id":1,"content":"nice post"}]
```

## Jobs: do something in the background

Generate a job; it registers itself in `Hooks::jobs`:

```sh
$ cargo loco generate job announce_post
```

A model can be the job's argument. Edit `src/jobs/announce_post_job.rs`:

```rust
use loco_rs::prelude::*;

use crate::models::post::Post;

pub struct AnnouncePostJob;

impl Job for AnnouncePostJob {
    type Args = Post;

    async fn perform(_ctx: &AppContext, post: Post) -> Result<()> {
        println!("new post {}", post.id.into_inner());
        Ok(())
    }
}
```

The generated test in `tests/jobs/announce_post_job.rs` passes the arguments you just removed. Replace it with one that passes a post:

```rust
use loco_rs::testing::prelude::*;
use tour_app::{app::App, jobs::announce_post_job::AnnouncePostJob, models::post::Post};

#[tokio::test]
async fn announces_a_post() -> Result<()> {
    let app = boot_test::<App>().await?;
    let post = app.fixture::<Post>("one").await?;

    app.scope(AnnouncePostJob::perform_later(&app.ctx, &post))
        .await?;
    app.perform_enqueued_jobs().await?;

    app.assert_performed_jobs(1);
    Ok(())
}
```

`one` is a row of `tests/fixtures/posts.yml`, which the scaffold wrote.

Now queue the job from `create` in `src/controllers/posts.rs`, right after the post is inserted. The handler takes the `ctx` argument for it. `PostParams` is there already:

```rust
#[derive(Deserialize)]
pub struct PostParams {
    pub title: String,
    pub content: Option<String>,
}

pub async fn create(
    State(ctx): State<AppContext>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::new()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .create()
        .await?;

    crate::jobs::announce_post_job::AnnouncePostJob::perform_later(&ctx, &post).await?;

    let location = path(show, &post)?;
    format::render()
        .status(StatusCode::CREATED)
        .header(header::LOCATION, location)
        .json(PostView::new(&post))
}
```

Because you generated this app with `--bg async`, `workers.mode` in `config/development.yaml` is `BackgroundAsync`: the job runs in-process, with no worker to start. Restart with `cargo loco start` and create a second post:

```sh
$ curl -X POST -H "Content-Type: application/json" -d '{"title":"Second post","content":"hi"}' localhost:5150/api/posts
{"id":2,...}
```

The server's terminal shows `new post 2`.

For a real deployment you'd move to a Redis-, Postgres- or SQLite-backed queue and run `cargo loco start --worker`; see [Add a background job](/docs/how-to/add-worker).

## Tasks: a one-off, run from the CLI

Generate a task:

```sh
$ cargo loco generate task posts_report
```

Edit `src/tasks/posts_report.rs`:

```rust
use loco_rs::prelude::*;

use crate::models::post::Post;

pub struct PostsReport;
impl Task for PostsReport {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "posts_report".to_string(),
            detail: "Print every post's title".to_string(),
        }
    }
    async fn run(&self, _ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        let posts = Post::query().all().await?;
        for post in &posts {
            println!("- {}", post.title);
        }
        println!("done: {} posts", posts.len());
        Ok(())
    }
}
```

List and run it:

```sh
$ cargo loco task
posts_report                  [Print every post's title]
user:create                   [Create a user who can sign in. ...]
user:delete                   [...]

$ cargo loco task posts_report
  SQL (0.2ms) SELECT 1 FROM sqlite_master WHERE type = '[FILTERED]' AND name = ?  [["name", "seaql_migrations"]]
  Post Load (0.4ms) SELECT "posts"."id", "posts"."title", "posts"."content", "posts"."created_at", "posts"."updated_at" FROM "posts" ↳ src/tasks/posts_report.rs:14
- Tour post
- Second post
done: 2 posts
```

The first lines are the log of a development app: each statement with its time and, for yours, the line that sent it. The first one looks for a database of Loco 1.x. `LOG_LEVEL=info cargo loco task posts_report` leaves them out.

Tasks are compiled into your app binary and are environment-aware (`LOCO_ACTOR=you cargo loco task posts_report -e production --write` runs it against the production config) — a safer alternative to ad-hoc SQL against a live database. Tasks can also be triggered on a schedule; see [Write a one-off task](/docs/how-to/write-task) and [Schedule recurring jobs](/docs/how-to/schedule-jobs).

## See everything you just wired

```sh
$ cargo loco routes
```

lists every route across every controller — the scaffolded `posts` CRUD, the hand-written `comments` route, the nested `posts/{id}/comments` route you added by hand, the `/api/session` and `/api/passwords` routes that came with the database, and the ones Loco adds itself: the monitoring endpoints and the jobs page at `/_loco/jobs`.

`cargo test` runs the tests the generators wrote, and the one you changed.

## Next

- [Build a small authenticated app](/docs/tutorials/saas-with-auth) — use that sign-in for real: create a user, sign in, and protect a resource.
- [Add a model](/docs/how-to/add-model) and [Generators & field types](/docs/reference/generators) — the full field-type mini-language you saw a slice of here.
- [Schema & ColType DSL](/docs/reference/schema-dsl) — every column type the migration DSL supports.
- [Add a background job](/docs/how-to/add-worker), [Write a one-off task](/docs/how-to/write-task), [Schedule recurring jobs](/docs/how-to/schedule-jobs) — the full picture behind this tour's job and task sections.
