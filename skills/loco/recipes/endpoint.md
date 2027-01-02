# Recipe: controllers, routes, and responses

```sh
cargo loco generate controller posts index show        # the actions named, no other, + request test:
                                                       # pages at /posts, or JSON under /api
cargo loco generate controller admin/posts index       # src/controllers/admin/posts.rs at /admin/posts
cargo loco generate scaffold post title:string!       # model + migration + CRUD controller, with
                                                       # HTML pages, Inertia pages or JSON (and React
                                                       # pages), whichever the app uses
```

Handlers carry the Rails action names — `index`, `show`, `new`, `create`, `edit`,
`update`, `destroy` — so `path(posts::show, id)` and route names read like
`posts_path` in Rails. The scaffold's controller is written that way.

The generator writes the file **and** draws its routes in `src/routes.rs`. Rust has no
autoloading — hand-wiring a route is how "the handler exists but 404s" happens.

There is no kind flag: the generators look at the app.

## Server-side HTML pages (Tera)

In an app created with `--assets serverside`, `generate scaffold` writes the
pages and all seven actions; read what it wrote before writing your own. For
single pages, `generate controller pages about contact` writes a handler, a route
(`GET /pages/about`) and a template (`assets/views/pages/about.html`) for each.
The handler takes the `ViewEngine` extractor:

```rust
use crate::{models::post::Post, views::posts::PostView};

#[debug_handler]
pub async fn show(
    ViewEngine(v): ViewEngine<TeraView>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::view(&v, "posts/show.html", data!({ "post": PostView::new(&post) }))
}
```

Format text with the built-in Rails view helpers, not hand-written code. In a
template they are filters: `{{ post.created_at | time_ago_in_words }} ago`,
`{{ n | pluralize(word="comment") }}`, `{{ names | to_sentence }}`,
`{{ place | ordinalize }}`, `{{ total | number_with_delimiter }}`,
`{{ views | number_to_human }}`, `{{ a | distance_of_time_in_words(to=b) }}`,
`{{ post.settings | to_json }}` (JSON text, escaped like any other text).
In Rust (mailers, JSON) the same functions live in
`loco_rs::controller::views::helpers`.

### Forms: post, redirect, flash (PRG)

A form post answers with a redirect, never a re-rendered page (a refresh would
resubmit). Carry the outcome across that one redirect with the session
(`auth` feature, `auth.session` configured), Rails' `flash` and
Laravel's `withErrors()->withInput()`:

```rust
use serde::{Deserialize, Serialize};

use crate::models::{post::Post, user::User};

#[derive(FilteredDebug, Deserialize, Serialize, Validate)]
pub struct PostParams {
    #[validate(length(max = 200))]
    pub title: String,
    pub body: String,
}

pub async fn new(ViewEngine(v): ViewEngine<TeraView>) -> Result<Response> {
    format::view(&v, "posts/new.html", data!({}))
}

pub async fn create(
    session: Session,
    CurrentUser(user): CurrentUser<User>,
    Form(params): Form<PostParams>,
) -> Result<Response> {
    match Post::draft(&user, &params.title, &params.body).await {
        Ok(post) => format::render()
            .session(session.flash("notice", "Post created")?)?
            .redirect(&path(show, &post)?),
        Err(orm::Error::Validation(errors)) => format::render()
            .session(session.flash_errors(&errors.into())?.flash_input(&params)?)?
            .redirect(&path(new, ())?),
        Err(e) => Err(e.into()),
    }
}
```

```jinja
{% for kind, msg in flash() %}<div class="flash {{ kind }}">{{ msg }}</div>{% endfor %}
{% for e in field_errors(name="base") %}<p class="error">{{ e }}</p>{% endfor %}
<input name="title" value="{{ old(name="title") }}">
{% for e in field_errors(name="title") %}<p class="error">{{ e }}</p>{% endfor %}
```

- `flash()` is every message (`flash(key="notice")` one); `old(name=, default=)`
  is the submitted value; `field_errors(name=)` is the list of messages. Outside
  a request they are empty, never an error. A handler can take the `Flash`
  extractor instead (`flash.get("notice")`, `.errors(field)`, `.old(field)`).
- Errors that belong to no single field (a struct-level
  `#[validate(schema(..))]` rule, a form that could not be parsed) are under
  `base`, Rails' `errors[:base]`; render them once at the top of the form. A
  real field named `base` shares that list, so do not name one `base`.
