---
title: The Tour
description: "A faster, end-to-end walkthrough: a model with a relation, a hand-wired controller route, a background worker, and a task — in one sitting."
sidebar:
  order: 2
---

This tour moves faster than [Your First App](/docs/tutorials/your-first-app) and assumes you've already installed `loco` and generated at least one app. In one pass, you'll touch the four pieces that make up almost every Loco feature: **models**, **controllers**, **workers**, and **tasks**. Each section links to the reference page that documents its full surface — this page only shows you the working path.

## Set up

```sh
loco new --name tour_app --db sqlite --bg async --assets none
cd tour_app
```

<div class="infobox">
Picking a database (<code>--db sqlite</code>) also gives this app a ready-made authentication suite at <code>/api/auth/*</code> — that's covered separately in <a href="/docs/tutorials/saas-with-auth">Build a small authenticated app</a>. This tour ignores it and builds its own resources alongside it.
</div>

## Models and controllers: a scaffold, and a plain model with a relation

Generate a `posts` scaffold — model, migration, DTOs, CRUD controller, and tests in one step (without authentication):

```sh
$ cargo loco generate scaffold posts title:string! content:text --no-auth
```

Now generate a `comments` **model only** (no controller yet — you'll hand-write that one) that belongs to a post, using the `references` field type:

```sh
$ cargo loco generate model comments content:text post:references
```

Each command writes a migration into `src/migrations/` and lists it in `src/migrations/mod.rs`; neither one touches the database. Apply both:

```sh
$ cargo loco db migrate
```

Open the comments migration and you'll see the relation as a plain data description, not hand-rolled SQL:

```rust
// src/migrations/mYYYYMMDD_HHMMSS_comments.rs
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

`post:references` became a required `post_id` column with a foreign key to `posts`. There is one `change`, not an `up`/`down` pair: the migrator works out how to reverse it. The model side is just as direct. `src/models/comments.rs` is a plain struct, and that struct *is* the model — there's no generated entity layer behind it:

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub content: Option<String>,
}
```

`timestamps` in `#[model(..)]` stands for the `created_at` and `updated_at` columns `t.timestamps()` made; the model keeps them up to date and you read them as `comment.created_at`. The generator also added `#[has_many(comments: crate::models::comments::Comment)]` to `Post`, so the relation exists from both sides. See [Schema & ColType DSL](/docs/reference/schema-dsl) for every column type a migration supports.

## Controllers: a generated one, and one you wire by hand

`posts` already has a full CRUD controller from its scaffold. `comments` only has a model so far — `scaffold` generates model *and* controller together, while `model` only builds the data layer. Reach for `controller` when you already have a model and just need a thin API on top:

```sh
$ cargo loco generate controller comments
```

With no action names given, this stubs a single `index` action returning an empty body — it has no idea about your model's columns. Replace `src/controllers/comments.rs` entirely with a small, purpose-built API: comments can only be **added** through a shallow route, and **listed** through a nested route under their post — never fetched singly, updated, or deleted:

```rust
#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::comments::Comment;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Params {
    pub content: Option<String>,
    pub post_id: i64,
}

/// What a comment looks like on the wire — the model itself is never serialized.
#[derive(Serialize)]
pub struct CommentResponse {
    pub id: i64,
    pub post_id: i64,
    pub content: Option<String>,
}

impl From<Comment> for CommentResponse {
    fn from(c: Comment) -> Self {
        Self {
            id: c.id.into_inner(),
            post_id: c.post_id.into_inner(),
            content: c.content,
        }
    }
}

async fn create(State(ctx): State<AppContext>, Json(params): Json<Params>) -> Result<Response> {
    let item = Comment::new()
        .set(Comment::content, params.content)
        .set(Comment::post_id, Id::new(params.post_id))
        .create(&ctx.db)
        .await?;

    Ok((StatusCode::CREATED, Json(CommentResponse::from(item))).into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/comments")
        .post("/", create)
}
```

Now add the nested read on the `posts` side. In `src/controllers/posts.rs` (generated by the scaffold), add a route and a handler that loads a post's comments:

```rust
// add to the existing imports
use crate::{controllers::comments::CommentResponse, models::comments::Comment};

async fn comments_for_post(
    Path(id): Path<i64>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    // A missing post is an `Err(NotFound)`, which `?` turns into a 404.
    let post = Post::find(Id::new(id), &ctx.db).await?;
    let comments = Comment::filter(Comment::post_id.eq(post.id))
        .order(Comment::id)
        .all(&ctx.db)
        .await?;

    format::json(comments.into_iter().map(CommentResponse::from).collect::<Vec<_>>())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .get("/", list)
        .post("/", create)
        .get("/{id}", get_one)
        .put("/{id}", update)
        .patch("/{id}", update)
        .delete("/{id}", remove)
        .get("/{id}/comments", comments_for_post)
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

## Workers: do something in the background

Generate a worker and see it register itself in `src/app.rs`:

```sh
$ cargo loco generate worker notifier
```

```
added: "src/workers/notifier.rs"
injected: "src/workers/mod.rs"
injected: "src/app.rs"
```

The generated struct is always plainly named `Worker`, namespaced by its own module (`workers::notifier::Worker`) — that's how you'll refer to it. Edit `src/workers/notifier.rs`'s `WorkerArgs` and `perform`:

```rust
#[derive(Deserialize, Debug, Serialize)]
pub struct WorkerArgs {
    pub post_id: i64,
}

#[async_trait]
impl BackgroundWorker<WorkerArgs> for Worker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }
    async fn perform(&self, args: WorkerArgs) -> Result<()> {
        println!("new comment/notification for post {}", args.post_id);
        Ok(())
    }
}
```

Now enqueue it from `create` in `src/controllers/posts.rs`, right after the post is inserted:

```rust
#[debug_handler]
async fn create(State(ctx): State<AppContext>, Json(params): Json<CreatePost>) -> Result<Response> {
    let item = Post::new()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .create(&ctx.db)
        .await?;

    crate::workers::notifier::Worker::perform_later(
        &ctx,
        crate::workers::notifier::WorkerArgs { post_id: item.id.into_inner() },
    )
    .await?;

    Ok((StatusCode::CREATED, Json(PostDto::from(item))).into_response())
}
```

Because you generated this app with `--bg async`, `workers.mode` in `config/development.yaml` is `BackgroundAsync` — the job runs in-process, no extra `--worker` process needed. Restart with `cargo loco start`, `POST` a new post, and watch the worker's `println!` appear in the same terminal.

Async-in-process is a development convenience. For a real deployment you'd typically move to a Redis-, Postgres-, or SQLite-backed queue and run workers as their own process(es) with `cargo loco start --worker`; see [Add a background worker](/docs/how-to/add-worker) for the async-vs-queue tradeoff.

## Tasks: a one-off, run from the CLI

Generate a task:

```sh
$ cargo loco generate task posts_report
```

Edit `src/tasks/posts_report.rs`:

```rust
use loco_rs::prelude::*;

use crate::models::posts::Post;

pub struct PostsReport;
#[async_trait]
impl Task for PostsReport {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "posts_report".to_string(),
            detail: "Print every post's title".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, _vars: &task::Vars) -> Result<()> {
        let posts = Post::query().all(&app_context.db).await?;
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
posts_report        [Print every post's title]

$ cargo loco task posts_report
- Tour post
done: 1 posts
```

Tasks are compiled into your app binary and are environment-aware (`cargo loco task posts_report -e production` runs against production config) — a safer alternative to ad-hoc SQL against a live database. Tasks can also be triggered on a schedule; see [Write a one-off task](/docs/how-to/write-task) and [Schedule recurring jobs](/docs/how-to/schedule-jobs).

## See everything you just wired

```sh
$ cargo loco routes
```

lists every route across every controller — the scaffolded `posts` CRUD, the hand-written `comments` routes, the nested `posts/{id}/comments` route you added by hand, and the `/api/auth/*` suite that came bundled with the database.

## Next

- [Build a small authenticated app](/docs/tutorials/saas-with-auth) — use that bundled auth suite for real: register, log in, and protect a route with a JWT.
- [Add a model](/docs/how-to/add-model) and [Generators & field types](/docs/reference/generators) — the full field-type mini-language you saw a slice of here.
- [Schema & ColType DSL](/docs/reference/schema-dsl) — every column type the migration DSL supports.
- [Add a background worker](/docs/how-to/add-worker), [Write a one-off task](/docs/how-to/write-task), [Schedule recurring jobs](/docs/how-to/schedule-jobs) — the full picture behind this tour's background-job and task sections.
