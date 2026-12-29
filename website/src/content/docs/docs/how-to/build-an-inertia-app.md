---
title: Build an Inertia app
description: React pages rendered by Loco controllers through Inertia, with forms, validation errors, shared props, partial reloads and request tests, and no JSON API or client-side router.
sidebar:
  order: 18
---

**Goal:** an app whose pages are React components and whose routes, controllers and validation stay in Rust. A controller renders a page component by name and hands it props, the way it would render a template. [Inertia](https://inertiajs.com) does the part in between, so there is no JSON API to design and no client-side router.

This assumes you have Rust, Node 22 or newer and the `loco` command (`cargo install loco`). For a frontend that talks to a JSON API instead, see [Build a typed React SPA](/docs/how-to/build-a-spa).

## 1. Create the app

```sh
loco new myapp --db sqlite --bg async --assets inertia
cd myapp
```

In the wizard, this is **Saas App with Inertia**, or **Advanced** and then **Inertia**. With a database you also get sign-in and password reset pages.

Build the frontend, then start the app:

```sh
cd frontend
npm install
npm run build
cd ..
cargo loco start
```

Open <http://localhost:5150>. The page has a form: send it one letter and it shows a validation error, send it a name and it greets you.

While you work on pages, leave `cargo loco start` running and start Vite in a second terminal:

```sh
cd frontend
npm run dev
```

Open <http://localhost:5173> instead. A change to a component shows up without a reload. Vite passes everything but the sources on to the app; it reads the app's port from `PORT`, as the app does.

## 2. How a page is rendered

The handler, in `src/controllers/greetings.rs`:

```rust
// src/controllers/greetings.rs
use loco_rs::prelude::*;

pub async fn index(State(ctx): State<AppContext>, inertia: Inertia) -> Result<Response> {
    inertia.render("Home", data!({ "server_time": ctx.clock.now() }))
}
```

In an app with a database the generated one takes `AppInertia(inertia): AppInertia` instead: `Inertia` with the [props every page gets](#5-shared-props).

The route, in `src/routes.rs`:

```rust
routes.allow_unauthenticated(|routes| {
    routes.root(controllers::greetings::index);
});
```

`allow_unauthenticated` is there because an app with a database requires a signed-in user everywhere else. With `--db none` the route stands on its own.

`"Home"` is `frontend/src/pages/Home.tsx`, and `"posts/Index"` would be `frontend/src/pages/posts/Index.tsx`. The component gets the props:

```tsx
interface Props {
  server_time: string
}

export default function Home({ server_time }: Props) {
```

The first visit gets HTML with the props in it. After that, a `<Link href="..">` asks for the next page as JSON and swaps the component without a reload.

Props are sent to the browser, so give `render` a view struct or `data!`, never a model.

## 3. A form with validation errors

The rules are on the struct the form is read into:

```rust
use serde::Deserialize;

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct GreetingParams {
    #[validate(length(min = 2, max = 50, message = "must be 2 to 50 characters long"))]
    pub name: String,
}
```

The handler always answers with a redirect. What happened travels along in the session, and the page it leads to shows it:

```rust
pub async fn create(
    inertia: Inertia,
    session: Session,
    form: Result<Valid<Json<GreetingParams>>, Invalid>,
) -> Result<Response> {
    let session = match form {
        Ok(Valid(Json(params))) => session.flash("notice", format!("Hello, {}!", params.name))?,
        Err(invalid) => invalid.flash_errors(session)?,
    };
    inertia.session(session)?.redirect("/")
}
```

Its route goes next to the other one:

```rust
routes.post("/greetings", controllers::greetings::create);
```

- The argument is a `Result`, so an invalid form reaches the handler.
- `Json`, because the client sends forms as JSON.
- `flash_errors` puts the first message of each field in the page's `errors` prop. `errors` is always there, and `{}` when nothing is wrong.
- `session.flash` puts a message in the page's `flash`. Both are shown once.
- Give `session` to `inertia`, or nothing is saved.

In the component, `useForm` holds the input, sends it, and has the errors:

```tsx
export default function Home({ server_time }: Props) {
  const { flash } = usePage()
  const form = useForm({ name: '' })

  function submit(event: FormEvent) {
    event.preventDefault()
    form.post('/greetings', { onSuccess: () => form.reset() })
  }
```

```tsx
{flash.notice && <p role="status">{flash.notice}</p>}
<form onSubmit={submit}>
  <label>
    Your name{' '}
    <input
      value={form.data.name}
      onChange={(event) => form.setData('name', event.target.value)}
    />
  </label>{' '}
  <button disabled={form.processing}>Greet me</button>
  {form.errors.name && <p role="alert">{form.errors.name}</p>}
</form>
```

The input keeps its text after an error, because the component stays on the page. The flash keys a page may read are typed in `frontend/src/types.ts`; add yours there.

When the model does the validation, flash its errors the same way. This is what the [scaffold](#8-generate-the-pages-of-a-model) writes:

```rust
use loco_rs::prelude::*;

use crate::{controllers::posts::show, models::post::Post};

pub async fn new(inertia: Inertia) -> Result<Response> {
    inertia.render("posts/New", data!({}))
}

pub async fn create(inertia: Inertia, session: Session) -> Result<Response> {
    let created = Post::new().set(Post::title, "").create().await;
    let (session, to) = match created {
        Ok(post) => (session.flash("notice", "Post was created.")?, path(show, &post)?),
        Err(orm::Error::Validation(errors)) => {
            (session.flash_errors(&errors.into())?, path(new, ())?)
        }
        Err(err) => return Err(err.into()),
    };
    inertia.session(session)?.redirect(&to)
}
```

See [Validate requests](/docs/how-to/validate-requests) for the rules themselves.

### CSRF

Nothing to do. The generated config turns on [forgery protection](/docs/how-to/forgery-protection), which refuses a form another site sends. If you set `mode: token`, the app leaves the token in the `XSRF-TOKEN` cookie and the Inertia client sends it back by itself.

## 4. Add a page

A page is a handler, a route and a component. Create `src/controllers/about.rs`:

```rust
// src/controllers/about.rs
use loco_rs::prelude::*;

pub async fn index(inertia: Inertia) -> Result<Response> {
    inertia.render("About", data!({ "version": env!("CARGO_PKG_VERSION") }))
}
```

Add `pub mod about;` to `src/controllers/mod.rs`, and the route next to the others in `src/routes.rs`:

```rust
routes.get("/about", controllers::about::index);
```

Create `frontend/src/pages/About.tsx`:

```tsx
import { Head, Link, usePage } from '@inertiajs/react'

interface Props {
  version: string
}

export default function About({ version }: Props) {
  const { app_name, user } = usePage().props

  return (
    <main>
      <Head title="About" />
      <h1>About {app_name}</h1>
      <p>Version {version}</p>
      <p>{user ? `Signed in as ${user.email}` : 'Not signed in'}</p>
      <p>
        <Link href="/">Home</Link>
      </p>
    </main>
  )
}
```

`user` comes from `AppInertia`. The next section adds `app_name`.

## 5. Shared props

A prop that is the same for every request, such as the app's name, belongs in `after_context` in `src/app.rs`, where the app already sets up Inertia. Replace the `insert` there:

```rust
ctx.shared_store.insert(
    InertiaConfig::from_file("frontend/dist/index.html").share("app_name", "My app"),
);
```

Tell TypeScript about it in the `declare module` block of `frontend/src/types.ts`:

```ts
declare module '@inertiajs/core' {
  export interface InertiaConfig {
    // What `session.flash(key, message)` sends, read with `usePage().flash`.
    flashDataType: { notice?: string; alert?: string }
    // What `InertiaConfig::share` in `src/app.rs` adds to every page,
    // and `AppInertia` in `src/inertia.rs` to those rendered with it.
    sharedPageProps: { app_name: string; user: { email: string } | null }
  }
}
```

A prop that depends on the request, such as the signed-in user, belongs in `AppInertia` in `src/inertia.rs`, which plays the part of Rails' `inertia_share`:

```rust
use axum::{extract::FromRequestParts, http::request::Parts};
use loco_rs::prelude::*;

use crate::models::user::User;

pub struct AppInertia(pub Inertia);

impl FromRequestParts<AppContext> for AppInertia {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, ctx: &AppContext) -> Result<Self, Response> {
        let inertia = Inertia::from_request_parts(parts, ctx).await?;
        let MaybeCurrentUser(user) =
            MaybeCurrentUser::<User>::from_request_parts(parts, ctx).await?;
        let user = user.map(|user| data!({ "email": user.email }));
        Ok(Self(inertia.share("user", user)))
    }
}
```

Add yours there. A handler gets them by taking `AppInertia(inertia): AppInertia` in place of `inertia: Inertia`. The sign-in pages and the handlers `generate scaffold` writes take `Inertia`; change the argument on those that should have the props. An app without a database has no such file, and can write the same extractor.

For one page, use `inertia.share(key, value)` or a prop of `render`. When a page passes a prop of the same name to `render`, the page's own wins.

Restart `cargo loco start` and open <http://localhost:5173/about> to see both. `localhost:5150` serves the last build, so there the page is blank until you run `npm run build` in `frontend/` again.

## 6. Redirects

Use `inertia.redirect(to)` for an address in the app. After a `PUT`, `PATCH` or `DELETE` it answers `303`, so the browser follows with a `GET`; a plain `302` would repeat the `DELETE` on the next page.

Use `inertia.location(url)` for anything Inertia does not render: another site, a payment page, a file.

```rust
pub async fn source(inertia: Inertia) -> Result<Response> {
    inertia.location("https://github.com/loco-rs/loco")
}
```

The client then leaves the app and loads that address itself. Without this, it would try to fetch the other site in the background and fail.

A link can send any method. This signs the user out:

```tsx
<Link href="/session" method="delete">
  Sign out
</Link>
```

## 7. Partial reloads

A page can ask for some of its props again and leave the rest as they are:

```tsx
<button type="button" onClick={() => router.reload({ only: ['server_time'] })}>
  Refresh
</button>
```

The response holds only `server_time` and `errors`. The handler still runs from start to end, so this makes the response smaller, not the work. To skip an expensive query, give it a route of its own.

## 8. Generate the pages of a model

`generate scaffold` writes Inertia pages in an Inertia app:

```sh
cargo loco generate scaffold post title:string! content:text
cargo loco db migrate
cargo test
cd frontend && npm run build
```

You get the model and its migration, `src/controllers/posts.rs`, the pages `Index`, `Show`, `New`, `Edit` and their `Form` in `frontend/src/pages/posts/`, a link on the home page, and request tests.

Run `cargo test` before `npm run build`: it writes the TypeScript types of your views to `frontend/src/bindings/`, which the pages import.

The routes need a signed-in user. Create one, from the app's folder, start the app again and sign in at `/session/new`:

```sh
cargo loco task user:create email:ann@example.com password:correct-horse
cargo loco start
```

Pass `--no-auth` to the scaffold for pages anyone can open.

## 9. Test it

A request test reads the page a response carries with `inertia_page`. It needs neither a browser nor a frontend build. This is a shorter form of a test in `tests/requests/greetings.rs`:

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;
use serde_json::json;

#[tokio::test]
async fn shows_the_errors_of_an_invalid_name() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app
        .request
        .post("/greetings")
        .json(&json!({ "name": "F" }))
        .await;
    res.assert_status(StatusCode::FOUND);

    let res = app.request.get("/").add_cookies(res.cookies()).await;
    let page = inertia_page(&res);
    assert_eq!(page["component"], "Home");
    assert_eq!(
        page["props"]["errors"],
        json!({ "name": "must be 2 to 50 characters long" })
    );
    Ok(())
}
```

`page` has `component`, `props`, `url`, `version` and, when there is a message, `flash`. See [Write request tests](/docs/how-to/request-tests) for signing in and the rest.

## 10. Ship it

`npm run build` writes `frontend/dist`, and the app reads it from disk, so the folder has to be next to the binary. The generated `Dockerfile` builds and copies it. Set `SESSION_SECRET` in production (`openssl rand -hex 64`): it signs the cookie that carries the flash messages and errors, and the app does not start without it.

A hash of `frontend/dist/index.html` is the asset version. When a browser with the old assets asks for its next page after a deploy, the app answers `409` and the client loads the page afresh, with the new assets. If your assets are built some other way, use `InertiaConfig::new(version)` with a string that changes whenever they do.

## Related

- [Validate requests](/docs/how-to/validate-requests): the rules and what a rejection looks like
- [Write request tests](/docs/how-to/request-tests): the test harness
- [Use the generators](/docs/how-to/use-generators): every generator and flag
- [The Inertia documentation](https://inertiajs.com): links, forms and everything else on the React side