- `flash_input` drops secrets the way Rails' `filter_parameters` does: any field
  whose name contains `passw`, `secret`, `token`, `_key`, `crypt`, `salt`,
  `certificate`, `otp`, `ssn`, `cvv`, `cvc`, `card_number` or `apikey`, in any case and at any depth of
  nested objects and arrays. With `logger.filter_parameters` set, that list is
  used instead (`email` is always kept). It needs a struct/object that serializes. Keep the
  form small: the flash cookie holds about 2 KB (over is an error naming the
  method), since it rides along with the session and CSRF cookies.
- A flash is shown once: the first `text/html` response (or Inertia page) that
  is not a redirect consumes it, so it survives redirect chains and JSON/asset requests in between.
  `HEAD` requests and prefetches (`Sec-Purpose: prefetch`, Turbo's hover
  prefetch) do not consume it. A page that shows a flash and flashes again
  passes on only the new messages.
- It lives in its own signed cookie (`<session cookie>_flash`; encrypted too with
  the `auth` feature), so it works on the cookie, database and
  redis stores alike. `session.clear()` / `renew()` drop a flash not yet shown;
  flash after them (`session.clear().flash("notice", "Signed out")?`). It rides
  the `flash` middleware of the default stack; do not remove it
  in `Hooks::middleware`. The `flash()`, `old()` and `field_errors()` functions
  exist in view templates, not in mailer templates.
- Not included: `flash.now` (render-only, no redirect) and `flash.keep`.

## Inertia pages (React)

In an app created with `--assets inertia`, a handler renders a component of
`frontend/src/pages/` and hands it props. `scaffold` writes the controller and
the pages. By hand, copy `src/controllers/greetings.rs` and `Home.tsx`:

```rust
use crate::{controllers::posts::PostParams, models::{post::Post, user::User}, views::posts::PostView};

pub async fn index(inertia: Inertia) -> Result<Response> {
    let posts: Vec<_> = Post::query().all().await?.iter().map(PostView::new).collect();
    inertia.render("posts/Index", data!({ "posts": posts }))   // view structs, never models
}

pub async fn create(
    inertia: Inertia,
    session: Session,
    CurrentUser(user): CurrentUser<User>,
    form: Result<Valid<Json<PostParams>>, Invalid>,            // the client sends JSON
) -> Result<Response> {
    let session = match form {
        Ok(Valid(Json(params))) => {
            Post::draft(&user, &params.title, &params.body).await?;
            session.flash("notice", "Post created")?
        }
        Err(invalid) => invalid.flash_errors(session)?,        // the page's `errors` prop
    };
    inertia.session(session)?.redirect("/posts")
}
```

- Answer a form with a redirect, not a page or a `422`. `inertia.redirect(to)`
  is a `303` after `PUT`/`PATCH`/`DELETE`; `inertia.location(url)` leaves the app.
- Errors of the model: `session.flash_errors(&errors.into())?` for an
  `orm::Error::Validation(errors)`. No `flash_input`: the form keeps its input.
- Shared props: `InertiaConfig::share(key, value)` in `Hooks::after_context`,
  or in one place for a value that depends on the request, such as the current
  user: `AppInertia` in `src/inertia.rs`, which a handler takes in place of
  `Inertia` (`AppInertia(inertia): AppInertia`). Declare both in
  `sharedPageProps` in `frontend/src/types.ts`. `inertia.share(key, value)` in
  the handler is for one page.
- `router.reload({ only: ['posts'] })` gets fewer props; the handler runs in full.
- `cargo test` writes the view types to `frontend/src/bindings/`; run it before
  `npm run build`.

Guide: <https://loco.rs/docs/how-to/build-an-inertia-app>.

## Shape of a controller

```rust
// src/controllers/posts.rs
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{models::{post::Post, user::User}, views::posts::PostView};

#[derive(Debug, Deserialize)]
pub struct PostParams {
    pub title: String,
    pub body: String,
}

pub async fn index(Query(p): Query<PaginationQuery>) -> Result<Response> {
    let page = Post::query().paginate(p.page, p.page_size).await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(Record(post): Record<Post>) -> Result<Response> {
    format::json(PostView::new(&post))
}

pub async fn create(
    CurrentUser(user): CurrentUser<User>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::draft(&user, &params.title, &params.body).await?;
    let location = path(show, &post)?;
    format::render()
        .status(StatusCode::CREATED)
        .header(header::LOCATION, location)
        .json(PostView::new(&post))
}

pub async fn destroy(
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    post.owned_by(&user)?.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
```

Handlers are `pub`: `src/routes.rs` names them.

`owned_by` is a method `generate scaffold` adds to a model that belongs to
`user`: another user's post answers `404`.

`Record(post): Record<Post>` is Rails' `before_action :set_post`: it loads the
row the path's `{id}` names, or answers `404`.

When a handler does not compile and the error is about `Handler`, put
`#[debug_handler(state = AppContext)]` on it: the error then names the argument.

`State`, `Path`, `Json`, `Query`, `Form`, `Multipart`, `RouteSet`, `resources!`,
`format`, `bad_request`, `unauthorized`, `not_found` all come
from `loco_rs::prelude::*`. Do not import them from `axum::` — if you are
reaching into `axum::` in a controller, check the prelude list in
`api-index.md` first.

**Do not block in a handler.** All requests share a few threads, and only an
`.await` frees one. For a blocking library or CPU work:

```rust
let report = tokio::task::spawn_blocking(|| std::fs::read_to_string("report.csv"))
    .await
    .map_err(Error::wrap)??;
```

or a job, when the client does not need the result. In development the log warns
with `this request blocked a server thread` after 250 ms.

## Drawing routes

All routes are drawn in `src/routes.rs`, as in Rails' `config/routes.rb`. Below,
`posts` is the controller above and `comments` has one action:

```rust
// src/controllers/comments.rs
use loco_rs::prelude::*;

use crate::models::{comment::Comment, post::Post};

pub async fn index(Path(post_id): Path<Id<Post>>) -> Result<Response> {
    let count = Comment::filter(Comment::post_id.eq(post_id)).count().await?;
    format::json(data!({ "count": count }))
}
```

```rust
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.root(controllers::posts::index);
    routes.get("/latest", controllers::posts::index).name("latest");

    routes.namespace("api", |api| {
        // The seven Rails actions; the controller must have the ones listed.
        api.resources(
            resources!(controllers::posts, only: [index, show, create, destroy])
                .member(|post| {
                    post.get("preview", controllers::posts::show);
                })
                .nest(resources!(controllers::comments, only: [index])),
        );
    });

    routes.scope("/admin", |admin| {
        admin.layer(RequireAuthentication);
        admin.get("/posts", controllers::posts::index);
    });
}
```

- `namespace("api", ..)` prefixes the path **and** the route names (`api_posts`);
  `scope("/admin", ..)` prefixes the path only.
- Verbs: `get`, `post`, `put`, `patch`, `delete`, `head`, `options`, `any`, and
  `on([Method::PUT, Method::PATCH], path, handler)`. Also `redirect(from, to, status)`
  and `mount(path, router)`.
- A route takes `.name(..)`, `.constraint(..)`, `.defaults(..)` and `.layer(..)`.
  A constraint is a regex the whole decoded value must match; `\d`, `\w` and
  `\s` are ASCII only, as in Ruby. `.subdomain("admin")` answers that subdomain
  only (also on a scope or a resource); `.constraint_fn(|parts| ..)` is any other
  condition on the request.
- Two routes that answer the same request, a repeated name or a malformed path
  stop the boot with one error that lists them all.
- `cargo loco routes` prints the table (`-g posts` filters, `-c posts` picks a
  controller, `--expanded` and `--format json` change the layout).

Path parameters use Axum 0.8 brace syntax: `/{id}`, not `/:id`.

Route problems are found at boot, all of them in one error, each with its
`file:line`: the same verb and path drawn twice, two patterns that match the
same requests, a name taken twice, an axum 0.7 segment (`/:id`, `/*rest`), a
constraint on a parameter the path lacks, a handler whose `Path<i64>`,
`Path<(i64, String)>` or `Record<Post>` the path cannot fill, a last `{param}`
its handler does not read (name it `{_param}` if that is meant). This happens before
`auto_migrate` touches the database. The fields of a `Path<Struct>` cannot be
checked: with a wrong one every request answers 400. Nor can the values of
`path(posts::show, ..)`: a wrong number of them is a 500 at the request that
builds the link, so cover each `path(..)` with a request test.

Logged as warnings: a route that is never reached, and two routes that Rails would try in the other order. `cargo loco routes` and `cargo loco
doctor` print the same report without booting.

How a request finds its route:

- `/x` and `/x/` are one route, drawn and requested. `/x//` is not.
- The most specific route wins, not the first one drawn as in Rails: text over
  `{param}` over `{*glob}`, at the first segment that differs. `/posts/new` is
  reached after `/posts/{id}`.
- If that path has no route for the verb, or its constraints refuse the request,
  the next route that matches gets it, as in Rails: `post("/v/search")` does not
  take `GET /v/search` from `get("/v/{id}")`.
- `/files/{*rest}` next to `/files/{id}` is refused at boot. The slash at the end
  of a glob belongs to its value.
- `Record<Post>` with an integer key reads the number at the front, as Ruby's
  `to_i`: `/posts/1-first-post` is post 1, so links made with `to_param` work.
  `1_0` is post 10, and `1e3` post 1. `Path<i64>` does not: it answers 400.
- An id that is not UTF-8 (`%FF`) answers 400, or 404 when a constraint on it
  refuses it first. `Record` answers 404 for an id with a NUL character (`1%00`).
- Behind a layer that requires sign-in, a wrong verb answers 401 to a visitor who
  has not signed in, not 405.
- `X-HTTP-Method-Override` is ignored; the `_method` form field works.

## Building URLs

Never `format!` a URL to one of your own routes. Name the handler, the way
Rails names a route (`post_path(post)`):

```rust
use crate::controllers::{comments, posts};

// in a handler: the table of the app serving this request
let href = path(posts::show, &post)?;                      // "/api/posts/7"
let href = path(comments::index, [("post_id", 7)])?;       // "/api/posts/7/comments"

// anywhere there is a ctx (a mailer, a worker, a task): no request needed
let href = ctx.path(posts::show, &post)?;                   // "/api/posts/7"
let link = ctx.url_for(posts::show, &post)?;                // "http://localhost:5150/api/posts/7"
```

```html
<a href="{{ path(to='posts::show', id=post.id) }}">{{ post.title }}</a>
```

- The handler is a Rust path, so renaming or deleting it breaks every link to
  it at compile time. The handler must be reachable from where you link
  (`pub async fn show`).
- One param: pass the value (an integer, `&str`, `String`, `Uuid`, an
  `Id<Post>`, or the record itself, `&post`). Several: pass `[(name, value); N]` or a
  `BTreeMap<String, String>`. No params: `()`. A missing or unknown param is
  an `Err`, not a broken URL. Values are percent-encoded; a `{*rest}` param
  keeps its `/`. A value of `.` or `..` (or such a segment, or an empty one,
  inside a `{*rest}` value) is an `Err`: a browser would resolve it to
  another route.
- `url_for` prefixes `ctx.config.server.full_url()`: `server.host` as
  written, so set it to the public URL (`https://example.com`) per
  environment. Only a plain-HTTP loopback host with no port
  (`http://localhost`) gets `server.port` added.
- In Tera, `to` is the handler's name or any `::`-suffix of its full path
  (`posts::show`); every other argument fills the `{param}` of that name, and
  must be a string, an integer or a bool.
  `path(..)` works while a request, a job or a task runs. It gives a path, and
  a mail needs a full URL: build that in Rust with `ctx.url_for` and pass it
  in as a local (see `src/mailers/passwords_mailer.rs`).
- A handler routed at two paths is ambiguous: `path` returns an error naming
  both. Name one with `.name("api_post")` and use
  `ctx.routes.path_named("api_post", id)`.
- `ctx.routes.routes()` is the whole table (`verbs()`, `path()`, `route_name()`, ..).
  The boot fills it in every process (server, worker, `cargo loco task`,
  seeds, the scheduler), right after `Hooks::after_context`, so it is empty
  only inside `Hooks::routes` and `after_context` themselves, and in a
  context made with `AppContext::builder`.

## Responses — never serialize a model

`format::json(user)` on a `User` would put the password hash and API key on the
wire (`#[model]` does not derive `Serialize`, so it does not compile until
someone adds the derive — do not). Render a response type from `src/views/`,
where `scaffold` puts them (the generated `controllers/sessions.rs` keeps its
`UserView` beside the handlers):

```rust
// src/views/posts.rs
use serde::Serialize;
use crate::models::post::Post;

#[derive(Debug, Serialize)]
pub struct PostView {
    pub id: i64,
    pub title: String,
}

impl PostView {
    pub fn new(post: &Post) -> Self {
        Self { id: post.id.into_inner(), title: post.title.clone() }
    }
}
```

### Paginated lists

Loco owns the wire shape for a page. Do not write your own envelope — the
struct with `page`, `page_size`, `total_pages`, `total_items` already exists,
and a hand-rolled one silently changes the response body clients expect.

`PaginationQuery` deserializes straight from the query string with defaults, so
it is an extractor:

```rust
#[debug_handler]
async fn index(Query(p): Query<PaginationQuery>) -> Result<Response> {
    let page = Post::query()
        .order(Post::id.desc())
        .paginate(p.page, p.page_size)
        .await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}
```

`paginate` returns an `orm::Page<Post>` (`items`, `page`, `page_size`,
`total_pages`, `total_items`); `page.map(..)` turns the rows into your view
type and `Pager::from` builds the envelope. The body is:

```json
{ "results": [ ... ], "pagination": { "page": 1, "page_size": 25, "total_pages": 4, "total_items": 87 } }
```

A `page_size` above `server.max_page_size` (100) is lowered to it. For an
endpoint that allows more, take `Query(p): Query<PaginationUpTo<1000>>`. Do not
read a page size or a `limit` from a request in another way: nothing caps it.
For a cursor list, pass the same `p.page_size` to `.keyset(..).limit(..)`.
`paginate` and `limit` called from your own code have no maximum.

When the clients (or a spec) fix other names, such as `posts` and `total`,
derive `Serialize` on a struct of your own and fill it from the same `Page`:
`page.items`, `page.page`, `page.page_size`, `page.total_items`,
`page.total_pages`.

Note it serializes as `pagination`, not `info`. To filter, paginate a filtered
query: `Post::filter(cond).paginate(..)`.

### The `format` helpers

Each returns `Result<Response>`, so a handler ends with one of these and no
`Ok(...)` wrapper:

| Helper | Signature |
|---|---|
| `format::json(t)` | any `T: Serialize` |
| `format::empty()` | 200, no body |
| `format::empty_json()` | `{}` |
| `format::text(&str)` | `text/plain` |
| `format::html(&str)` | `text/html` |
| `format::yaml(&str)` | `application/yaml` |
| `format::redirect(to: &str)` | a redirect response |
| `format::view(&v, key, data)` | render through the view engine |
| `format::template(source, data)` | render a template given as text; it does not escape HTML |

```rust
#[debug_handler]
async fn latest() -> Result<Response> {
    let post = Post::query().order(Post::id.desc()).first().await.or_404()?;
    format::redirect(&path(show, &post)?)
}
```

### When you need a status, header, cookie, or etag

`format::render()` is the builder. Chain the modifiers, then finish with the
same body helpers:

```rust
use crate::{models::post::Post, views::posts::PostView};

async fn show(Record(post): Record<Post>) -> Result<Response> {
    format::render()
        .status(StatusCode::ACCEPTED)
        .header("x-post-id", post.id.to_string())
        .json(PostView::new(&post))
}
```

Available on the builder: `.status()`, `.header()`, `.etag()`, `.cookies()`,
`.session()`,
then a terminal `.json()`, `.text()`, `.html()`, `.empty()`, `.view()`,
`.template()`, `.redirect()`, or `.redirect_with_header_key()`.

Reach for `render()` only when you need one of those; a plain `format::json(..)`
is the normal case.

### Live updates (Turbo Streams)

Rails' `turbo_stream.*` responses and `broadcast_*_to` live in
`loco_rs::controller::turbo`. Do not hand-write `<turbo-stream>` markup, and do
not add a websocket crate just to push HTML.

```rust
use loco_rs::controller::turbo::{Broadcaster, TurboStream, TurboStreamRequest};

use crate::{
    controllers::posts::PostParams,
    models::{post::Post, user::User},
    views::posts::PostView,
};

#[debug_handler]
async fn create(
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    turbo: TurboStreamRequest,
    CurrentUser(user): CurrentUser<User>,
    Form(params): Form<PostParams>,
) -> Result<Response> {
    let post = Post::draft(&user, &params.title, &params.body).await?;
    let stream = TurboStream::prepend("posts", "")
        .render(&v, "posts/_post.html", data!({ "post": PostView::new(&post) }))?;
    Broadcaster::from_store(&ctx.shared_store)?.broadcast("posts", stream.clone());
    if turbo.0 {
        return Ok(stream.into_response());
    }
    format::redirect("/posts")
}
```

- `TurboStream::{append, prepend, replace, update, before, after, remove, refresh}`;
  return several at once with `TurboStreams::new().push(..)`.
- `TurboStreamRequest` (extractor) is `true` when `Accept` includes
  `text/vnd.turbo-stream.html`. Turbo sends that on form submissions.
- Push: insert `Broadcaster::default()` into `ctx.shared_store` in
  `Hooks::after_context`. Serve `Broadcaster::from_store(&ctx.shared_store)?.sse("posts")`
  on a route, and put `<turbo-stream-source src="/streams/posts">` in the page.
  Authorise that route like any other handler.
- Broadcasts stay in one process. Workers only reach browsers when they run in
  the server process, and nothing fans out across several app processes.
- Turbo's JS comes from a CDN `<script type="module">` in the layout. It is not
  vendored.

## One action, HTML or JSON (`respond_to`)

Rails' `respond_to do |format|` is `format::respond_to`. Do not write a second
`/api` controller that repeats the HTML one:

```rust
#[debug_handler]
async fn show(
    Format(respond_to): Format,
    ViewEngine(v): ViewEngine<TeraView>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::respond_to(&respond_to)
        .html(|| format::view(&v, "posts/show.html", data!({ "post": PostView::new(&post) })))
        .json(|| format::json(PostView::new(&post)))
        .render()
}
```

Only the chosen branch runs; a format with no branch is `406`. For `/posts/1.json`
or a JSON prefix such as `/api/v1` over the same routes, enable the middleware in
`config/<env>.yaml` — no extra routes:

```yaml
server:
  middlewares:
    respond_to:
      enable: true
      prefix: /api/v1
      extension: true   # /posts/1.json; off by default
      sign_in_path: /session/new
```

On those paths a redirect answers `{"ok":true,"redirect":to}`, a redirect to
`sign_in_path` answers `401`, and an HTML-only action answers `406`. Pick a
prefix no route uses: the starter mounts routes under `/api`, so `prefix: /api`
hides them. Middleware added after this one sees the unstripped path; never
guard routes by path there.

## Errors

Handlers return `loco_rs::Result<Response>`. Use `?`. A `ModelError` converts
into `Error` automatically, so a model call is just `.await?`.

Return typed errors so the right status comes out:

```rust
use axum::http::HeaderMap;

#[debug_handler]
pub async fn show(Path(title): Path<String>, headers: HeaderMap) -> Result<Response> {
    if title.len() > 100 {
        return bad_request("the title is too long");
    }
    if !headers.contains_key("x-api-key") {
        return unauthorized("no key");
    }
    let Some(post) = Post::find_by(Post::title.eq(&title)).await? else {
        return not_found();
    };
    format::json(PostView::new(&post))
}
```

`Error::string("...")` produces a **500**. Using it for a client error is a bug.
Never `.unwrap()` or `.expect()` in a handler — a panic is a generic 500
whatever went wrong, and a dropped connection if `catch_panic` is off.

### What a bare `?` on a model call already answers

`ModelError` has its own status mapping, so most error handling is *not writing
any*. Know what you get before you add a `match`:

| What the model returns | Status | Body |
|---|---|---|
| `ModelError::EntityNotFound` | **404** | `{"error": "not_found", ...}` |
| `ModelError::EntityAlreadyExists` | **409** | `{"error": "conflict", ...}` |
| `ModelError::Validation(..)` | **422** or **400** | the per-field validation errors; see "What the caller gets" below |
| `ModelError::Jwt`, `Any`, `Message` | **500** | generic; details are not leaked |

An `orm::Error` (or `ModelError::Orm` wrapping one) maps the same way: `NotFound`
is 404, a validation failure is the validation response, `UniqueViolation` and
`Stale` are 409, a callback's `Aborted` is 422, a value the database cannot store
(`InvalidText`, `UnstorableValue`) is 400, `PasswordQueueFull` is 503, anything
else 500. A value too long or out of range for its column (`ValueTooLong`,
`ValueOutOfRange`) is a 500 as in Rails: validate it (`length(maximum = 5)`) to answer 422.

```rust
// The 404 is already correct — there is nothing to add.
let user = User::find(id).await?;
```

**409, not 400, is the default for a duplicate** that reaches the unique index
(a `#[validate(uniqueness)]` rule catches most first, as a validation error). If
your API contract says a conflict must be 400, say so explicitly — `?` will not:

```rust
let post = match Post::draft(&user, "Hello", "World").await {
    Err(orm::Error::UniqueViolation(_)) => return bad_request("that title is taken"),
    other => other?,
};
```

Match a specific variant only when you need a status or message different from
the table. Restating the mapping the framework already applies is the most
common form of redundant error handling in a Loco handler.

### Missing rows: `or_404()`

`find_by(..)` and `.first(..)` return `orm::Result<Option<Post>>`. Do not unwrap
the `Option` by hand; `OrNotFound` (in the prelude) turns `None` into a 404 and
passes a real database error through as a 500:

```rust
let post = Post::find_by(Post::title.eq("Hello")).await.or_404()?;
let user = User::query().first().await?.or_404()?;   // works on a plain Option too
```

Not `.await?.ok_or(Error::NotFound)?`, and not a local `not_found()` helper.

### Your own error types: `HttpError`

An app error enum gets its status by implementing `HttpError`; `?` then
converts it into `loco_rs::Error` (Rails' `rescue_from`, minus the
indirection). `thiserror` writes the `Display` text; add it to the app once
with `cargo add thiserror`:

```rust
use loco_rs::prelude::*;

#[derive(Debug, thiserror::Error)]
pub enum OrderError {
    #[error("order {0} already shipped")]
    Shipped(i64),
    #[error(transparent)]
    Db(#[from] orm::Error),
}

impl HttpError for OrderError {
    fn status(&self) -> StatusCode {
        match self {
            Self::Shipped(_) => StatusCode::CONFLICT,
            Self::Db(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
    // optional: defaults to the status's word ("conflict")
    fn code(&self) -> &str {
        match self {
            Self::Shipped(_) => "order_shipped",
            Self::Db(_) => "internal_server_error",
        }
    }
}
```

The body is the usual `{"error": code, "description": ...}`. `description` is
the `Display` text for a 4xx and is left out for a 5xx, so a database message
never reaches the client (it is logged). Override `description()` to change
that.

The derive macros are always available in `loco-rs`; derive it
instead:

```rust
#[derive(Debug, thiserror::Error, HttpError)]
pub enum OrderError {
    #[error("order {0} already shipped")]
    #[http(status = 409, code = "order_shipped")]
    Shipped(i64),
    #[error(transparent)]
    #[http(status = 500)]
    Db(#[from] orm::Error),
}
```

Every variant needs `#[http(status = ..)]`; `code` and `expose` (show the text
as `description`, default: status below 500) are optional. A variant without
it does not compile, instead of becoming a silent 500. The generated code
names `::loco_rs`, so it only works where the dependency is called `loco-rs`;
behind a renamed dependency or a re-export, implement `HttpError` by hand.

Do not write `impl From<OrderError> for loco_rs::Error` by hand: it conflicts
with the `HttpError` conversion.

### HTML error pages

A browser that hits an error gets `assets/views/errors/<status>.html` when the
app has one (server-side starters ship `404.html` and `500.html`); API
clients still get JSON, byte for byte. The page is chosen when the request's
`Accept` lists `text/html`, the path does not end in `.json`, and
`respond_to` did not mark it JSON, so a browser form post gets the page too.
The template sees `status`, `code`, `description` (absent for a 5xx) and
`request_id`. Keep these pages free of `extends` and custom functions: if one
fails to render, the JSON is sent instead (with a warning in the log, so a
broken `path()` call shows up). Turn pages off with `errors.pages: false`
(`recipes/config.md`).

Which page an *unmatched* URL gets depends on the `fallback` middleware. It
is on by default outside production, and while it is on it answers every
unmatched route with its own page: `errors/404.html` is used only for a
`404` a handler returns (`or_404()`). Set `server.middlewares.fallback.enable:
false` (production leaves it off unless configured) and unmatched routes get
`errors/404.html` too. `Accept` is negotiated by `q`: `text/html` has to
rank at least as high as `application/json` and `*/*`, so
`application/json, text/html;q=0.1` still gets JSON.

Middleware of your own can read the `ErrorInfo` response extension
(`status`, `code`, `description`) on any error response `IntoResponse for
Error` produced.

## Params

Define a params struct, derive `Deserialize`, and extract it.

```rust
use serde::Deserialize;

#[derive(FilteredDebug, Deserialize)]
pub struct ListParams {
    pub page: Option<u64>,
}
```

## Validating input

Wrap the extractor in `Valid`: the body is parsed, then its `validator` rules
run, and the handler only sees a value that passed. Rails' strong params plus
`validates`, Laravel's `FormRequest`.

```rust
use serde::Deserialize;

use crate::{models::{post::Post, user::User}, views::posts::PostView};

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct CreatePost {
    #[validate(custom(function = "loco_rs::validation::not_blank"))]
    pub title: String,
    pub body: String,
    pub author_id: Id<User>,
}

async fn create(Valid(Json(params)): Valid<Json<CreatePost>>) -> Result<Response> {
    let author = User::find(params.author_id).await?;
    let post = Post::draft(&author, &params.title, &params.body).await?;
    format::json(PostView::new(&post))
}
```

`Valid<Json<T>>`, `Valid<Form<T>>` and `Valid<Query<T>>` all work; the inner
extractor decides where the data comes from.

### Rules that need the database

"This title is taken" and "that author exists" cannot be `validator`
attributes: those are synchronous and cannot see the database. Put them in
`ValidateWith` and extract with `ValidWith`:

```rust
impl ValidateWith for CreatePost {
    async fn validate_with(&self, rules: &mut Rules<'_>) -> Result<()> {
        rules.unique("title", Post::title.eq(self.title.clone())).await?;
        rules.exists("author_id", User::id.eq(self.author_id)).await?;
        Ok(())
    }
}

async fn create(ValidWith(Json(params)): ValidWith<Json<CreatePost>>) -> Result<Response> {
    let author = User::find(params.author_id).await?;
    let post = Post::draft(&author, &params.title, &params.body).await?;
    format::json(PostView::new(&post))
}
```

- The `validator` rules run first; the database rules only run when those
  pass, so a blank form costs no query.
- `rules.add("field", error)` records a `ValidationError` from a check of your
  own; `rules.db()` is the connection.
- An update must not collide with itself, and the id is in the path, which a
  body extractor cannot see. Run that rule in the handler:

  ```rust
  let mut rules = Rules::new(&ctx.db);
  rules
      .unique_except("title", Post::title.eq(params.title.clone()), Post::id.eq(id))
      .await?;
  rules.finish()?;
  ```
- `unique` is a courtesy to the caller, not the guarantee: two requests can
  both pass it. **Keep the unique index.** The request that loses the race
  gets `ModelError::EntityAlreadyExists` (`409`) from the insert.
- A hand-written `Post::filter(..).count()` in a handler to check
  uniqueness is the smell this replaces.
- `ValidWith<Json<T>>` on a type without `ValidateWith` does not compile; the
  message says to use `Valid`.

`cargo loco generate scaffold post title:string! slug:string^ category:references`
puts these rules on the model instead: `string!`/`text!` become
`#[validate(presence)]`, `^` becomes `#[validate(uniqueness)]`, and `references`
a required `belongs_to`. The scaffold's `create` and `update` answer with what the
model refused.

### What the caller gets

Set by `errors.validation_response` in `config/<env>.yaml` (`unprocessable_entity`
is the default):

| `validation_response` | Status | Body |
|---|---|---|
| `unprocessable_entity` | **422** | `{"error":"unprocessable_entity","description":"Validation failed","errors":{"title":["can't be blank"]}}` |
| `bad_request` (or `legacy`) | **400** | `{"errors":{"title":[{"code":"not_blank","message":"can't be blank","params":{"value":""}}]}}` |

The same shape answers a failed `#[validate(..)]` rule on a model's write,
so input rules and model rules look alike to a client. A struct-level
(`#[validate(schema(..))]`) failure is keyed `base`. A body that cannot be
parsed at all is not a validation failure: it keeps axum's status, with
`error` and no `errors`. In development the reason is in `debug.exception`.

A rule without a `message` answers in Rails' words (`is too short (minimum is
3 characters)`, `is invalid`); a custom rule without one, with its code.

Model invariants still belong on the model (`#[validate(..)]`, P3). `Valid` is for
the shape of the request; do not restate a model rule on the params struct
unless the caller needs the message before the insert.

One params struct serves `create` and `update` while both take the same fields, as
in the scaffold. Write a second one when a partial update makes them optional.

### HTML forms

An HTML handler should redirect back with the errors, not answer JSON. Take
the extractor as a `Result` and flash the rejection (`auth` feature):

```rust
use crate::{
    controllers::posts::{new, show, PostParams},
    models::{post::Post, user::User},
};

async fn create(
    session: Session,
    CurrentUser(user): CurrentUser<User>,
    form: Result<Valid<Form<PostParams>>, Invalid>,
) -> Result<Response> {
    let Valid(Form(params)) = match form {
        Ok(valid) => valid,
        Err(invalid) => {
            return format::render()
                .session(invalid.flash(session)?)?
                .redirect(&path(new, ())?)
        }
    };
    let post = Post::draft(&user, &params.title, &params.body).await?;
    format::render()
        .session(session.flash("notice", "Post created")?)?
        .redirect(&path(show, &post)?)
}
```

`Invalid::flash` is `flash_errors` plus `flash_input` (see "Forms: post,
redirect, flash" above), so the page shows `field_errors(name="title")` and
refills `old(name="title")`. A form that could not be parsed flashes one
`base` error. A database rule that could not be checked is returned as the
error it is (`500`), not flashed.

## Check your work

```sh
cargo loco routes      # every route actually registered
```

If your handler is not listed, it was never wired into `src/routes.rs`.
