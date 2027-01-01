# `loco-rs` public API index

Written from the rustdoc JSON of this version. Do not edit by hand.

Every symbol of `loco-rs` an app can import, grouped by module; module
headings are relative to `loco_rs`, and every heading plus name is a path that
compiles. If a symbol is not here, it does not exist — do not import it.
"(needs feature ..)" names the cargo feature of `loco-rs` that must be on in
`Cargo.toml` for that symbol, module or type; an entry without it needs none.
Inherent methods and trait methods are listed under their type; trait
*implementations* are omitted, since they restate the trait's own API.

## `loco_rs::prelude`

`use loco_rs::prelude::*;` brings these into scope. They are already available — importing them again is redundant.

`AppContext`, `Clock`, `DateTime`, `Error`, `FilteredDebug`, `Form`, `Format`, `HttpError`, `Inertia`, `InertiaConfig`, `Initializer`, `IntoResponse`, `Invalid`, `Job`, `JobArgs`, `Jobs`, `Json`, `MiddlewareStack`, `Multipart`, `OrErr`, `OrNotFound`, `Path`, `PathParams`, `PoweredBy`, `Query`, `Queue`, `RateLimit`, `RemoteIP`, `RequestId`, `Resources`, `RespondTo`, `Response`, `Result`, `RouteInfo`, `RouteSet`, `RouteTable`, `Service`, `Settings`, `State`, `StatusCode`, `Task`, `TaskInfo`, `TeraView`, `Valid`, `Validatable`, `Validate`, `ViewEngine`, `ViewRenderer`, `async_trait`, `bad_request`, `clock`, `cookie`, `data`, `debug_handler`, `delete`, `format`, `get`, `head`, `header`, `not_found`, `options`, `patch`, `path`, `post`, `prelude`, `put`, `resource`, `resources`, `task`, `trace`, `unauthorized`, `validation`

These only with the feature named after them:

- `Authentication`, `CsrfToken`, `CurrentUser`, `EncryptedCookies`, `Flash`, `MaybeCurrentUser`, `RequireAuthentication`, `RequireUser`, `Session`, `SessionUser`, `SignedCookies`, `SignedWebhook`, `WebhookSource` (needs feature `auth`)
- `Dir`, `Mail`, `MailDefaults`, `Mailer`, `include_dir`, `mailer` (needs feature `mailer`)
- `Notifier`, `notifications` (needs feature `notifications`)
- `Identity`, `OAuthFailure`, `OAuthHandler`, `SignIn` (needs feature `oauth`)
- `ModelError`, `ModelQuery`, `ModelResult`, `Pager`, `PagerMeta`, `PaginationQuery`, `PaginationUpTo`, `Record`, `Rules`, `TenantModel`, `TenantQueryExt`, `ValidWith`, `ValidateWith`, `orm`, `select`, `sql` (needs feature `postgres` or `sqlite`)

## `loco_rs::testing::prelude` (needs feature `testing`)

`use loco_rs::testing::prelude::*;` brings these into scope. They are already available — importing them again is redundant.

`EnqueuedJob`, `Method`, `RouteTable`, `app`, `inertia`, `prelude`, `redaction`, `request`, `response`, `routing`

These only with the feature named after them:

- `sign_in` (needs feature `auth`)
- `db` (needs feature `postgres` or `sqlite`)
- `select`, `selector` (needs feature `testing-html`)

## `loco_rs`

- `type` **Result** — Application results options list
- `macro` **context** — The context of an error report: `context!(post_id = post.id, plan = "pro")`
- `macro` **resource** — The singular resource of a controller module: Rails' `resource :profile`
- `macro` **resources** — The resources of a controller module: Rails' `resources :posts`
- `fn` **spawn**`(fut: F) -> JoinHandle<F::Output> where F: Future + Send, F::Output: Send` — Spawns a task that runs on the caller's database and clock
## `app`

- `struct` **AppContext** — The application context: everything a handler, job or task reaches the app
- `struct` **AppContextBuilder** — Builder for [`AppContext`]
- `struct` **Components**` { environment: Environment, db: Db, queue_provider: Option<Arc<Queue>>, config: Config, mailer: EmailSender, storage: Arc<Storage>, cache: Arc<Cache>, shared_store: Arc<SharedStore>, clock: Clock, routes: RouteTable, errors: ErrorReporter }` — The parts of an [`AppContext`], which derefs to this struct. Built with
- `trait` **Hooks** — A trait that defines hooks for customizing and extending the behavior of a
- `trait` **Initializer** — An initializer
- `struct` **RefGuard**
- `struct` **SharedStore** — Type-safe heterogeneous storage for arbitrary application data
- `fn` **serve_router**`(app: Router, ctx: &AppContext, serve_params: &ServeParams, on_shutdown: Pin<Box<dyn Future + Send>>) -> Result<()>` — Serves `app` until a shutdown signal arrives, then runs `on_shutdown` while

### `AppContext`

- `fn` **builder** (needs feature `postgres` or `sqlite`)`(environment: Environment, db: Db, config: Config) -> AppContextBuilder` — Start building an [`AppContext`] around a database handle
- `fn` **credential**`(self: &Self, name: &str) -> Option<String>` — A credential by dotted name (`ctx.credential("smtp.password")`) from
- `fn` **current**`() -> Result<Self>` — The app the running code belongs to, for code that is handed no
- `fn` **into_builder**`(self: Self) -> AppContextBuilder` — Turn an existing context back into a builder, carrying **every**
- `fn` **path**`(self: &Self, handler: H, params: impl Trait) -> Result<String> where H: RouteHandler<T>` — The path of the route `handler` answers, with its `{params}` filled:
- `fn` **settings**`(self: &Self) -> Result<Arc<T>> where T: DeserializeOwned + Send + Sync` — The config's `settings:` block as `T`, parsed once per process and
- `fn` **url_for**`(self: &Self, handler: H, params: impl Trait) -> Result<String> where H: RouteHandler<T>` — The absolute URL of the route `handler` answers: the app's public URL

### `AppContextBuilder`

- `fn` **build**`(self: Self) -> AppContext` — Finalize the [`AppContext`], filling any unset optional component with a
- `fn` **cache**`(self: Self, cache: Arc<Cache>) -> Self` — Set the cache (default: null cache)
- `fn` **clock**`(self: Self, clock: Clock) -> Self` — Set the clock (default: the system clock)
- `fn` **errors**`(self: Self, errors: ErrorReporter) -> Self` — Set the error reporter (default: the `log` sink alone)
- `fn` **mailer** (needs feature `mailer`)`(self: Self, mailer: EmailSender) -> Self` — Set the email sender (default: none)
- `fn` **queue_provider**`(self: Self, queue_provider: Arc<Queue>) -> Self` — Set the background-queue provider (default: none)
- `fn` **routes**`(self: Self, routes: RouteTable) -> Self` — Set the route table (default: an empty one, which the boot replaces
- `fn` **shared_store**`(self: Self, shared_store: Arc<SharedStore>) -> Self` — Set the shared store (default: empty)
- `fn` **storage**`(self: Self, storage: Arc<Storage>) -> Self` — Set the storage (default: single null driver)

### `Hooks`

- `fn` **after_context**`(ctx: AppContext) -> impl Trait`
- `fn` **after_routes**`(router: AxumRouter, _ctx: &AppContext) -> impl Trait` — Invoke this function after the Loco routers have been constructed. This
- `fn` **app_name**`() -> &str` — Defines the crate name
- `fn` **app_version**`() -> String` — Defines the composite app version
- `fn` **authentication** (needs feature `auth`)`() -> Authentication` — The user model behind
- `fn` **before_routes**`(_ctx: &AppContext) -> impl Trait` — Returns the initial Axum router for the application, allowing the user
- `fn` **before_run**`(_app_context: &AppContext) -> impl Trait` — Calling the function before run the app
- `fn` **boot**`(mode: StartMode, environment: &Environment, config: Config) -> impl Trait where Self: Sized` — Initializes and boots the application based on the specified mode and
- `fn` **dump** (needs feature `postgres` or `sqlite`)`(_ctx: &AppContext, _base: &Path) -> impl Trait` — Dumps database tables to YAML files under `base`, the counterpart to
- `fn` **init_logger**`(_ctx: &AppContext) -> Result<bool>` — Override and return `Ok(true)` to provide an alternative logging and
- `fn` **initializers**`(_ctx: &AppContext) -> impl Trait` — Provide a list of initializers
- `fn` **jobs**`(_jobs: &mut Jobs)` — Lists the app's `Job` types (`jobs.register::<NotifyCommentersJob>()`),
- `fn` **load_config**`(env: &Environment) -> impl Trait` — Loads the configuration settings for the application based on the given environment
- `fn` **log_layers**`(_ctx: &AppContext) -> Result<Vec<BoxedLayer>>` — More tracing layers next to Loco's own, such as an OpenTelemetry
- `fn` **middleware**`(_stack: &mut MiddlewareStack)` — Changes the order of the middleware and adds the app's own layers, by
- `fn` **migrations** (needs feature `postgres` or `sqlite`)`() -> Migrations` — The app's migrations, in order: `crate::migrations::all()` (built with
- `fn` **models**`(_models: &mut Models)` — Lists the app's models (`models.register::<Post>()`): what `cargo loco
- `fn` **on_shutdown**`(_ctx: &AppContext) -> impl Trait` — Called when the application is shutting down
- `fn` **routes**`(routes: &mut RouteSet)` — Draws the app's routes
- `fn` **schema** (needs feature `postgres` or `sqlite`)`() -> Option<_>` — The schema `cargo loco db schema load` builds the database from (Rails'
- `fn` **seed** (needs feature `postgres` or `sqlite`)`(_ctx: &AppContext, path: &Path) -> impl Trait` — Seeds the database with initial data from the files under `path`
- `fn` **serve**`(app: AxumRouter, ctx: &AppContext, serve_params: &ServeParams) -> impl Trait` — Start serving the Axum web application on the specified address and
- `fn` **tasks**`(_tasks: &mut Tasks)` — Lists the app's `Task`s (`tasks.register(PublishPost)`),
- `fn` **truncate** (needs feature `postgres` or `sqlite`)`(ctx: &AppContext) -> impl Trait` — Empties the database: at boot when `database.dangerously_truncate` is

### `Initializer`

- `fn` **after_routes**`(self: &Self, router: AxumRouter, _ctx: &AppContext) -> Pin<Box<dyn Future + Send>>` — Occurs after the app's `after_routes`
- `fn` **before_run**`(self: &Self, _app_context: &AppContext) -> Pin<Box<dyn Future + Send>>` — Occurs after the app's `before_run`
- `fn` **check**`(self: &Self, _app_context: &AppContext) -> Pin<Box<dyn Future + Send>>` — Perform health checks for this initializer
- `fn` **name**`(self: &Self) -> String` — The initializer name or identifier

### `SharedStore`

- `fn` **contains**`(self: &Self) -> bool` — Check if the shared store contains a value of type T
- `fn` **get**`(self: &Self) -> Option<T>` — Get a clone of a value of type T from the shared store
- `fn` **get_ref**`(self: &Self) -> Option<RefGuard<T>>` — Get a reference to a value of type T from the shared store
- `fn` **insert**`(self: &Self, val: T)` — Insert a value of type T into the shared store
- `fn` **remove**`(self: &Self) -> Option<T>` — Remove a value of type T from the shared store
## `attachments` (needs feature `postgres` or `sqlite`)

- `enum` **Attachable** — What `attach` takes: a new file, a stored blob, or the signed id a direct
- `struct` **Attachment**` { id: Id<Attachment>, name: String, record_type: String, record_id: String, created_at: Timestamp, blob_id: Id<Blob> }` — What a [`Blob`] is attached to: Rails' `ActiveStorage::Attachment`
- `struct` **AttachmentChanges**` { name: Option<String>, record_type: Option<String>, record_id: Option<String>, created_at: Option<Timestamp>, blob_id: Option<Id<Blob>> }` — The columns an update sets (Rails `post.update(title: ..)`): `post.update(PostChanges { .. }).on(&db)`,
- `struct` **AttachmentChangeset** — The changeset of this model: one setter per column
- `struct` **Blob**` { id: Id<Blob>, storage_key: String, filename: String, content_type: Option<String>, metadata: Option<String>, byte_size: i64, checksum: Option<String>, created_at: Timestamp }` — A stored file: Rails' `ActiveStorage::Blob`
- `struct` **BlobChanges**` { storage_key: Option<String>, filename: Option<String>, content_type: Option<Option<String>>, metadata: Option<Option<String>>, byte_size: Option<i64>, checksum: Option<Option<String>>, created_at: Option<Timestamp> }` — The columns an update sets (Rails `post.update(title: ..)`): `post.update(PostChanges { .. }).on(&db)`,
- `struct` **BlobChangeset** — The changeset of this model: one setter per column
- `struct` **Many** — A `has_many_attached`: `user.photos()`
- `struct` **NewAttachment**` { name: String, record_type: String, record_id: String, blob_id: Id<Blob> }` — The columns of a new row (Rails `Post.new(title: ..)`): `Post::create(NewPost { .. }).on(&db)`,
- `struct` **NewBlob**` { storage_key: String, filename: String, content_type: Option<String>, metadata: Option<String>, byte_size: i64, checksum: Option<String> }` — The columns of a new row (Rails `Post.new(title: ..)`): `Post::create(NewPost { .. }).on(&db)`,
- `struct` **One** — A `has_one_attached`: `user.avatar()`
- `struct` **Upload** — A file to attach
- `fn` **direct_upload_routes**`(routes: &mut RouteSet)` — Draws the routes that let a browser upload before the form is submitted:
- `fn` **purge_unattached**`(older_than: Duration) -> Result<u64>` — Deletes the blobs no attachment refers to and created more than
- `fn` **routes**`(routes: &mut RouteSet)` — Draws the routes that serve attached files:

### `Attachable`

- `variant` **Blob** — An already stored blob
- `variant` **SignedId** — [`Blob::signed_id`], as a form posts it after a direct upload
- `variant` **Upload** — A file to store

### `Attachment`

- `fn` **column_defaults**`() -> Vec<(&str, Bind)>` — What `new()` holds already (`#[column(initial = f)]`): the attribute defaults, each
- `fn` **insert_all**`(rows: R) -> InsertMany<Attachment> where R: IntoIterator, R::Item: NewRow<Attachment>` — A bulk insert of finished create shapes: `.run()` sends them in
- `fn` **new**`() -> Build<Attachment>` — A new record: `.set(column, value)` each column, then `.create()`
- `fn` **new_from**`(record: &Attachment) -> Build<Attachment>` — A new record that starts from another record's attributes (Rails `dup` /
- `fn` **relation_infos**`() -> Vec<RelationInfo>` — Every relation declared on this model, described (Rails'
- `fn` **stored_attributes**`() -> Vec<(&str, &[&str])>` — The keys of every store column, by column field in declaration order (Rails
- `fn` **upsert**`(row: N) -> Upsert<Attachment, Single> where N: NewRow<Attachment>` — Insert one row, or on a unique-key conflict do something else:
- `fn` **upsert_all**`(rows: R) -> Upsert<Attachment, Bulk> where R: IntoIterator, R::Item: NewRow<Attachment>` — `upsert` for many rows, in a transaction

### `AttachmentChangeset<T>`

- `fn` **compose**`(self: Self, value: &V) -> Self` — Assign a value object to every column it maps (Rails `customer.address = value`)
- `fn` **compose_from**`(self: Self, input: In) -> Self` — Assign what the aggregate's converter makes of `input` (Rails `converter:` on
- `fn` **compose_from_nil**`(self: Self, input: In) -> Self` — `compose_from` for an `allow_nil` aggregate whose
- `fn` **compose_none**`(self: Self) -> Self` — Assign nil to an `allow_nil` aggregate: every column it maps becomes NULL
- `fn` **set**`(self: Self, key: K, value: V) -> Self where K: ChangeKey<Attachment, V, W, T>` — Set a column: `changes.set(Post::title, "Hello")`; also a polymorphic
- `fn` **set_some**`(self: Self, _column: C, value: Option<V>) -> Self where C: Column<Model = Attachment> + Settable, V: Into<C::Type>` — Set the column when the value is `Some`; `None` leaves it untouched (the

### `Blob`

- `fn` **column_defaults**`() -> Vec<(&str, Bind)>` — What `new()` holds already (`#[column(initial = f)]`): the attribute defaults, each
- `fn` **create_and_upload**`(upload: Upload) -> Result<Self>` — Stores `upload` and records it, attached to nothing yet. Inside a
- `fn` **download**`(self: &Self) -> Result<Bytes>` — The file's bytes
- `fn` **find_signed**`(signed_id: &str) -> Result<Option<Self>>` — The blob `signed_id` names, `None` when the token is not one of ours or
- `fn` **insert_all**`(rows: R) -> InsertMany<Blob> where R: IntoIterator, R::Item: NewRow<Blob>` — A bulk insert of finished create shapes: `.run()` sends them in
- `fn` **new**`() -> Build<Blob>` — A new record: `.set(column, value)` each column, then `.create()`
- `fn` **new_from**`(record: &Blob) -> Build<Blob>` — A new record that starts from another record's attributes (Rails `dup` /
- `fn` **purge**`(self: Self) -> Result<()>` — Detaches the blob from everything, and removes it and its file
- `fn` **relation_infos**`() -> Vec<RelationInfo>` — Every relation declared on this model, described (Rails'
- `fn` **service_url**`(self: &Self, ctx: &AppContext, expires_in: Duration) -> Result<String>` — The file's URL on the storage service itself, valid for `expires_in`
- `fn` **signed_id**`(self: &Self) -> Result<String>` — The signed reference a form posts to attach this blob
- `fn` **stored_attributes**`() -> Vec<(&str, &[&str])>` — The keys of every store column, by column field in declaration order (Rails
- `fn` **upsert**`(row: N) -> Upsert<Blob, Single> where N: NewRow<Blob>` — Insert one row, or on a unique-key conflict do something else:
- `fn` **upsert_all**`(rows: R) -> Upsert<Blob, Bulk> where R: IntoIterator, R::Item: NewRow<Blob>` — `upsert` for many rows, in a transaction
- `fn` **url**`(self: &Self, ctx: &AppContext) -> Result<String>` — The path that serves this file, through [`routes`]

### `BlobChangeset<T>`

- `fn` **compose**`(self: Self, value: &V) -> Self` — Assign a value object to every column it maps (Rails `customer.address = value`)
- `fn` **compose_from**`(self: Self, input: In) -> Self` — Assign what the aggregate's converter makes of `input` (Rails `converter:` on
- `fn` **compose_from_nil**`(self: Self, input: In) -> Self` — `compose_from` for an `allow_nil` aggregate whose
- `fn` **compose_none**`(self: Self) -> Self` — Assign nil to an `allow_nil` aggregate: every column it maps becomes NULL
- `fn` **set**`(self: Self, key: K, value: V) -> Self where K: ChangeKey<Blob, V, W, T>` — Set a column: `changes.set(Post::title, "Hello")`; also a polymorphic
- `fn` **set_some**`(self: Self, _column: C, value: Option<V>) -> Self where C: Column<Model = Blob> + Settable, V: Into<C::Type>` — Set the column when the value is `Some`; `None` leaves it untouched (the

### `Many<M>`

- `fn` **attach**`(self: &Self, attachable: impl Trait) -> Result<Blob>` — Attaches one more file
- `fn` **attached**`(self: &Self) -> Result<bool>` — Whether any file is attached
- `fn` **blobs**`(self: &Self) -> Result<Vec<Blob>>` — The attached blobs, oldest first
- `fn` **detach**`(self: &Self) -> Result<()>` — Detaches every file, keeping the blobs
- `fn` **purge**`(self: &Self) -> Result<()>` — Detaches every file and removes them

### `NewAttachment`

- `fn` **validate**`(self: &Self) -> Result<(), ValidationErrors>` — Whether the row passes the model's `#[validate]` rules, without writing

### `NewBlob`

- `fn` **validate**`(self: &Self) -> Result<(), ValidationErrors>` — Whether the row passes the model's `#[validate]` rules, without writing

### `One<M>`

- `fn` **attach**`(self: &Self, attachable: impl Trait) -> Result<Blob>` — Attaches a file in place of the current one, which is purged
- `fn` **attached**`(self: &Self) -> Result<bool>` — Whether a file is attached
- `fn` **blob**`(self: &Self) -> Result<Option<Blob>>` — The attached blob
- `fn` **detach**`(self: &Self) -> Result<()>` — Detaches the file, keeping the blob
- `fn` **download**`(self: &Self) -> Result<Option<Bytes>>` — The attached file's bytes
- `fn` **purge**`(self: &Self) -> Result<()>` — Detaches the file and removes it
- `fn` **url**`(self: &Self, ctx: &AppContext) -> Result<String>` — The path that serves whatever is attached when it is requested, through

### `Upload`

- `fn` **content_type**`(self: Self, content_type: impl Trait) -> Self` — Sets the content type
- `fn` **from_field**`(field: Field) -> Result<Self>` — The file field of a multipart form
- `fn` **from_path**`(path: impl Trait) -> Result<Self>` — A file on disk, named after it
- `fn` **new**`(filename: impl Trait, data: impl Trait) -> Self` — `data` named `filename`. The content type is guessed from the name
## `attachments::attachment` (needs feature `postgres` or `sqlite`)

- `type` **With** — The row type of a query with the relations `R` loaded, in the order of
- `struct` **blob**
- `type` **blob_id**
- `type` **created_at**
- `type` **id**
- `type` **name**
- `type` **record_id**
- `type` **record_type**
## `attachments::blob` (needs feature `postgres` or `sqlite`)

- `type` **With** — The row type of a query with the relations `R` loaded, in the order of
- `type` **byte_size**
- `type` **checksum**
- `type` **content_type**
- `type` **created_at**
- `type` **filename**
- `type` **id**
- `type` **metadata**
- `type` **storage_key**
## `auth` (needs feature `auth`)

- `struct` **AllowUnauthenticated** — Put in a request's extensions, outside [`RequireAuthentication`], it opens
- `struct` **Authenticated** — The service of [`RequireAuthentication`]
- `struct` **Authentication** — How the app tells who is signed in: its user model
- `struct` **Permitted** — The service of [`RequireUser`]
- `struct` **RequireAuthentication** — Answers a signed-out request instead of the routes it is layered on: the
- `struct` **RequireUser** — Answers a request instead of the routes it is layered on unless its user

### `Authentication`

- `fn` **by**`() -> Self` — Signed in means that `U` loads

### `RequireUser<U>`

- `fn` **that**`(may: _) -> Self` — Lets through the users for whom `may` is true
## `auth::cookies` (needs feature `auth`)

- `struct` **CookieOptions**` { secure: bool, max_age: Option<u64> }` — Cookie attributes Loco applies to the cookies it sets: `Path=/`,
- `const` **DEFAULT_SESSION_COOKIE** — Default session cookie name
- `const` **DEFAULT_SESSION_MAX_AGE** — Default session lifetime: 30 days
- `struct` **EncryptedCookies** — An encrypted (AES-256-GCM) cookie jar keyed off `auth.session.secret`:
- `struct` **SignedCookies** — A signed cookie jar keyed off `auth.session.secret`
- `fn` **derive_key**`(secret: &str) -> Key` — Derives the cookie [`Key`] from a secret of any length
- `fn` **key**`(ctx: &AppContext) -> Result<Key>` — The cookie key for this app
- `fn` **key_for**`(config: &Config, environment: &Environment) -> Result<Key>` — [`key`] from a config and environment, for code without an `AppContext`
- `fn` **seal**`(value: &T, ttl_seconds: u64) -> Result<String>` — Encodes `value` with an expiry `ttl_seconds` from now, as cookie-safe
- `fn` **unseal**`(text: &str) -> Option<T>` — Reads a value written by [`seal`], or `None` when it is malformed or
- `fn` **uses_default_secret**`(config: &Config) -> bool` — Whether `config` leaves the session secret at its development default

### `CookieOptions`

- `fn` **cookie**`(self: &Self, name: impl Trait, value: impl Trait) -> Cookie` — A cookie carrying these attributes
- `fn` **from_config**`(config: &Config, environment: &Environment) -> Self` — The options `config` asks for, with `max_age` from
- `fn` **removal**`(self: &Self, name: impl Trait) -> Cookie` — A cookie that deletes `name` (empty value, `Max-Age=0`), with the same
- `fn` **with_max_age**`(self: Self, max_age: Option<u64>) -> Self` — Same options with another `Max-Age`

### `EncryptedCookies`

- `fn` **add**`(self: Self, cookie: impl Trait) -> Self` — Encrypts and adds `cookie`
- `fn` **from_headers**`(headers: &HeaderMap, key: Key, options: CookieOptions) -> Self` — A jar over `headers`' cookies, decrypted with `key`
- `fn` **get**`(self: &Self, name: &str) -> Option<Cookie>` — The decrypted cookie `name`, if present and authentic
- `fn` **into_inner**`(self: Self) -> PrivateCookieJar` — The same cookies and changes in an axum-extra jar
- `fn` **options**`(self: &Self) -> &CookieOptions` — The app's cookie attributes
- `fn` **remove**`(self: Self, name: &str) -> Self` — Removes the cookie `name`

### `SignedCookies`

- `fn` **add**`(self: Self, cookie: impl Trait) -> Self` — Signs and adds `cookie`
- `fn` **from_headers**`(headers: &HeaderMap, key: Key, options: CookieOptions) -> Self` — A jar over `headers`' cookies, verified with `key`
- `fn` **get**`(self: &Self, name: &str) -> Option<Cookie>` — The verified cookie `name`, if present and untampered
- `fn` **into_inner**`(self: Self) -> SignedCookieJar` — The same cookies and changes in an axum-extra jar
- `fn` **options**`(self: &Self) -> &CookieOptions` — The app's cookie attributes, for building cookies to `add`
- `fn` **remove**`(self: Self, name: &str) -> Self` — Removes the cookie `name`, using the app's cookie attributes so the
## `auth::jwt` (needs feature `auth`)

- `struct` **Header**` { typ: Option<String>, alg: JWTAlgorithm }` — The JOSE header of a token
- `struct` **JWT** — Represents the JWT configuration and operations
- `enum` **JWTAlgorithm** — The HMAC-based JWT signing algorithms supported by [`JWT`]
- `enum` **JWTError** — Why a token could not be generated or validated
- `type` **JWTResult**
- `struct` **TokenData**` { header: Header, claims: T }` — A validated token: its header and decoded claims
- `struct` **UserClaims**` { pid: String, claims: Map<String, Value> }` — Represents the claims associated with a user JWT

### `JWT`

- `fn` **algorithm**`(self: Self, algorithm: JWTAlgorithm) -> Self` — Override the default JWT algorithm to be used
- `fn` **generate_token**`(self: &Self, expiration: u64, pid: String, claims: Map<String, Value>) -> JWTResult<String>` — Generates a new JWT with specified claims and an expiration time
- `fn` **new**`(secret: &str) -> Self` — Creates a new [`JWT`] instance with the specified secret key
- `fn` **validate**`(self: &Self, token: &str) -> JWTResult<TokenData<UserClaims>>` — Validates the authenticity and expiration of a given JWT

### `JWTAlgorithm`

- `variant` **HS256**
- `variant` **HS384**
- `variant` **HS512**

### `JWTError`

- `variant` **Base64**
- `variant` **ExpiredSignature**
- `variant` **InvalidAlgorithm**
- `variant` **InvalidAudience**
- `variant` **InvalidSecret**
- `variant` **InvalidSignature**
- `variant` **InvalidToken**
- `variant` **Json**
## `auth::oauth` (needs feature `oauth`)

- `struct` **CallbackParams**` { code: Option<String>, state: Option<String>, error: Option<String>, error_description: Option<String> }` — Query of `/auth/{provider}/callback`
- `enum` **FailureKind** — Why a sign-in did not complete
- `struct` **OAuthFailure**` { provider: String, kind: FailureKind, detail: Option<String>, retry_path: String }` — A failed sign-in, handed to [`OAuthHandler::on_failure`]
- `trait` **OAuthHandler** — The app side of the sign-in flow
- `struct` **SignIn**` { user_id: String, redirect_to: Option<String>, remember: bool }` — What [`OAuthHandler::on_sign_in`] decided
- `struct` **StartParams**` { return_to: Option<String>, remember: Option<String>, other: BTreeMap<String, String> }` — Query of `/auth/{provider}`
- `fn` **default_failure**`(ctx: &AppContext, failure: &OAuthFailure) -> Result<Response>` — [`OAuthHandler::on_failure`]'s default
- `fn` **origin_param**`(ctx: &AppContext) -> &str` — The query parameter `/auth/{provider}` reads the post-sign-in path from
- `fn` **routes**`(routes: &mut RouteSet)` — Draws the routes for handler `H`, under `/auth`: call it in
- `fn` **state_cookie_name**`(ctx: &AppContext, provider: &str) -> String` — The state cookie for `provider`: `auth.oauth.state_cookie_name` (default
- `fn` **validate**`(config: &Config) -> Result<()>` — Rejects an `auth.oauth` configuration that cannot work. Checked at boot

### `FailureKind`

- `variant` **Cancelled** — The user declined at the provider (`error=access_denied`)
- `variant` **Configuration** — The provider is unknown or misconfigured
- `variant` **Denied** — [`OAuthHandler::on_sign_in`] returned [`Error::Unauthorized`]
- `variant` **InvalidState** — The state cookie was missing, expired or did not match: a stale tab,
- `variant` **MissingCode** — The callback had neither `code` nor `error`
- `variant` **Profile** — The profile could not be fetched or had no account id
- `variant` **ProviderError** — The provider redirected back with another `error`
- `variant` **TokenExchange** — The token endpoint refused the code or could not be reached
- `fn` **as_str**`(self: Self) -> &str` — A stable identifier (`cancelled`, `invalid_state`, …), used as
- `fn` **message**`(self: Self) -> &str` — A sentence fit to show the user

### `OAuthHandler`

- `fn` **after_sign_out_path**`(ctx: &AppContext) -> String` — Where `/auth/sign_out` lands. Default
- `fn` **on_failure**`(ctx: &AppContext, parts: &Parts, failure: &OAuthFailure) -> Pin<Box<dyn Future + Send>>` — The response for a failed sign-in, Devise's
- `fn` **on_sign_in**`(ctx: &AppContext, identity: &Identity) -> Pin<Box<dyn Future + Send>>` — Find or create the user for `identity` and return their session id

### `SignIn`

- `fn` **new**`(user_id: impl Trait) -> Self` — Sign in the user with session id `user_id`
- `fn` **redirect_to**`(self: Self, path: impl Trait) -> Self` — Land on `path` unless the sign-in link carried a `return_to`. Wins
- `fn` **remember**`(self: Self) -> Self` — Remember this sign-in, whatever the sign-in link asked for
## `auth::oauth::provider` (needs feature `oauth`)

- `struct` **Identity**` { provider: String, uid: String, login: Option<String>, name: Option<String>, email: Option<String>, email_verified: Option<bool>, avatar_url: Option<String>, access_token: String, refresh_token: Option<String>, expires_at: Option<DateTime<Utc>>, scope: Option<String>, raw: Value }` — A user as an OAuth provider describes them, normalized across providers
- `struct` **Provider**` { name: String, strategy: OAuthStrategy, client_id: String, client_secret: String, scopes: Vec<String>, authorize_url: String, token_url: String, userinfo_url: String, emails_url: Option<String>, redirect_uri: Option<String>, authorize_params: BTreeMap<String, String>, pkce: bool, token_auth: OAuthTokenAuth }` — A provider's configuration with its preset filled in
- `struct` **Tokens**` { access_token: String, refresh_token: Option<String>, expires_in: Option<i64>, scope: Option<String> }` — The token endpoint's answer
- `fn` **exchange_code**`(provider: &Provider, code: &str, redirect_uri: &str, code_verifier: Option<&str>) -> Result<Tokens, String>` — Exchanges an authorization `code` for tokens
- `fn` **fetch_identity**`(provider: &Provider, tokens: Tokens) -> Result<Identity, String>` — Fetches the profile for `tokens` and normalizes it
- `fn` **normalize**`(provider: &Provider, profile: Value, github_emails: Option<&Value>, tokens: Tokens, now: DateTime<Utc>) -> Result<Identity, String>` — Normalizes a profile (and, for GitHub, its `/user/emails` list) into an
- `fn` **parse_token_response**`(body: &str) -> Result<Tokens, String>` — Reads a token response body. GitHub answers form-encoded unless asked for

### `Provider`

- `fn` **authorize_url**`(self: &Self, redirect_uri: &str, state: &str, code_challenge: Option<&str>) -> Result<String, String>` — The URL to send the browser to
- `fn` **resolve**`(name: &str, config: &OAuthProviderConfig) -> Result<Self, String>` — Resolves `config` for the provider called `name`
## `auth::oauth::state` (needs feature `oauth`)

- `const` **DEFAULT_STATE_COOKIE** — The default state cookie prefix; `auth.oauth.state_cookie_name` replaces
- `struct` **FlowState**` { state: String, verifier: Option<String>, return_to: Option<String>, referer: Option<String>, remember: bool }` — What the start of the flow leaves for the callback
- `const` **STATE_TTL_SECONDS** — How long a user has to finish at the provider: 10 minutes
- `fn` **cookie_name**`(provider: &str) -> String` — The default state cookie for `provider`. One per provider, so two tabs
- `fn` **pkce_challenge**`(verifier: &str) -> String` — `BASE64URL(SHA256(verifier))` (RFC 7636 S256)
- `fn` **prefixed_cookie_name**`(prefix: &str, provider: &str) -> String` — The state cookie for `provider` under `prefix`: `<prefix>_<provider>`
- `fn` **random_token**`() -> String` — 32 random bytes, base64url

### `FlowState`

- `fn` **challenge**`(self: &Self) -> Option<String>` — The PKCE S256 challenge for the verifier
- `fn` **matches**`(self: &Self, state: &str) -> bool` — Whether `state` (from the callback query) matches, in constant time
- `fn` **new**`(pkce: bool, return_to: Option<&str>) -> Self` — A fresh state (and verifier, when `pkce`)
## `auth::session` (needs feature `auth`)

- `struct` **CurrentUser** — The signed-in user; rejects signed-out requests
- `const` **DEFAULT_RETURN_TO_PARAM** — The default query parameter carrying the path back to the page that
- `struct` **Flash** — The flash a previous request left for this one: messages, field errors and
- `struct` **MaybeCurrentUser** — The signed-in user, or `None`. Never rejects for being signed out
- `struct` **Session** — The session. See the module docs
- `struct` **SessionId** — The id this request is signed in with. Rails' `Current.session`
- `trait` **SessionUser** — How [`CurrentUser`] loads the signed-in user from the id in the session
- `const` **USER_ID_KEY** — The session key holding the signed-in user's id
- `fn` **encode**`(value: &str) -> String` — Percent-encodes `value` for a query string
- `fn` **is_navigational**`(parts: &Parts, ctx: &AppContext) -> bool` — Whether a signed-out request is redirected to sign in
- `fn` **return_to_param**`(ctx: &AppContext) -> &str` — The query parameter [`signed_out`] puts the original path in:
- `fn` **safe_return_to**`(value: &str) -> Option<String>` — `value` if it is a path on this site, else `None`
- `fn` **sign_in_cookies**`(ctx: &AppContext, user_id: impl Trait) -> Result<Vec<Cookie>>` — The cookies of a fresh session signed in as `user_id`
- `fn` **signed_out**`(parts: &Parts, ctx: &AppContext) -> Response` — The answer to a signed-out request, like Devise's failure app

### `Flash`

- `fn` **errors**`(self: &Self, field: &str) -> &[String]` — The validation messages flashed for `field`
- `fn` **get**`(self: &Self, key: &str) -> Option<&str>` — The message flashed under `key`
- `fn` **is_empty**`(self: &Self) -> bool` — Whether nothing was flashed
- `fn` **iter**`(self: &Self) -> impl Trait` — Every flashed message as `(key, message)`, ordered by key
- `fn` **old**`(self: &Self, field: &str) -> Option<&Value>` — The submitted value of `field`, as flashed by [`Session::flash_input`]

### `Session`

- `fn` **clear**`(self: Self) -> Self` — Ends the session: empties it and deletes its cookie. On a server-side
- `fn` **cookie_name**`(ctx: &AppContext) -> String` — The session cookie name configured for `ctx`
- `fn` **flash**`(self: Self, key: &str, msg: impl Trait) -> Result<Self>` — Carries `msg` across the next redirect under `key` (`"notice"`,
- `fn` **flash_errors**`(self: Self, errors: &ModelValidationErrors) -> Result<Self>` — Carries validation errors across the next redirect, read in templates
- `fn` **flash_input**`(self: Self, input: &T) -> Result<Self>` — Carries the submitted form across the next redirect, read in
- `fn` **from_jar**`(jar: SignedCookies, name: impl Trait) -> Self` — Reads a cookie-store session from a signed jar
- `fn` **from_parts**`(parts: &Parts, ctx: &AppContext) -> Result<Self>` — The session for a request, outside an extractor
- `fn` **get**`(self: &Self, key: &str) -> Option<T>` — The value at `key`, if present and of type `T`
- `fn` **insert**`(self: Self, key: impl Trait, value: &T) -> Result<Self>` — Stores `value` at `key`
- `fn` **into_jar**`(self: Self) -> Result<SignedCookies>` — Hands back the signed jar, with this session's changes written to it
- `fn` **is_empty**`(self: &Self) -> bool` — Whether the session holds no values
- `fn` **map_jar**`(self: Self, f: impl Trait) -> Self` — Applies a change to the jar this session writes (e.g. removing a
- `fn` **remember**`(self: Self) -> Result<Self>` — Remember this sign-in across browser restarts, Devise's `remember_me`:
- `fn` **remember_cookie_name**`(ctx: &AppContext) -> String` — The remember-me cookie name configured for `ctx`
- `fn` **remove**`(self: Self, key: &str) -> Self` — Removes `key`
- `fn` **renew**`(self: Self) -> Self` — Empties the session so a sign-in starts from a fresh one rather than
- `fn` **set_user_id**`(self: Self, id: impl Trait) -> Self` — Signs `id` in
- `fn` **user_id**`(self: &Self) -> Option<String>` — The signed-in user's id

### `SessionUser`

- `fn` **find_by_api_key**`(_ctx: &AppContext, _key: &str) -> Pin<Box<dyn Future + Send>>` — Loads the user an API key belongs to (`auth.strategies: [api_key]`)
- `fn` **find_by_claims**`(ctx: &AppContext, claims: &UserClaims) -> Pin<Box<dyn Future + Send>>` — Loads the user a JSON web token names (`auth.strategies: [jwt]`). The
- `fn` **find_by_session_id**`(ctx: &AppContext, id: &str) -> Pin<Box<dyn Future + Send>>` — Loads the user whose session id is `id`
- `fn` **on_signed_out**`(ctx: &AppContext, parts: &Parts) -> Pin<Box<dyn Future + Send>>` — The response [`CurrentUser`] rejects a signed-out request with, like
## `auth::session_store` (needs feature `auth`)

- `const` **DEFAULT_REMEMBER_COOKIE** — Default remember-me cookie name
- `const` **DEFAULT_REMEMBER_FOR** — Remember-me lifetime when `auth.session.remember_for` is unset: 14 days
- `const` **DEFAULT_TTL** — Idle lifetime of a server-side session when `auth.session.ttl` is unset: a
- `const` **MAX_REMEMBER_FOR** — Browsers cap a cookie's lifetime at 400 days; a longer `remember_for` would
- `struct` **SessionStore** — The configured server-side store
- `fn` **is_server_side**`(ctx: &AppContext) -> bool` — Whether `ctx` is configured with a server-side session store
- `fn` **of**`(ctx: &AppContext) -> Result<Arc<SessionStore>>` — The store `ctx` is configured with, built on first use
- `fn` **random_token**`() -> String` — A fresh 256-bit random value, base64url. `rand::rng()` is a CSPRNG seeded
- `fn` **sign_out_everywhere**`(ctx: &AppContext, user_id: &str) -> Result<u64>` — Ends every session and remember-me token of `user_id`: "sign out of all
- `fn` **validate**`(config: &Config) -> Result<()>` — Rejects configurations that cannot work

### `SessionStore`

- `fn` **kind**`(self: &Self) -> SessionStoreKind` — Which store this is
- `fn` **purge_expired**`(self: &Self) -> Result<u64>` — Deletes expired rows now (a no-op for Redis, which expires keys
- `fn` **remember_for**`(self: &Self) -> u64` — Seconds a remember-me series lives
- `fn` **revoke_user**`(self: &Self, user: &str) -> Result<u64>` — Ends every session and remember-me series of `user`
- `fn` **ttl**`(self: &Self) -> u64` — Seconds an idle session lives; it slides on use
## `bgworker`

- `struct` **Job**` { id: JobId, name: String, data: JobData, status: JobStatus, run_at: DateTime<Utc>, interval: Option<i64>, created_at: Option<DateTime<Utc>>, updated_at: Option<DateTime<Utc>>, tags: Option<Vec<String>>, priority: i32, attempts: u32, error_message: Option<String>, backtrace: Option<String> }` — A background job, shared between the SQL-based (Postgres/`SQLite`) and
- `type` **JobData**
- `struct` **JobFilter**` { status: Option<Vec<JobStatus>>, queue: Option<String>, name: Option<String>, age_days: Option<i64>, limit: Option<usize> }` — Which jobs [`Queue::list_jobs`] returns. Every field left `None` matches
- `type` **JobHandler** — A boxed, type-erased job handler: takes a job's id and data and runs the
- `type` **JobId**
- `enum` **JobStatus**
- `struct` **NewJob**` { id: Option<JobId>, class: String, queue: Option<String>, args: Value, tags: Option<Vec<String>>, priority: Option<i32>, run_at: Option<DateTime<Utc>>, unique_key: Option<String> }` — A job on its way to the queue
- `struct` **Queue** — A handle to a background job queue
- `trait` **QueueProvider** — Object-safe interface implemented by every queue backend (Postgres,
- `struct` **RetryPolicy**` { max_retries: u32, backoff: Duration }` — How a queue provider retries a job's failed runs. Built from
- `fn` **converge**`(queue: &Queue, config: &QueueConfig) -> Result<()>` — Initialize the system according to configuration
- `fn` **create_queue_provider**`(config: &Config) -> Result<Option<Arc<Queue>>>` — Create a provider from the `queue` config when `workers.mode` is

### `Job`

- `fn` **args**`(self: &Self) -> JsonValue` — The arguments the job was queued with. For a [`crate::jobs::Job`]
- `fn` **last_error**`(self: &Self) -> Option<&str>` — The message of the error the last failed run ended with, if a run
- `fn` **queue_name**`(self: &Self) -> &str` — The queue the job was sent to (Rails' `queue_name`): the one a

### `JobStatus`

- `variant` **Cancelled**
- `variant` **Completed**
- `variant` **Failed**
- `variant` **Processing**
- `variant` **Queued**

### `NewJob`

- `fn` **new**`(class: impl Trait, args: JsonValue) -> Self` — A job with no options

### `Queue`

- `fn` **cancel_jobs**`(self: &Self, job_name: &str) -> Result<()>` — Cancels jobs based on the given job name for the configured queue provider
- `fn` **clear**`(self: &Self) -> Result<()>` — Performs clear on this [`Queue`]
- `fn` **clear_by_status**`(self: &Self, status: Vec<JobStatus>) -> Result<()>` — Clears jobs based on their status for the configured queue provider
- `fn` **clear_jobs_older_than**`(self: &Self, age_days: i64, status: &Vec<JobStatus>) -> Result<()>` — Clears jobs older than a specified number of days for the configured queue provider
- `fn` **describe**`(self: &Self) -> String`
- `fn` **dump**`(self: &Self, path: &Path, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Result<PathBuf>` — Dumps the list of jobs to a YAML-compatible JSON file at the specified path
- `fn` **empty**`() -> Self` — A [`Queue`] with no configured provider. Replaces the old
- `fn` **enqueue**`(self: &Self, class: String, queue: Option<String>, args: A, tags: Option<Vec<String>>, priority: Option<i32>) -> Result<Option<String>>` — Add a job to the queue
- `fn` **enqueue_at**`(self: &Self, class: String, queue: Option<String>, args: A, tags: Option<Vec<String>>, priority: Option<i32>, run_at: DateTime<Utc>) -> Result<Option<String>>` — Add a job that becomes eligible to run at `run_at`
- `fn` **enqueue_batch**`(self: &Self, class: String, queue: Option<String>, jobs: Vec<(A, Option<i32>)>, tags: Option<Vec<String>>) -> Result<Vec<JobId>>` — Add multiple jobs to the queue in a single batch operation, returning
- `fn` **enqueue_unique**`(self: &Self, class: String, queue: Option<String>, args: A, tags: Option<Vec<String>>, priority: Option<i32>, key: String) -> Result<Option<String>>` — Add a job unless one with the same `class` and `key` is already
- `fn` **from_provider**`(provider: Arc<dyn QueueProvider>) -> Self` — Wraps a third-party (or built-in) [`QueueProvider`] as a [`Queue`]
- `fn` **get_job**`(self: &Self, id: &str) -> Result<Option<Job>>` — The job with this id, in any state, or `None`: what `jobs show`
- `fn` **get_jobs**`(self: &Self, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Result<Vec<Job>>` — The jobs in any of `status` (all states when `None`), created at most
- `fn` **import**`(self: &Self, path: &Path) -> Result<()>` — Imports jobs from a JSON or legacy YAML file into the configured queue provider
- `fn` **list_jobs**`(self: &Self, filter: &JobFilter) -> Result<Vec<Job>>` — The jobs `filter` selects, newest first: what `jobs list` shows. Each
- `fn` **ping**`(self: &Self) -> Result<()>` — Returns a ping of this [`Queue`]
- `fn` **register_job**`(self: &Self, ctx: &AppContext) -> Result<()>` — Registers the [`crate::jobs::Job`] `J` so this queue's workers can run
- `fn` **register_job_with_retry_policy**`(self: &Self, ctx: &AppContext, policy: RetryPolicy) -> Result<()>` — Registers `J` with a retry policy read at boot (from config, say)
- `fn` **requeue**`(self: &Self, age_minutes: &i64) -> Result<()>` — Requeued job with the given minutes ages
- `fn` **retry_failed**`(self: &Self, id: Option<&str>) -> Result<u64>` — Moves failed jobs back to [`JobStatus::Queued`], returning how many
- `fn` **run**`(self: &Self, tags: Vec<String>) -> Result<()>` — Runs the worker loop for this [`Queue`]
- `fn` **setup**`(self: &Self) -> Result<()>` — Runs the setup of this [`Queue`]
- `fn` **shutdown**`(self: &Self) -> Result<()>` — # Errors

### `QueueProvider`

- `fn` **cancel_jobs_by_name**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>` — Cancels queued jobs by name
- `fn` **clear**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Clears all jobs from this provider
- `fn` **clear_by_status**`(self: &Self, status: Vec<JobStatus>) -> Pin<Box<dyn Future + Send>>` — Clears jobs matching any of the given statuses
- `fn` **clear_jobs_older_than**`(self: &Self, age_days: i64, status: Option<&Vec<JobStatus>>) -> Pin<Box<dyn Future + Send>>` — Clears jobs older than `age_days`, optionally filtered by status
- `fn` **describe**`(self: &Self) -> String` — A short, human-readable description of this provider
- `fn` **enqueue**`(self: &Self, class: String, queue: Option<String>, args: JsonValue, tags: Option<Vec<String>>, priority: Option<i32>) -> Pin<Box<dyn Future + Send>>` — Add a job to the queue. See [`Queue::enqueue`] for the full contract
- `fn` **enqueue_at**`(self: &Self, class: String, queue: Option<String>, args: JsonValue, tags: Option<Vec<String>>, priority: Option<i32>, run_at: DateTime<Utc>) -> Pin<Box<dyn Future + Send>>` — Add a job that becomes eligible to run at `run_at`. See
- `fn` **enqueue_batch**`(self: &Self, class: String, queue: Option<String>, jobs: Vec<(JsonValue, Option<i32>)>, tags: Option<Vec<String>>) -> Pin<Box<dyn Future + Send>>` — Add multiple jobs to the queue in one batch. See [`Queue::enqueue_batch`]
- `fn` **enqueue_deferred**`(self: &Self, jobs: Vec<NewJob>) -> Pin<Box<dyn Future + Send>>` — Queues jobs that waited for a transaction's commit, after
- `fn` **enqueue_in** (needs feature `postgres` or `sqlite`)`(self: &Self, _tx: &Current, _jobs: &[NewJob]) -> Pin<Box<dyn Future + Send>>` — Queues `jobs` as part of the open transaction `tx` and answers their
- `fn` **enqueue_unique**`(self: &Self, class: String, _queue: Option<String>, _args: JsonValue, _tags: Option<Vec<String>>, _priority: Option<i32>, _key: String) -> Pin<Box<dyn Future + Send>>` — Adds a job unless a queued job with the same `class` and `key` already
- `fn` **get_job**`(self: &Self, id: &str) -> Pin<Box<dyn Future + Send>>` — The job with this id, in any state, or `None`
- `fn` **get_jobs**`(self: &Self, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Pin<Box<dyn Future + Send>>` — Retrieves jobs from this provider, optionally filtered
- `fn` **jobs_added**`(self: &Self, _count: usize, _tags: Option<&[String]>)` — Told by [`Queue`] once `count` jobs that are due have been queued with
- `fn` **ping**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Pings this provider
- `fn` **prepare**`(self: &Self, _job: &mut NewJob) -> Result<()>` — Checks a job whose enqueue waits for the commit of the transaction it was
- `fn` **register_handler**`(self: &Self, name: String, handler: JobHandler) -> Pin<Box<dyn Future + Send>>` — Registers a pre-erased job handler under `name`
- `fn` **report_failures_to**`(self: &Self, _errors: ErrorReporter) -> Pin<Box<dyn Future + Send>>` — Takes where to report a job that fails, before `run`. A
- `fn` **requeue**`(self: &Self, age_minutes: &i64) -> Pin<Box<dyn Future + Send>>` — Requeues jobs stuck in processing for longer than `age_minutes`
- `fn` **retry_failed**`(self: &Self, id: Option<&str>) -> Pin<Box<dyn Future + Send>>` — Moves failed jobs back to [`JobStatus::Queued`], returning how many
- `fn` **run**`(self: &Self, tags: Vec<String>) -> Pin<Box<dyn Future + Send>>` — Runs the worker loop for this provider
- `fn` **set_retry_policy**`(self: &Self, name: String, _policy: RetryPolicy) -> Pin<Box<dyn Future + Send>>` — Sets how failed jobs named `name` are retried. Called by
- `fn` **setup**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Runs the setup of this provider
- `fn` **shutdown**`(self: &Self) -> Result<()>` — Signals this provider's worker loop to stop

### `RetryPolicy`

- `fn` **delay**`(self: &Self, retry: u32) -> Duration` — Delay before retry number `retry` (1-based)
## `bgworker::inspect`

- `struct` **JobView**` { id: String, name: String, queue: String, status: JobStatus, args: JobData, request_id: Option<String>, attempts: u32, last_error: Option<String>, backtrace: Option<String>, priority: i32, tags: Vec<String>, run_at: DateTime<Utc>, created_at: Option<DateTime<Utc>>, updated_at: Option<DateTime<Utc>> }` — A queued job with its arguments and the last failure, if any

### `JobView`

- `fn` **error_line**`(self: &Self, max: usize) -> String` — The first line of the last error, cut to `max` characters
## `bgworker::pg` (needs feature `postgres`)

- `struct` **JobRegistry**
- `struct` **PgDriver** — `Driver` implementation delegating to the Postgres-specific
- `struct` **PgQueue**` { pool: PgPool, registry: Arc<Mutex<JobRegistry>>, run_opts: RunOpts, token: CancellationToken }` — The Postgres [`QueueProvider`]
- `struct` **RunOpts**` { num_workers: u32, poll_interval_sec: u32, reaper: Option<ReaperConfig>, retention: Option<RetentionConfig>, process: WorkerProcessConfig, shutdown_timeout: Duration }`
- `fn` **apply_retention**`(pool: &PgPool, config: &RetentionConfig) -> Result<u64>` — Runs one retention sweep: deletes finished jobs older than the ages in
- `fn` **cancel_jobs_by_name**`(pool: &PgPool, name: &str) -> Result<()>` — Cancels jobs in the `pg_loco_queue` table by their name
- `fn` **clear**`(pool: &PgPool) -> Result<()>` — Clear all jobs
- `fn` **clear_by_status**`(pool: &PgPool, status: Vec<JobStatus>) -> Result<()>` — Deletes jobs from the `pg_loco_queue` table based on their status
- `fn` **clear_jobs_older_than**`(pool: &PgPool, age_days: i64, status: Option<&Vec<JobStatus>>) -> Result<()>` — Deletes jobs from the `pg_loco_queue` table that are older than a specified number of days
- `fn` **create_provider**`(qcfg: &PostgresQueueConfig, shutdown_timeout: Duration) -> Result<Queue>` — Create this provider. `shutdown_timeout` is how long running jobs may take to
- `fn` **enqueue**`(pool: &PgPool, name: &str, data: JobData, run_at: DateTime<Utc>, interval: Option<Duration>, tags: Option<Vec<String>>, priority: Option<i32>) -> Result<JobId>` — Add a job
- `fn` **enqueue_batch**`(pool: &PgPool, name: &str, jobs: Vec<(JobData, Option<i32>)>, run_at: DateTime<Utc>, tags: Option<Vec<String>>) -> Result<Vec<JobId>>` — Enqueue multiple jobs in a single atomic batch
- `fn` **enqueue_unique**`(pool: &PgPool, name: &str, data: JobData, tags: Option<Vec<String>>, priority: Option<i32>, key: &str) -> Result<JobId>` — Add a job unless a queued job with the same `name` and `key` exists, and
- `fn` **get_jobs**`(pool: &PgPool, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Result<Vec<Job>>` — Retrieves a list of jobs from the `pg_loco_queue` table in the database
- `fn` **initialize_database**`(pool: &PgPool) -> Result<()>` — Initialize job tables
- `fn` **ping**`(pool: &PgPool) -> Result<()>` — Ping system
- `fn` **requeue**`(pool: &PgPool, age_minutes: &i64) -> Result<()>` — Requeues jobs from [`JobStatus::Processing`] to [`JobStatus::Queued`]
- `fn` **retry_failed**`(pool: &PgPool, id: Option<&str>) -> Result<u64>` — Moves failed jobs back to [`JobStatus::Queued`], returning how many moved

### `JobRegistry`

- `fn` **handlers**`(self: &Self) -> &Arc<HashMap<String, JobHandler>>` — Returns a reference to the job handlers
- `fn` **insert_handler**`(self: &mut Self, name: String, handler: JobHandler) -> Result<()>` — Inserts a pre-erased job handler under `name` (see
- `fn` **new**`() -> Self` — Creates a new `JobRegistry`
- `fn` **report_failures_to**`(self: &mut Self, errors: ErrorReporter)` — Sets where failed jobs are reported
- `fn` **run**`(self: &Self, pool: &D::Pool, opts: &RunOpts, token: &CancellationToken, tags: &[String], process: Option<&Receiver<Option<String>>>) -> Vec<JoinHandle<()>>` — Runs the job handlers with the provided number of workers. With a
- `fn` **set_retry_policy**`(self: &mut Self, name: String, policy: RetryPolicy) -> Result<()>` — Sets the retry policy for jobs of worker `name`
## `bgworker::redis` (needs feature `redis`)

- `const` **DEFAULT_QUEUES**
- `struct` **JobRegistry**
- `type` **RedisPool**
- `struct` **RedisQueue**` { client: RedisPool, registry: Arc<Mutex<JobRegistry>>, run_opts: RunOpts, token: CancellationToken }` — Redis [`QueueProvider`]: holds the client, job registry, run options and
- `struct` **RunOpts**` { num_workers: u32, poll_interval_sec: u32, queues: Option<Vec<String>>, reaper: Option<ReaperConfig>, retention: RedisRetentionConfig, process: WorkerProcessConfig, shutdown_timeout: Duration }`
- `fn` **cancel_jobs_by_name**`(client: &RedisPool, job_name: &str, keep: &RedisRetentionConfig) -> Result<()>` — Cancels jobs with the specified name in the Redis queue
- `fn` **clear**`(client: &RedisPool) -> Result<()>` — Clear tasks
- `fn` **clear_by_status**`(client: &RedisPool, status: Vec<JobStatus>) -> Result<()>` — Clears jobs based on their status from the Redis queue
- `fn` **clear_jobs_older_than**`(client: &RedisPool, age_days: i64, status: Option<&Vec<JobStatus>>) -> Result<()>` — Clears jobs older than the specified number of days from the Redis queue
- `fn` **create_provider**`(qcfg: &RedisQueueConfig, shutdown_timeout: Duration) -> Result<Queue>` — Create this provider. `shutdown_timeout` is how long running jobs may take to
- `fn` **enqueue**`(client: &RedisPool, class: String, queue: Option<String>, args: impl Trait, tags: Option<Vec<String>>, priority: Option<i32>) -> Result<JobId>` — Add a task
- `fn` **enqueue_batch**`(client: &RedisPool, class: String, queue: Option<String>, jobs: Vec<(Value, Option<i32>)>, tags: Option<Vec<String>>) -> Result<Vec<JobId>>` — Enqueue multiple jobs in a single atomic pipeline operation
- `fn` **expire_finished**`(client: &RedisPool, keep: &RedisRetentionConfig) -> Result<()>` — Has the finished jobs that are kept for good expire as `keep` says: 1.x stored them
- `fn` **get_jobs**`(client: &RedisPool, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Result<Vec<Job>>` — Retrieves a list of jobs, optionally filtered by `status` and age
- `fn` **get_queues**`(config_queues: &Option<Vec<String>>) -> Vec<String>`
- `fn` **ping**`(client: &RedisPool) -> Result<()>` — Ping system
- `fn` **requeue**`(client: &RedisPool, age_minutes: &i64) -> Result<()>` — Puts jobs back in their queue that a worker took more than `age_minutes` ago,
- `fn` **retry_failed**`(client: &RedisPool, id: Option<&str>) -> Result<u64>` — Moves failed jobs back onto their queue, returning how many moved

### `JobRegistry`

- `fn` **handlers**`(self: &Self) -> &Arc<HashMap<String, JobHandler>>` — Returns a reference to the job handlers
- `fn` **insert_handler**`(self: &mut Self, name: String, handler: JobHandler) -> Result<()>` — Inserts a pre-erased job handler under `name` (see
- `fn` **new**`() -> Self` — Creates a new [`JobRegistry`]
- `fn` **report_failures_to**`(self: &mut Self, errors: ErrorReporter)` — Sets where failed jobs are reported
- `fn` **run**`(self: &Self, client: &RedisPool, opts: &RunOpts, token: &CancellationToken, tags: &[String], process: Option<&Receiver<Option<String>>>) -> Vec<JoinHandle<()>>` — Runs the job handlers with the provided number of workers
## `bgworker::sqlt` (needs feature `sqlite`)

- `struct` **SqliteDriver** — `Driver` implementation delegating to the `SQLite`-specific
- `struct` **SqliteQueue**` { pool: SqlitePool, registry: Arc<Mutex<JobRegistry>>, run_opts: RunOpts, token: CancellationToken }` — The `SQLite` [`QueueProvider`]
- `fn` **apply_retention**`(pool: &SqlitePool, config: &RetentionConfig) -> Result<u64>` — Runs one retention sweep: deletes finished jobs older than the ages in
- `fn` **cancel_jobs_by_name**`(pool: &SqlitePool, name: &str) -> Result<()>` — Cancels jobs in the `sqlt_loco_queue` table by their name
- `fn` **clear**`(pool: &SqlitePool) -> Result<()>` — Clear all jobs
- `fn` **clear_by_status**`(pool: &SqlitePool, status: Vec<JobStatus>) -> Result<()>` — Deletes jobs from the `sqlt_loco_queue` table based on their status
- `fn` **clear_jobs_older_than**`(pool: &SqlitePool, age_days: i64, status: Option<&Vec<JobStatus>>) -> Result<()>` — Deletes jobs from the `sqlt_loco_queue` table that are older than a specified number of days
- `fn` **create_provider**`(qcfg: &SqliteQueueConfig, shutdown_timeout: Duration) -> Result<Queue>` — Create this provider. `shutdown_timeout` is how long running jobs may take to
- `fn` **enqueue**`(pool: &SqlitePool, name: &str, data: JobData, run_at: DateTime<Utc>, interval: Option<Duration>, tags: Option<Vec<String>>, priority: Option<i32>) -> Result<JobId>` — Add a job
- `fn` **enqueue_batch**`(pool: &SqlitePool, name: &str, jobs: Vec<(JobData, Option<i32>)>, tags: Option<Vec<String>>) -> Result<Vec<JobId>>` — Enqueue multiple jobs in a single atomic batch
- `fn` **enqueue_unique**`(pool: &SqlitePool, name: &str, data: JobData, tags: Option<Vec<String>>, priority: Option<i32>, key: &str) -> Result<JobId>` — Add a job unless a queued job with the same `name` and `key` exists, and
- `fn` **get_jobs**`(pool: &SqlitePool, status: Option<&Vec<JobStatus>>, age_days: Option<i64>) -> Result<Vec<Job>>` — Retrieves a list of jobs from the `sqlt_loco_queue` table in the database
- `fn` **initialize_database**`(pool: &SqlitePool) -> Result<()>` — Initialize job tables
- `fn` **ping**`(pool: &SqlitePool) -> Result<()>` — Ping system
- `fn` **requeue**`(pool: &SqlitePool, age_minutes: &i64) -> Result<()>` — Requeues jobs from [`JobStatus::Processing`] to [`JobStatus::Queued`]
- `fn` **retry_failed**`(pool: &SqlitePool, id: Option<&str>) -> Result<u64>` — Moves failed jobs back to [`JobStatus::Queued`], returning how many moved
## `boot`

- `struct` **BootResult**` { app_context: AppContext, router: Option<Router>, worker: Option<Vec<String>>, run_scheduler: bool }`
- `struct` **MiddlewareInfo**` { id: String, enabled: bool, detail: String }`
- `enum` **RunDbCommand** — Represents commands for handling database-related operations
- `const` **SCHEMA_DUMP_FILE** (needs feature `postgres` or `sqlite`) — The file `cargo loco db schema` writes (Rails' `db/schema.rb`)
- `struct` **ServeParams**` { port: i32, binding: String }` — Configuration structure for serving an application
- `enum` **StartMode** — Represents the application startup mode
- `fn` **build_router**`(routes: RouteSet, ctx: AppContext, app: Router<AppContext>) -> Result<Router>` — Serves `routes` alone the way boot serves an app's
- `fn` **create_app**`(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult>` — Creates an application based on the specified mode and environment: builds
- `fn` **create_context**`(environment: &Environment, config: Config) -> Result<AppContext>` — Initializes the application context by loading configuration and
- `fn` **drawn_routes**`() -> RouteSet` — The routes boot serves in development: what [`Hooks::routes`] draws, and the
- `fn` **list_middlewares**`(ctx: &AppContext) -> Result<Vec<MiddlewareInfo>>` — The layers the app serves, outermost first, as `cargo loco middleware`
- `fn` **run_app**`(mode: &StartMode, app_context: AppContext) -> Result<BootResult>` — Run the application with the  given mode
- `fn` **run_db** (needs feature `postgres` or `sqlite`)`(app_context: &AppContext, cmd: RunDbCommand) -> Result<()>` — Handles database commands
- `fn` **run_scheduler**`(app_context: &AppContext, config: Option<&PathBuf>, name: Option<String>, tag: Option<String>, list: bool) -> Result<()>` — Runs the scheduler with the given configuration and context. in case if list
- `fn` **run_task**`(app_context: &AppContext, task: Option<&String>, vars: &Vars) -> Result<()>` — Run task
- `fn` **shutdown_signal**`()` — Waits for a shutdown signal, either via Ctrl+C or termination signal
- `fn` **start**`(boot: BootResult, server_config: ServeParams, no_banner: bool) -> Result<()>` — Runs the application based on the provided `BootResult`

### `RunDbCommand`

- `variant` **AbortIfPendingMigrations** — Fail when a migration is pending (Rails `db:abort_if_pending_migrations`)
- `variant` **Down** — Roll back the last `n` migrations. `None` is one, and is refused right after a
- `variant` **FixturesLoad** — Replace the rows of every table that has a fixture file in the folder (Rails
- `variant` **Forward** — Apply the next `n` migrations (Rails `db:forward`)
- `variant` **Migrate** — Apply pending migrations
- `variant` **MigrateDown** — Roll back one migration (Rails `db:migrate:down VERSION=x`)
- `variant` **MigrateReset** — Drop all tables and reapply all migrations, without seeds (Rails `db:migrate:reset`)
- `variant` **MigrateTo** — Migrate up or down to a version (Rails `db:migrate VERSION=x`)
- `variant` **MigrateUp** — Apply one migration (Rails `db:migrate:up VERSION=x`)
- `variant` **MigrationsImport** — Record in `schema_migrations` the migrations Loco 1.x applied, or only print them
- `variant` **MigrationsRepair** (needs feature `postgres` or `sqlite`) — Clear the migration that stopped half way. Without a mark, only when nothing it did is
- `variant` **Prepare** — Load the schema (or migrate) and seed an empty database; migrate one that has
- `variant` **Redo** — Roll back the last `n` migrations and apply them again
- `variant` **Reset** — Drop all tables, reapply all migrations and seed (Rails `db:reset`)
- `variant` **Schema** — Dump the database schema as loco-orm migration source ([`SCHEMA_DUMP_FILE`])
- `variant` **SchemaLoad** — Empty the database and build it from [`Hooks::schema`], recording the
- `variant` **Seed** — Seed database
- `variant` **Status** — Check the status of all migrations
- `variant` **Truncate** — Truncate tables, by executing the implementation in [`Hooks::truncate`]
- `variant` **Version** — Print the version of the last applied migration (Rails `db:version`)

### `StartMode`

- `variant` **All** — Run the app with all available components in the same process
- `variant` **ServerAndScheduler** — Run the server and scheduler without workers
- `variant` **ServerAndWorker** — Run the application web server and the worker in the same process
- `variant` **ServerOnly** — Run the application as a server only. when running web server only,
- `variant` **WorkerAndScheduler** — Run workers and scheduler without the HTTP server
- `variant` **WorkerOnly** — Pulling job worker and execute them
## `cache`

- `struct` **Cache**` { driver: Box<dyn CacheDriver> }` — Represents a cache instance
- `enum` **CacheError** — Errors related to cache operations
- `struct` **CacheLock** — A held lock, returned by [`Cache::lock`]. It carries the owner token, so
- `type` **CacheResult**
- `struct` **Refresh**` { fresh: Duration, stale: Duration }` — How long [`Cache::get_or_refresh`] treats a value as fresh, and for how
- `fn` **create_cache_provider**`(config: &Config) -> Result<Arc<Cache>>` — Create a provider
- `fn` **create_cache_provider_with_db** (needs feature `postgres` or `sqlite`)`(config: &Config, db: &Db) -> Result<Arc<Cache>>` — Create a provider, giving the database cache the app's connection

### `Cache`

- `fn` **clear**`(self: &Self) -> CacheResult<()>` — Clears all key-value pairs from the cache
- `fn` **contains_key**`(self: &Self, key: &str) -> CacheResult<bool>` — Checks if a key exists in the cache
- `fn` **decrement**`(self: &Self, key: &str, delta: i64) -> CacheResult<i64>` — Subtracts `delta` from the counter under `key` and returns the new
- `fn` **decrement_with_expiry**`(self: &Self, key: &str, delta: i64, ttl: Duration) -> CacheResult<i64>` — Like `decrement`, and the counter expires `ttl`
- `fn` **get**`(self: &Self, key: &str) -> CacheResult<Option<T>>` — Retrieves a value from the cache based on the provided key and deserializes it
- `fn` **get_or_insert**`(self: &Self, key: &str, f: F) -> LocoResult<T> where T: Serialize + DeserializeOwned + Send + Sync, F: Future<Output = LocoResult<T>> + Send` — Retrieves and deserializes the value associated with the given key from the cache,
- `fn` **get_or_insert_with_expiry**`(self: &Self, key: &str, duration: Duration, f: F) -> LocoResult<T> where T: Serialize + DeserializeOwned + Send + Sync, F: Future<Output = LocoResult<T>> + Send` — Retrieves and deserializes the value associated with the given key from the cache,
- `fn` **get_or_refresh**`(self: &Self, key: &str, refresh: Refresh, f: F) -> Result<T, E> where T: Serialize + DeserializeOwned + Send + Sync, F: FnOnce + Send, Fut: Future<Output = Result<T, E>> + Send, E: From<CacheError> + Send` — Stale-while-revalidate (Rails: `fetch(race_condition_ttl:)`). Returns
- `fn` **increment**`(self: &Self, key: &str, delta: i64) -> CacheResult<i64>` — Adds `delta` to the counter under `key` and returns the new value. A
- `fn` **increment_with_expiry**`(self: &Self, key: &str, delta: i64, ttl: Duration) -> CacheResult<i64>` — Like `increment`, and the counter expires `ttl`
- `fn` **insert**`(self: &Self, key: &str, value: &T) -> CacheResult<()>` — Inserts a serializable value into the cache with the provided key
- `fn` **insert_with_expiry**`(self: &Self, key: &str, value: &T, duration: Duration) -> CacheResult<()>` — Inserts a serializable value into the cache with the provided key and expiry duration
- `fn` **lock**`(self: &Self, key: &str, ttl: Duration) -> CacheResult<Option<CacheLock>>` — Tries to take the lock named `key` for at most `ttl`, without
- `fn` **new**`(driver: Box<dyn CacheDriver>) -> Self` — Creates a new cache instance with the specified cache driver
- `fn` **ping**`(self: &Self) -> CacheResult<()>` — Pings the cache to check if it is reachable
- `fn` **remove**`(self: &Self, key: &str) -> CacheResult<()>` — Removes a key-value pair from the cache
- `fn` **with_lock**`(self: &Self, key: &str, ttl: Duration, f: F) -> Result<Option<T>, E> where F: FnOnce + Send, Fut: Future<Output = Result<T, E>> + Send, T: Send, E: From<CacheError> + Send` — Runs `f` while holding the lock named `key`, and releases the lock

### `CacheError`

- `variant` **Any**
- `variant` **Database** (needs feature `postgres` or `sqlite`)
- `variant` **Deserialization**
- `variant` **NotAnInteger** — `increment` or `decrement` on a key that holds something other than
- `variant` **Redis** (needs feature `redis`)
- `variant` **RedisConnectionError** (needs feature `redis`)
- `variant` **Serialization**
- `variant` **Unsupported** — The driver does not implement the operation. The `Null` cache

### `CacheLock`

- `fn` **extend**`(self: &Self, ttl: Duration) -> CacheResult<bool>` — Gives the lock a new TTL of `ttl` from now. Returns `false`, changing
- `fn` **key**`(self: &Self) -> &str` — The name the lock was taken under
- `fn` **release**`(self: Self) -> CacheResult<bool>` — Releases the lock. Returns `false`, deleting nothing, when this guard
- `fn` **token**`(self: &Self) -> &str` — The owner token stored in the cache for this lock

### `Refresh`

- `fn` **fresh**`(fresh: Duration) -> Self` — A value that is fresh for `fresh` and has no stale window: once it is
- `fn` **stale**`(self: Self, stale: Duration) -> Self` — Keeps the value for `stale` after it stops being fresh. During that
## `cache::drivers`

- `trait` **CacheDriver** — Trait representing a cache driver

### `CacheDriver`

- `fn` **clear**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Clears all key-value pairs from the cache
- `fn` **contains_key**`(self: &Self, key: &str) -> Pin<Box<dyn Future + Send>>` — Checks if a key exists in the cache
- `fn` **extend_lock**`(self: &Self, key: &str, token: &str, ttl: Duration) -> Pin<Box<dyn Future + Send>>` — Gives the lock `key` a new `ttl`, only if it is live and still holds
- `fn` **get**`(self: &Self, key: &str) -> Pin<Box<dyn Future + Send>>` — Retrieves a value from the cache based on the provided key
- `fn` **increment**`(self: &Self, key: &str, delta: i64, ttl_on_create: Option<Duration>) -> Pin<Box<dyn Future + Send>>` — Adds `delta` to the integer stored under `key` and returns the new
- `fn` **insert**`(self: &Self, key: &str, value: &str) -> Pin<Box<dyn Future + Send>>` — Inserts a key-value pair into the cache
- `fn` **insert_with_expiry**`(self: &Self, key: &str, value: &str, duration: Duration) -> Pin<Box<dyn Future + Send>>` — Inserts a key-value pair into the cache that expires after the
- `fn` **ping**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Pings the cache to check if it is reachable
- `fn` **remove**`(self: &Self, key: &str) -> Pin<Box<dyn Future + Send>>` — Removes a key-value pair from the cache
- `fn` **try_lock**`(self: &Self, key: &str, token: &str, ttl: Duration) -> Pin<Box<dyn Future + Send>>` — Stores `token` under the lock `key` for `ttl` unless a live lock is
- `fn` **unlock**`(self: &Self, key: &str, token: &str) -> Pin<Box<dyn Future + Send>>` — Removes the lock `key`, only if it is live and still holds `token`
## `cache::drivers::db` (needs feature `postgres` or `sqlite`)

- `struct` **Database** — Represents the database cache driver
- `const` **TABLE** — Name of the table holding the cache entries
- `fn` **new**`(config: &DatabaseCacheConfig, db: &Db) -> Cache` — Creates a new instance of the database cache driver on top of `db`

### `Database`

- `fn` **new**`(db: Db, sweep_every: u64, sweep_batch: u64) -> Self` — Constructs the driver. `sweep_every` is the number of writes between
- `fn` **sweep**`(self: &Self) -> CacheResult<u64>` — Deletes up to `sweep_batch` expired rows and returns how many went
- `fn` **with_clock**`(self: Self, clock: Clock) -> Self` — Reads expiry off `clock` instead of the system clock. Pass
## `cache::drivers::inmem`

- `struct` **Inmem** — Represents the in-memory cache driver
- `fn` **new**`(config: &InMemCacheConfig) -> Cache` — Creates a new instance of the in-memory cache driver, with a default Loco

### `Inmem`

- `fn` **new**`(max_capacity: u64) -> Self` — Constructs an empty cache that holds at most `max_capacity` entries
- `fn` **with_clock**`(self: Self, clock: Clock) -> Self` — Reads expiry off `clock` instead of the system clock. Pass
## `cache::drivers::null`

- `struct` **Null** — Represents the in-memory cache driver
- `fn` **new**`() -> Box<dyn CacheDriver>` — Creates a new null cache instance
## `cache::drivers::redis` (needs feature `redis`)

- `struct` **Redis** — Represents the Redis cache driver
- `fn` **new**`(config: &RedisCacheConfig) -> CacheResult<Cache>` — Creates a new instance of the Redis cache driver with a default configuration

### `Redis`

- `fn` **from**`(pool: Pool<RedisConnectionManager>) -> Box<dyn CacheDriver>` — Constructs a new [`Redis`] instance from a given connection pool
## `cli` (needs feature `cli`)

- `struct` **Audit** — A production write that was allowed. It must be recorded before it runs
- `enum` **DeploymentKind**
- `type` **Main** — The future of [`main`], boxed: what an app's own `app::main` returns
- `struct` **Reply**` { json: Value, text: String }` — What a command reports on success: the JSON fields printed under
- `enum` **RoutesFormat** — How `cargo loco routes` prints
- `fn` **format_templates_as_tree**`(paths: Vec<PathBuf>) -> String`
- `fn` **main** (needs feature `postgres` or `sqlite`)`() -> Result<()>` — # Main CLI Function
- `fn` **playground** (needs feature `postgres` or `sqlite`)`() -> Result<AppContext>` — The app's context, for the code in `examples/playground.rs`
- `fn` **require_write**`(command: &str, write: bool, environment: &Environment) -> Result<Option<Audit>, CliError>` — Allow `command`, which changes something
- `fn` **run_script** (needs feature `console`, and `postgres` or `sqlite`)`(script: impl Trait) -> Result<()>` — Runs `script` with the app's context, its database in scope and the

### `Audit`

- `fn` **record**`(self: &Self, code: Option<&str>) -> Result<(), CliError>` — Append the command to the audit file, with the `code` it is about to

### `DeploymentKind`

- `variant` **Docker**
- `variant` **Lambda**
- `variant` **Nginx**

### `Reply`

- `fn` **said**`() -> Self` — A command that printed with `say!`: under `--json` the lines it said
- `fn` **silent**`() -> Self` — A command whose output is its own (a server, a watcher)

### `RoutesFormat`

- `variant` **Json** — One JSON document, for tooling
- `variant` **Table** — Rails' columns
## `cli::output` (needs feature `cli`)

- `struct` **CliError**` { code: String, message: String, hint: Option<String>, exit: ExitCode }` — The one shape every CLI failure takes
- `enum` **ExitCode** — The process exit status of a `cargo loco` command
- `struct` **OutputArgs**` { json: bool, yes: bool }` — The output flags every command takes
- `enum` **OutputFormat** — What a command prints on stdout
- `fn` **emit**`(format: OutputFormat, value: &T, text: &str) -> ExitCode` — Prints a success in `format`: the JSON object from [`success_json`], or
- `fn` **emit_error**`(format: OutputFormat, err: &CliError) -> ExitCode` — Prints a failure in `format`: the JSON object on stdout, or the message
- `fn` **is_interactive**`(yes: bool) -> bool` — Whether a command may prompt: only when neither `--yes` nor `--json` was
- `fn` **json_mode**`() -> bool` — Whether the command runs under `--json`
- `fn` **print_line**`(line: &str)` — Prints a command's result on stdout. A reader that has gone away
- `fn` **release_stdout** (needs feature `postgres` or `sqlite`)`()` — Undoes `claim_stdout`, for a program that takes this one's place
- `fn` **said**`() -> Vec<String>` — The lines `say!` has printed so far
- `fn` **say_args**`(args: Arguments)` — Human-readable progress or tables a command prints while it works:
- `fn` **set_json_mode**`(json: bool)` — Called once by the CLI entry point: under `--json`, `say!` writes to
- `fn` **success_json**`(value: &T) -> Value` — The JSON object printed for a success: `{"ok":true}` plus the fields of

### `CliError`

- `fn` **exit**`(self: Self, exit: ExitCode) -> Self` — Sets the exit status
- `fn` **hint**`(self: Self, hint: impl Trait) -> Self` — Sets the hint
- `fn` **needs_confirmation**`(message: impl Trait) -> Self` — A confirmation that cannot be asked, exit status 3, hinting `--yes`
- `fn` **new**`(code: impl Trait, message: impl Trait) -> Self` — A failure with exit status [`ExitCode::Error`]
- `fn` **not_found**`(code: impl Trait, message: impl Trait) -> Self` — A missing task, generator, record or file, exit status 4
- `fn` **to_json**`(self: &Self) -> Value` — The JSON object printed for this failure
- `fn` **usage**`(code: impl Trait, message: impl Trait) -> Self` — Bad usage, exit status 2

### `ExitCode`

- `variant` **Error** — 1: the command ran and failed
- `variant` **NeedsConfirmation** — 3: the command would prompt, but cannot; rerun with `--yes`. Also a
- `variant` **NotFound** — 4: what the command names does not exist
- `variant` **Ok** — 0: success
- `variant` **Usage** — 2: bad usage
- `fn` **code**`(self: Self) -> u8` — The numeric status

### `OutputArgs`

- `fn` **format**`(self: &Self) -> OutputFormat` — The format these flags select

### `OutputFormat`

- `variant` **Json** — One JSON object
- `variant` **Text** — Text for a person
## `cli::schema` (needs feature `cli`)

- `const` **SPECS** — Every command's spec
- `struct` **Spec**` { path: &str, fields: &[(&str, &str)], streaming: bool, interactive: bool, non_interactive: Option<&str>, mutates: bool }` — What one command promises
- `fn` **document**`(root: &Command, version: &str, of: &str) -> Value` — The document `help --json` prints: of the command `of` and those under it,
- `fn` **error_schema**`() -> Value` — The failure object every command prints under `--json`
- `fn` **exit_codes**`() -> [ExitCode; 5]` — The exit codes, for the contract test
- `fn` **find**`(path: &str) -> Option<&Spec>` — The spec of a command path, an exact entry before a `family *` one
- `fn` **leaves**`(root: &Command) -> Vec<(String, &Command)>` — The leaf commands of `root` as paths (`db migrate`), without clap's own
## `clock`

- `struct` **Clock** — A source of the current time that tests can stop and move
- `fn` **now**`() -> DateTime<Utc>` — The current time on the clock of the request (or [`Clock::scope`]) being

### `Clock`

- `fn` **freeze**`(self: &Self)` — Stops the clock at the current time (Rails: `freeze_time`). A frozen
- `fn` **instant**`(self: &Self) -> Instant` — A monotonic instant on this clock, for measuring TTLs. While the clock
- `fn` **now**`(self: &Self) -> DateTime<Utc>` — The current time on this clock
- `fn` **scope**`(self: &Self, future: F) -> impl Trait` — Runs `future` with this clock as the one [`now`] reads
- `fn` **system**`() -> Self` — The system clock
- `fn` **timestamp**`(self: &Self) -> i64` — The current time on this clock, as Unix seconds
- `fn` **travel**`(self: &Self, by: Duration)` — Moves the clock by `by` (negative goes back) and stops it there
- `fn` **travel_back**`(self: &Self)` — Returns to the system clock (Rails: `travel_back`)
- `fn` **travel_to**`(self: &Self, to: DateTime<Utc>)` — Moves the clock to `to` and stops it there (Rails: `travel_to`)
## `config`

- `struct` **Auth**` { strategies: Option<Vec<AuthStrategy>>, jwt: Option<JWT>, session: Option<SessionConfig>, oauth: Option<OAuthConfig> }` — User authentication configuration
- `enum` **AuthStrategy** — A way for a request to say who it is, behind the same `CurrentUser`
- `struct` **AwsStorageConfig**` { bucket: String, region: String, endpoint: Option<String>, access_key_id: Option<String>, secret_access_key: Option<String>, session_token: Option<String> }`
- `struct` **AzureStorageConfig**` { container: String, account_name: String, access_key: String, endpoint: String }`
- `enum` **CacheConfig** — Cache configurations for the application
- `struct` **Config**` { logger: Logger, server: Server, database: Database, cache: CacheConfig, storage: StorageConfig, queue: Option<QueueConfig>, auth: Option<Auth>, workers: Workers, mailer: Option<Mailer>, notifications: Option<Notifications>, webhooks: BTreeMap<String, Webhook>, initializers: Option<Initializers>, settings: Option<Value>, scheduler: Option<Config>, shutdown_timeout: u64, errors: Errors }` — Main application configuration structure
- `const` **DEV_SESSION_SECRET** — The secret every signed cookie is keyed off when `auth.session.secret` is
- `struct` **Database**` { uri: String, replica_uri: Option<String>, enable_logging: bool, min_connections: u32, max_connections: u32, connect_timeout: u64, idle_timeout: u64, acquire_timeout: Option<u64>, client_timeout: Option<u64>, session_pooler: bool, auto_migrate: bool, dangerously_truncate: bool, dangerously_recreate: bool, run_on_start: Option<String>, sqlite: SqliteConfig, strict_loading_by_default: bool, query_log_tags: bool, query_log_request_id: bool }` — Database configuration
- `struct` **DatabaseCacheConfig** (needs feature `postgres` or `sqlite`)` { sweep_every: u64, sweep_batch: u64 }` — Settings of the database cache (`cache.kind: Database`). Both fields have
- `struct` **EmailNotifications**` { to: Vec<String>, from: Option<String> }` — Default email destination
- `struct` **Errors**` { validation_response: ValidationResponse, pages: bool, debug_page: Option<bool>, sinks: Vec<String> }` — How errors are turned into responses
- `struct` **GcpStorageConfig**` { bucket: String, credential_path: String }`
- `struct` **InMemCacheConfig**` { max_capacity: u64 }`
- `type` **Initializers** — Initializers configuration
- `struct` **JWT**` { location: Option<JWTLocationConfig>, secret: String, expiration: u64 }` — JWT configuration structure
- `enum` **JWTLocation** — Defines the authentication mechanism for middleware
- `enum` **JWTLocationConfig** — Configuration for JWT location(s) - supports both single location and multiple locations
- `struct` **LocalStorageConfig**` { path: Option<String> }`
- `struct` **Logger**` { enable: bool, pretty_backtrace: bool, level: LogLevel, format: Format, override_filter: Option<String>, spans: bool, filter_parameters: Option<Vec<String>>, file_appender: Option<LoggerFileAppender> }` — Logger configuration
- `struct` **LoggerFileAppender**` { enable: bool, non_blocking: bool, level: LogLevel, format: Format, rotation: Rotation, dir: Option<String>, filename_prefix: Option<String>, filename_suffix: Option<String>, max_log_files: usize }`
- `struct` **Mailer**` { smtp: Option<SmtpMailer>, stub: bool, defaults: MailerDefaults }` — Mailer configuration
- `struct` **MailerAuth**` { user: String, password: String }` — Authentication details for the mailer
- `struct` **MailerDefaults**` { from: Option<String>, reply_to: Option<String>, cc: Vec<String>, bcc: Vec<String>, headers: BTreeMap<String, String>, layout: Option<MailerLayout> }` — `mailer.defaults`: what every mail starts from (Rails'
- `enum` **MailerLayout** — The `layout` of [`MailerDefaults`]: a name, or `false` for no layout
- `enum` **MailerTls** — TLS mode for the SMTP connection
- `struct` **Notifications**` { slack: Option<SlackNotifications>, webhook: Option<WebhookNotifications>, email: Option<EmailNotifications>, max_retries: u32, retry_backoff_secs: u64, timeout_secs: u64, stub: bool, outbound: OutboundGuard }` — Notifications configuration: the default destination of each channel and
- `struct` **OAuthConfig**` { base_url: Option<String>, after_sign_in_path: Option<String>, after_sign_out_path: Option<String>, failure_path: Option<String>, origin_param: Option<String>, state_cookie_name: Option<String>, providers: BTreeMap<String, OAuthProviderConfig> }` — `OAuth2` / `OpenID` Connect sign-in, `OmniAuth`-style
- `struct` **OAuthProviderConfig**` { strategy: Option<OAuthStrategy>, client_id: String, client_secret: String, scopes: Option<Vec<String>>, base_url: Option<String>, api_url: Option<String>, authorize_url: Option<String>, token_url: Option<String>, userinfo_url: Option<String>, emails_url: Option<String>, redirect_uri: Option<String>, authorize_params: BTreeMap<String, String>, pkce: Option<bool>, token_auth: Option<OAuthTokenAuth> }` — One OAuth provider. Every URL is overridable, for GitHub Enterprise,
- `enum` **OAuthStrategy** — Which provider preset a configured provider uses
- `enum` **OAuthTokenAuth** — How the client authenticates to the token endpoint
- `struct` **PostgresQueueConfig**` { uri: String, dangerously_flush: bool, enable_logging: bool, max_connections: u32, min_connections: u32, connect_timeout: u64, idle_timeout: u64, poll_interval_sec: u32, num_workers: u32, reaper: Option<ReaperConfig>, process: WorkerProcessConfig, retention: Option<RetentionConfig>, enable_listen_notify: bool, session_pooler: bool }`
- `enum` **QueueConfig**
- `struct` **ReaperConfig**` { age_minutes: i64, interval_seconds: u64 }` — Configuration for an opt-in visibility-timeout reaper
- `struct` **RedisCacheConfig**` { uri: String, max_size: u32 }`
- `struct` **RedisQueueConfig**` { uri: String, dangerously_flush: bool, queues: Option<Vec<String>>, num_workers: u32, reaper: Option<ReaperConfig>, process: WorkerProcessConfig, retention: RedisRetentionConfig }`
- `struct` **RedisRetentionConfig**` { completed_days: Option<u32>, cancelled_days: Option<u32>, failed_days: Option<u32> }` — How long the Redis queue keeps finished jobs
- `struct` **RetentionConfig**` { completed_days: Option<i64>, cancelled_days: Option<i64>, failed_days: Option<i64>, interval_seconds: u64 }` — Configuration for opt-in retention of finished jobs
- `struct` **Server**` { binding: String, port: i32, host: String, ident: Option<String>, hosts: Option<Vec<String>>, csp: Option<ContentSecurityPolicy>, timeouts: Timeouts, max_connections: Option<usize>, max_page_size: u64, middlewares: Config }` — Server configuration structure
- `struct` **SessionConfig**` { secret: Option<String>, cookie_name: Option<String>, max_age: Option<u64>, secure: Option<bool>, sign_in_path: Option<String>, return_to_param: Option<String>, navigational_formats: Option<Vec<String>>, store: SessionStoreKind, ttl: Option<u64>, remember_for: Option<u64>, remember_cookie_name: Option<String>, redis_uri: Option<String> }` — Signed cookies and the cookie session, Rails' `secret_key_base` plus its
- `enum` **SessionStoreKind** — Where [`SessionConfig::store`] keeps the session
- `enum` **SignatureEncoding** — How the digest bytes are written in the header
- `struct` **SlackNotifications**` { webhook_url: String }` — Default Slack destination
- `struct` **SmtpMailer**` { enable: bool, host: String, port: u16, secure: Option<bool>, tls: Option<MailerTls>, auth: Option<MailerAuth>, hello_name: Option<String> }` — SMTP mailer configuration structure
- `struct` **SqliteConfig**` { pragmas: BTreeMap<String, String> }` — `SQLite` settings shared by the database and the `SQLite` queue
- `struct` **SqliteQueueConfig** (needs feature `sqlite`)` { uri: String, dangerously_flush: bool, enable_logging: bool, max_connections: u32, min_connections: u32, connect_timeout: u64, idle_timeout: u64, poll_interval_sec: u32, num_workers: u32, reaper: Option<ReaperConfig>, process: WorkerProcessConfig, retention: Option<RetentionConfig>, pragmas: BTreeMap<String, String> }`
- `enum` **StorageConfig** — Storage configuration for the application
- `struct` **Timeouts**` { headers: u64, body: u64, idle: u64, write: u64 }` — How long the server waits for a client before it closes the connection, in
- `enum` **ValidationResponse** — The response to a failed validation: an
- `struct` **Webhook**` { secret: String, scheme: WebhookScheme, header: Option<String>, prefix: Option<String>, encoding: SignatureEncoding, tolerance_secs: u64 }` — An incoming webhook source whose requests are signed with a shared secret,
- `struct` **WebhookNotifications**` { url: String, secret: Option<String>, headers: BTreeMap<String, String> }` — Default webhook destination
- `enum` **WebhookScheme** — The signature layouts `SignedWebhook` understands
- `enum` **WorkerMode** — Worker mode configuration
- `struct` **WorkerProcessConfig**` { heartbeat_interval_seconds: u64, alive_threshold_seconds: u64, max_recoveries: u32 }` — How a worker process shows it is alive, and what happens to its jobs when it
- `struct` **Workers**` { mode: WorkerMode, max_concurrent_jobs: Option<NonZeroUsize> }` — Background worker configuration
- `fn` **db_connect_timeout**`() -> u64`
- `fn` **db_idle_timeout**`() -> u64`
- `fn` **db_max_conn**`() -> u32`
- `fn` **db_min_conn**`() -> u32`
- `fn` **uses_default_session_secret**`(config: &Config) -> bool` — Whether `config` leaves `auth.session.secret` unset, empty or at

### `AuthStrategy`

- `variant` **ApiKey** — An API key in the `Authorization: Bearer` header
- `variant` **Jwt** — A JSON web token at `auth.jwt.location`: the `Authorization: Bearer`
- `variant` **Session** — The signed session cookie (`auth.session`)

### `CacheConfig`

- `variant` **Database** (needs feature `postgres` or `sqlite`) — Cache stored in the application database (Postgres or `SQLite`)
- `variant` **InMem** — In-memory cache
- `variant` **Null** — Null cache
- `variant` **Redis** (needs feature `redis`) — Redis cache

### `Config`

- `fn` **credential**`(self: &Self, name: &str) -> Option<String>` — The credential at a dotted name (`smtp.password`) from the
- `fn` **from_folder**`(env: &Environment, path: &Path) -> Result<Self>` — Loads configuration settings from a folder for the specified
- `fn` **get_jwt_config**`(self: &Self) -> Result<&JWT>` — Get a reference to the JWT configuration
- `fn` **masked_json**`(self: &Self) -> Result<Value>` — The merged configuration as JSON with every secret replaced by
- `fn` **new**`(env: &Environment) -> Result<Self>` — Creates a new configuration instance based on the specified environment
- `fn` **settings**`(self: &Self) -> Result<T>` — Deserialize the `settings:` block into your own type

### `JWTLocation`

- `variant` **Bearer** — Authenticate using a Bearer token
- `variant` **Cookie** — Authenticate using a token stored in a cookie
- `variant` **Query** — Authenticate using a token passed as a query parameter

### `JWTLocationConfig`

- `variant` **Multiple** — Multiple authentication locations (tried in order)
- `variant` **Single** — Single authentication location

### `MailerLayout`

- `variant` **Enabled** — `false` turns the layout off; `true` is the default layout
- `variant` **Named** — A layout by name

### `MailerTls`

- `variant` **Implicit** — Implicit TLS: the connection is encrypted from the first byte (SMTPS,
- `variant` **None** — No transport security (cleartext). For local sinks like Mailpit only
- `variant` **Starttls** — Connect in cleartext, then upgrade with `STARTTLS` (the SMTP submission

### `OAuthStrategy`

- `variant` **Generic** — Any `OAuth2` / OIDC provider; `authorize_url`, `token_url` and
- `variant` **Github** — github.com, or GitHub Enterprise with `base_url`/`api_url`
- `variant` **Google** — Google (`OpenID` Connect)

### `OAuthTokenAuth`

- `variant` **Basic** — HTTP Basic auth (`client_secret_basic`)
- `variant` **Post** — `client_id`/`client_secret` in the form body (`client_secret_post`)

### `QueueConfig`

- `variant` **Postgres** (needs feature `postgres`) — Postgres queue (requires `postgres` feature)
- `variant` **Redis** — Redis queue
- `variant` **Sqlite** (needs feature `sqlite`) — Sqlite queue (requires `sqlite` feature)
- `fn` **dangerously_flush**`(self: &Self) -> bool` — Whether this queue is configured to discard all jobs on startup,

### `RedisRetentionConfig`

- `fn` **seconds**`(self: &Self, status: &JobStatus) -> Option<u64>` — How many seconds a job that got `status` is kept; `None` for good

### `RetentionConfig`

- `fn` **ages**`(self: &Self) -> Vec<(JobStatus, i64)>` — The finished statuses that have an age set, with that age in days

### `Server`

- `fn` **full_url**`(self: &Self) -> String` — The URL links to the app start with: `host` as

### `SessionStoreKind`

- `variant` **Cookie** — The whole session in one signed cookie. Stateless; cannot be revoked
- `variant` **Database** — A `loco_sessions` table in the app database (`sqlite` or `postgres`)
- `variant` **Redis** — Redis keys with a TTL (`redis` feature)
- `fn` **is_server_side**`(self: Self) -> bool` — Whether the session data lives on the server

### `SignatureEncoding`

- `variant` **Base64** — Standard base64 with padding
- `variant` **Hex** — Lowercase or uppercase hex

### `SmtpMailer`

- `fn` **tls_mode**`(self: &Self) -> MailerTls` — The TLS mode in use: [`SmtpMailer::tls`], else what

### `StorageConfig`

- `variant` **Aws** (needs feature `storage-s3`) — AWS S3 storage
- `variant` **Azure** (needs feature `storage-azure`) — Azure Blob storage
- `variant` **Gcp** (needs feature `storage-gcs`) — Google Cloud Storage
- `variant` **Local** — Local filesystem storage
- `variant` **Null** — Null storage: every operation errors. The default when no `storage:`

### `ValidationResponse`

- `variant` **Legacy** — `400` with `{"errors": {field: [{code, message, params}]}}`: the 1.x
- `variant` **UnprocessableEntity** — `422` with

### `WebhookScheme`

- `variant` **Hmac** — `HMAC-SHA256(secret, body)` in one header, after an optional prefix
- `variant` **Loco** — What Loco's own notification webhooks send: `X-Loco-Timestamp` and
- `variant` **Timestamped** — `t=<unix secs>,v1=<hex>[,v1=<hex>]` in one header, signing

### `WorkerMode`

- `variant` **BackgroundAsync** — Workers operate asynchronously in the background, processing tasks with
- `variant` **BackgroundQueue** — Workers operate asynchronously in the background, processing queued
- `variant` **ForegroundBlocking** — Workers operate in the foreground in the same process and block until
## `controller`

- `enum` **Constraint** — A condition a request must meet for the route to run; when none of a
- `enum` **Endpoint** — What a route runs
- `struct` **ErrorDetail**` { error: Option<String>, description: Option<String>, errors: Option<Box<Value>> }` — Structure representing details about an error
- `struct` **ErrorInfo**` { status: StatusCode, code: String, description: Option<String> }` — What an error response is, attached to it as a response extension by
- `struct` **Extras** — Extra routes of a resource, drawn by [`Resources::member`] and
- `struct` **HandlerTarget** — A handler a route runs, known by its type
- `trait` **IntoResources** — What [`RouteSet::resources`] and [`Resources::nest`] take: a
- `struct` **Json**
- `struct` **LayerFn** — Middleware for one route or one scope, kept so it can wrap either a
- `struct` **MountTarget** — A router or service mounted under the route's path
- `struct` **PathArgs** — The values that fill a route's `{params}`; build one with
- `struct` **PathNames**` { new: &str, edit: &str }` — The segments of the `new` and `edit` paths: Rails'
- `trait` **PathParams** — What [`path`] accepts as a route's parameters:
- `struct` **Pattern** — A route path, normalized and parsed: a leading `/`, no trailing `/`
- `struct` **RedirectTarget** — A redirect: the target path, filled from the request's parameters, and
- `struct` **Resources** — A resource: Rails' `resources :posts`, with its standard actions, extra
- `struct` **Route** — One route: Rails' `get "/posts/:id", to: "posts#show", as: "post"` as
- `struct` **RouteCheck** — What checking the routes found: errors stop the boot, warnings are
- `struct` **RouteInfo** — The route a request matched: its name, controller, action and the path
- `struct` **RouteSet** — The app's routes, as Rails' `RouteSet`: every route is a value that can
- `struct` **RouteTable** — Every route of the app, with the lookups over them. Cloning shares the
- `enum` **Segment** — One `/`-separated piece of a [`Pattern`]
- `struct` **Verbs** — The verbs a route answers: `GET`, `POST|PUT`, or every verb
- `fn` **bad_request**`(msg: T) -> Result<U>` — Return a bad request with a message
- `fn` **not_found**`() -> Result<T>` — return not found status code
- `fn` **path**`(handler: H, params: impl Trait) -> Result<String> where H: RouteHandler<T>` — The path of the route `handler` answers, with its `{params}` filled
- `fn` **unauthorized**`(msg: T) -> Result<U>` — Create an unauthorized error with a specified message

### `Constraint`

- `variant` **Param** — The parameter must match the regex in full: `("id", r"\d+")`
- `variant` **Request** — The request must pass the predicate (Rails' request lambda)
- `variant` **Subdomain** — The request must be for this subdomain

### `Endpoint`

- `variant` **Handler** — A handler function
- `variant` **Mount** — A nested router or tower service, served under the route's path
- `variant` **Redirect** — A redirect to another path

### `ErrorDetail`

- `fn` **new**`(error: T1, description: T2) -> Self` — Create a new `ErrorDetail` with the specified error and description
- `fn` **with_reason**`(error: T) -> Self` — Create an `ErrorDetail` with only an error reason and no description

### `ErrorInfo`

- `fn` **from_status**`(status: StatusCode) -> Self` — The info for a bare status with no body to describe it, such as the

### `Extras`

- `fn` **delete**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `DELETE path` runs `handler`
- `fn` **get**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `GET path` runs `handler`
- `fn` **patch**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `PATCH path` runs `handler`
- `fn` **post**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `POST path` runs `handler`
- `fn` **put**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `PUT path` runs `handler`

### `HandlerTarget`

- `fn` **id**`(self: &Self) -> TypeId` — The handler's type: what `path(posts::show, ..)` finds the route by
- `fn` **type_name**`(self: &Self) -> &str` — The handler's Rust path: `my_app::controllers::posts::show`

### `IntoResources`

- `fn` **into_resources**`(self: Self) -> Resources` — The resources

### `LayerFn`

- `fn` **name**`(self: &Self) -> &str` — The layer's type name, as `cargo loco routes --expanded` lists it

### `PathArgs`

- `fn` **named**`(pairs: impl Trait) -> Self where K: Into<String>, V: Display` — `(name, value)` pairs, one per `{param}`
- `fn` **none**`() -> Self` — No values: for a route without `{params}`
- `fn` **positional**`(value: impl Trait) -> Self` — One value, for a route with exactly one `{param}`

### `PathParams`

- `fn` **into_path_args**`(self: Self) -> PathArgs` — The values, positional or named

### `Pattern`

- `fn` **as_str**`(self: &Self) -> &str` — The path as axum receives it: `/api/posts/{id}`
- `fn` **fill**`(self: &Self, value: F) -> Result<String, String> where F: FnMut` — The path with each parameter filled by `value(name)`, percent-encoded
- `fn` **has_param**`(self: &Self, name: &str) -> bool` — Whether the path has a parameter named `name`
- `fn` **is_static**`(self: &Self) -> bool` — Whether the path has no parameter
- `fn` **params**`(self: &Self) -> impl Trait` — The parameter names, in order: `["post_id", "id"]`
- `fn` **parse**`(path: &str) -> Self` — Parses `path`. `posts/{id}/` and `/posts//{id}` both become
- `fn` **problems**`(self: &Self) -> &[String]` — What is wrong with the path, one message each; empty when nothing is
- `fn` **root**`() -> Self` — The root path, `/`
- `fn` **segments**`(self: &Self) -> &[Segment]` — The segments, in order. The root has none
- `fn` **under**`(self: &Self, prefix: &Self) -> Self` — This path under `prefix`: `/posts` under `/api` is `/api/posts`

### `RedirectTarget`

- `fn` **status**`(self: &Self) -> u16` — The status, `301` unless the route said otherwise
- `fn` **to**`(self: &Self) -> &Pattern` — The target path: `/new/{id}`

### `Resources`

- `fn` **collection**`(self: &mut Self, draw: F) -> &mut Self where F: FnOnce` — Extra routes on the whole collection: `/posts/search`, named
- `fn` **constraint**`(self: &mut Self, param: impl Trait, regex: impl Trait) -> &mut Self` — Requires the parameter `param` of this resource's routes to match
- `fn` **constraint_fn**`(self: &mut Self, check: F) -> &mut Self where F: Fn + Send + Sync` — Requires every request to this resource to pass `check`
- `fn` **create**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `POST /posts`: creates one
- `fn` **defaults**`(self: &mut Self, defaults: I) -> &mut Self where I: IntoIterator<Item = (&str, &str)>` — Default parameters for every route of this resource
- `fn` **destroy**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `DELETE /posts/{id}`: removes one
- `fn` **edit**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `GET /posts/{id}/edit`: the form to change one
- `fn` **index**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `GET /posts`: the list
- `fn` **layer**`(self: &mut Self, layer: L) -> &mut Self where L: Layer<Route> + Clone + Send + Sync, L::Service: Service<Request> + Clone + Send + Sync, L::Service::Response: IntoResponse, L::Service::Error: Into<Infallible>, L::Service::Future: Send` — Wraps every route of this resource, nested ones included, in `layer`
- `fn` **member**`(self: &mut Self, draw: F) -> &mut Self where F: FnOnce` — Extra routes on one record: `/posts/{id}/publish`, named
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — Names the resource's routes after `name` instead of the module's:
- `fn` **nest**`(self: &mut Self, child: impl Trait) -> &mut Self` — Draws `child` under this resource's member:
- `fn` **new**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `GET /posts/new`: the form for a new one
- `fn` **param**`(self: &mut Self, param: &str) -> &mut Self` — Keys the member routes by `{param}` instead of `{id}`: Rails'
- `fn` **path**`(self: &mut Self, path: impl Trait) -> &mut Self` — Serves the resource under `/{path}`: Rails' `path: "articles"`
- `fn` **path_names**`(self: &mut Self, names: PathNames) -> &mut Self` — Renames the `new` and `edit` path segments
- `fn` **plural**`(name: &str) -> Self` — A plural resource named `name` (`"posts"`; a path such as
- `fn` **shallow**`(self: &mut Self) -> &mut Self` — Draws nested resources' member routes at the top (`/comments/{id}`)
- `fn` **show**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `GET /posts/{id}`: shows one
- `fn` **singular**`(name: &str) -> Self` — A singular resource named `name` (`"profile"`): one per user or per
- `fn` **subdomain**`(self: &mut Self, name: impl Trait) -> &mut Self` — Requires every request to this resource to be for the subdomain `name`: Rails'
- `fn` **update**`(self: &mut Self, handler: H) -> &mut Self where H: RouteHandler<T>` — `PATCH` and `PUT /posts/{id}`: changes one
- `fn` **with**`(self: &mut Self, concern: F) -> &mut Self where F: FnOnce` — Applies a reusable set of routes: Rails' `concern`. The concern is a

### `Route`

- `fn` **action**`(self: &Self) -> &str` — The action: `show`. Empty for a redirect, a mount or a closure
- `fn` **constraint**`(self: &mut Self, param: impl Trait, regex: impl Trait) -> &mut Self` — Requires `param` to match `regex` in full: Rails' `constraints: { id:
- `fn` **constraint_fn**`(self: &mut Self, check: F) -> &mut Self where F: Fn + Send + Sync` — Requires the request to pass `check`: Rails' constraint lambda
- `fn` **constraints**`(self: &Self) -> &[Constraint]` — The constraints, the route's own and its scopes'
- `fn` **controller**`(self: &Self) -> &str` — The controller path: `api/posts`. Empty for a redirect, a mount or a
- `fn` **default_params**`(self: &Self) -> &[(&str, &str)]` — The default parameters: `[("format", "json")]`
- `fn` **defaults**`(self: &mut Self, defaults: I) -> &mut Self where I: IntoIterator<Item = (&str, &str)>` — Default parameters, read by `Format`:
- `fn` **endpoint**`(self: &Self) -> &Endpoint` — What the route runs
- `fn` **handler_id**`(self: &Self) -> Option<TypeId>` — The handler's type, for a route that runs a handler
- `fn` **layer**`(self: &mut Self, layer: L) -> &mut Self where L: Layer<AxumRoute> + Clone + Send + Sync, L::Service: Service<Request> + Clone + Send + Sync, L::Service::Response: IntoResponse, L::Service::Error: Into<Infallible>, L::Service::Future: Send` — Wraps this route alone in `layer`, inside any scope layers
- `fn` **layers**`(self: &Self) -> &[LayerFn]` — The middleware around this route, outermost first: scope layers,
- `fn` **name**`(self: &mut Self, name: impl Trait) -> &mut Self` — Names the route: Rails' `as:`. Inside a namespace the namespace's
- `fn` **param**`(self: &mut Self, param: &str) -> &mut Self` — Keys the record by `param` instead of `id`: Rails' `param: :slug`
- `fn` **param_name**`(self: &Self) -> &str` — The parameter that holds the record key: `id`, or what
- `fn` **path**`(self: &Self) -> &Pattern` — The full path, scopes included: `/api/posts/{id}`
- `fn` **rate_limit**`(self: &mut Self, to: u32, within: Duration) -> &mut Self` — Answers `429` to the requests over `to` from one address in `within`:
- `fn` **route_name**`(self: &Self) -> Option<&str>` — The name, scope prefixes included: `api_post`. Scope prefixes are
- `fn` **source**`(self: &Self) -> &Location` — Where the route was drawn: the file and line of the drawing call
- `fn` **subdomain**`(self: &mut Self, name: impl Trait) -> &mut Self` — Requires the request to be for the subdomain `name`: Rails'
- `fn` **to_action**`(self: &Self) -> String` — The route as `controller#action` (`api/posts#show`), as Rails prints
- `fn` **verbs**`(self: &Self) -> Verbs` — The verbs it answers

### `RouteCheck`

- `fn` **errors**`(self: &Self) -> &[String]` — The problems that stop the boot
- `fn` **into_result**`(self: Self) -> Result<Vec<String>>` — Errors as one `Err`, every one of them listed
- `fn` **is_ok**`(self: &Self) -> bool` — Whether there is no error (warnings may remain)
- `fn` **warnings**`(self: &Self) -> &[String]` — The problems that are only logged

### `RouteInfo`

- `fn` **action**`(self: &Self) -> &str` — The action (`"show"`)
- `fn` **controller**`(self: &Self) -> &str` — The controller path (`"api/posts"`)
- `fn` **default_param**`(self: &Self, name: &str) -> Option<&str>` — The value the route's `defaults` give the parameter `name`. The
- `fn` **name**`(self: &Self) -> Option<&str>` — The route's name (`"api_post"`), if it has one
- `fn` **new**`(controller: &str, action: &str) -> Self` — The route info for `controller#action`, keyed by the `id` parameter
- `fn` **of**`(parts: &Parts) -> Option<&Self>` — The route info of the request these parts belong to, if its route
- `fn` **param**`(self: &Self) -> &str` — The path parameter that holds the record key (`"id"`)
- `fn` **with_defaults**`(self: Self, defaults: Vec<(&str, &str)>) -> Self` — The same route, with its default parameters (`("format", "json")`):
- `fn` **with_name**`(self: Self, name: impl Trait) -> Self` — The same route, named `name` (`"api_post"`)
- `fn` **with_param**`(self: Self, param: &str) -> Self` — The same route, with its record key in the `param` path parameter

### `RouteSet`

- `fn` **allow_unauthenticated** (needs feature `auth`)`(self: &mut Self, draw: F) -> &mut Self where F: FnOnce` — Draws `draw` with its routes open to signed-out requests, under a
- `fn` **any**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — Every verb at `path` runs `handler`: Rails' `match via: :all`
- `fn` **check**`(self: &Self) -> RouteCheck` — Runs every check the boot runs: errors (a verb and path drawn twice,
- `fn` **constraint_fn**`(self: &mut Self, check: F) -> &mut Self where F: Fn + Send + Sync` — Requires every request to the current scope to pass `check`: Rails'
- `fn` **defaults**`(self: &mut Self, defaults: I) -> &mut Self where I: IntoIterator<Item = (&str, &str)>` — Default parameters for every route of the current scope: Rails'
- `fn` **delete**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `DELETE path` runs `handler`
- `fn` **entries**`(self: &Self) -> &[Route]` — The routes, in the order they were drawn. Names inside a scope that is
- `fn` **find**`(self: &Self, name: &str) -> Option<&Route>` — The route named `name` (`"api_post"`)
- `fn` **find_mut**`(self: &mut Self, name: &str) -> Option<&mut Route>` — The route named `name`, to change it
- `fn` **get**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `GET path` (and `HEAD`) runs `handler`: Rails' `get`
- `fn` **head**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `HEAD path` runs `handler`
- `fn` **into_router**`(self: Self, ctx: &AppContext) -> Result<Router<AppContext>>` — Checks the routes and builds the axum router that serves them, each
- `fn` **is_empty**`(self: &Self) -> bool` — Whether there are none
- `fn` **iter**`(self: &Self) -> Iter<Route>` — The routes, in the order they were drawn
- `fn` **layer**`(self: &mut Self, layer: L) -> &mut Self where L: Layer<AxumRoute> + Clone + Send + Sync, L::Service: Service<Request> + Clone + Send + Sync, L::Service::Response: IntoResponse, L::Service::Error: Into<Infallible>, L::Service::Future: Send` — Wraps every route of the current scope in `layer`: middleware for one
- `fn` **len**`(self: &Self) -> usize` — How many routes there are
- `fn` **mount**`(self: &mut Self, path: &str, router: Router) -> &mut Route` — Serves `router` under `path`, every verb: Rails' `mount`. The router
- `fn` **mount_service**`(self: &mut Self, path: &str, service: S) -> &mut Route where S: Service<Request, Error = Infallible> + Clone + Send + Sync, S::Response: IntoResponse, S::Future: Send` — Serves any tower service under `path`, every verb
- `fn` **name_prefix**`(self: &mut Self, name: impl Trait) -> &mut Self` — Prefixes the names of the routes in the current scope with `name_`:
- `fn` **namespace**`(self: &mut Self, name: &str, draw: F) where F: FnOnce` — Draws `draw` under `/name`, with route names prefixed `name_`: Rails'
- `fn` **new**`() -> Self` — An empty set
- `fn` **on**`(self: &mut Self, verbs: impl Trait, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — The given verbs at `path` run `handler`: Rails' `match via: [:get,
- `fn` **options**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `OPTIONS path` runs `handler`
- `fn` **patch**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `PATCH path` runs `handler`
- `fn` **post**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `POST path` runs `handler`
- `fn` **put**`(self: &mut Self, path: &str, handler: H) -> &mut Route where H: RouteHandler<T>` — `PUT path` runs `handler`
- `fn` **redirect**`(self: &mut Self, path: &str, to: &str, status: u16) -> &mut Route` — `GET path` redirects to `to`, with each `{param}` of `to` filled from
- `fn` **remove**`(self: &mut Self, name: &str) -> Result<Route>` — Removes the route named `name` and returns it
- `fn` **replace**`(self: &mut Self, name: &str, handler: H) -> Result<&mut Route> where H: RouteHandler<T>` — Makes the route named `name` run `handler`, keeping its path, verbs,
- `fn` **resolve** (needs feature `postgres` or `sqlite`)`(self: &mut Self, handler: impl Trait) -> &mut Self` — Links records of type `M` to the route of `handler`, so `ctx.routes.path_for(&post)`
- `fn` **resource**`(self: &mut Self, resource: impl Trait)` — Draws a singular resource (see `resource!`)
- `fn` **resources**`(self: &mut Self, resources: impl Trait)` — Draws `resources` (see `resources!`): the
- `fn` **root**`(self: &mut Self, handler: H) -> &mut Route where H: RouteHandler<T>` — `GET /` runs `handler`, named `root`: Rails' `root to:`. Inside a
- `fn` **scope**`(self: &mut Self, path: &str, draw: F) where F: FnOnce` — Draws `draw` under `path`, names unchanged: Rails' `scope "/path"`
- `fn` **subdomain**`(self: &mut Self, name: impl Trait) -> &mut Self` — Requires every request to the current scope to be for the subdomain `name`: Rails'

### `RouteTable`

- `fn` **find**`(self: &Self, name: &str) -> Option<&Route>` — The route named `name`
- `fn` **from_routes**`(routes: &RouteSet) -> Self` — The table of `routes`, with the set-wide name prefix, layers,
- `fn` **is_empty**`(self: &Self) -> bool` — Whether no route is drawn
- `fn` **len**`(self: &Self) -> usize` — The number of routes
- `fn` **new**`(routes: Vec<Route>) -> Self` — The table of `routes`, in drawing order
- `fn` **path**`(self: &Self, handler: H, params: impl Trait) -> Result<String> where H: RouteHandler<T>` — The path of the route `handler` answers, its `{params}` filled:
- `fn` **path_by_name**`(self: &Self, name: &str, params: &BTreeMap<String, String>) -> Result<String>` — Like `path`, with the handler given by name: the full
- `fn` **path_for** (needs feature `postgres` or `sqlite`)`(self: &Self, record: &M) -> Result<String>` — Where `record` lives: the route linked to its type with
- `fn` **path_named**`(self: &Self, name: &str, params: impl Trait) -> Result<String>` — The path of the route named `name` (`post`, `new_post_comment`)
- `fn` **recognize**`(self: &Self, method: &Method, path: &str) -> Option<Recognized>` — The route that answers `method` at `path`, with the values the path
- `fn` **resolve** (needs feature `postgres` or `sqlite`)`(self: Self, _handler: H) -> Self where H: RouteHandler<T>` — Links records of type `M` to `handler`, so
- `fn` **routes**`(self: &Self) -> &[Route]` — Every route, in drawing order
- `fn` **url**`(self: &Self, handler: H, params: impl Trait) -> Result<String> where H: RouteHandler<T>` — `path` with the configured host in front
- `fn` **url_named**`(self: &Self, name: &str, params: impl Trait) -> Result<String>` — `path_named` with the configured host in front
- `fn` **with_host**`(self: Self, host: impl Trait) -> Self` — The same table with `host` (`http://localhost:5150`) in front of the

### `Segment`

- `variant` **Glob** — A glob that takes the rest of the path: `{*path}`
- `variant` **Param** — A parameter that fills the segment: `{id}`
- `variant` **Static** — Literal text: `posts`

### `Verbs`

- `fn` **allows**`(self: Self, method: &Method) -> bool` — Whether `method` is answered by these verbs
- `fn` **contains**`(self: Self, other: Self) -> bool` — Whether every verb in `other` is in `self`
- `fn` **is_any**`(self: Self) -> bool` — Whether this answers every verb
- `fn` **is_empty**`(self: Self) -> bool` — Whether no verb is set
- `fn` **methods**`(self: Self) -> Vec<Method>` — The verbs, as methods, in the order Rails prints them. [`Verbs::ANY`]
- `fn` **overlaps**`(self: Self, other: Self) -> bool` — Whether `self` and `other` share a verb. `GET` and `HEAD` overlap,
## `controller::extractor::app`

- `struct` **Service** — A service the app registered in `ctx.shared_store`, usually in
- `struct` **Settings** — The config's `settings:` block as `T`, parsed once per process (see
## `controller::extractor::record` (needs feature `postgres` or `sqlite`)

- `struct` **Record** — The record whose key is in the request's path, found by primary key
## `controller::extractor::valid`

- `enum` **Invalid** — Why [`Valid`] or [`ValidWith`] rejected a request
- `struct` **Rules** (needs feature `postgres` or `sqlite`) — Collects the failures of database-backed rules
- `struct` **Valid** — Extracts `E` (`Json<T>`, `Form<T>` or `Query<T>`) and runs `T`'s
- `trait` **ValidPayload** — An extractor [`Valid`] and [`ValidWith`] can wrap: `Json<T>`, `Form<T>` or
- `struct` **ValidWith** (needs feature `postgres` or `sqlite`) — [`Valid`], plus the database-backed rules of [`ValidateWith`]
- `trait` **ValidateWith** (needs feature `postgres` or `sqlite`) — Rules that need the database: "this slug is taken", "that category

### `Invalid`

- `variant` **Body** — The input could not be read or parsed: a malformed body, a missing
- `variant` **Failed** — A [`ValidateWith`] rule could not be checked, for example because the
- `variant` **Fields** — The input parsed, and one or more rules failed
- `fn` **errors**`(self: &Self) -> Option<&ModelValidationErrors>` — The failed rules, when the input parsed and failed them
- `fn` **flash** (needs feature `auth`)`(self: Self, session: Session) -> Result<Session>` — Flashes the errors and the submitted input for the next page, where
- `fn` **flash_errors** (needs feature `auth`)`(self: Self, session: Session) -> Result<Session>` — [`Invalid::flash`] without the submitted input, for a client that

### `Rules` (needs feature `postgres` or `sqlite`)

- `fn` **add**`(self: &mut Self, field: &str, error: ValidationError)` — Records a failure on `field`, for a custom check
- `fn` **db**`(self: &Self) -> &Db` — The connection, for a check the built-in rules do not cover. Record
- `fn` **exists**`(self: &mut Self, field: &str, condition: Cond<M>) -> Result<()>` — Fails `field` with "does not exist" when no row of `M` matches
- `fn` **finish**`(self: Self) -> Result<(), ModelValidationErrors>` — The outcome: `Ok` when every rule passed, the failures otherwise. In
- `fn` **is_empty**`(self: &Self) -> bool` — `true` when no rule has failed so far
- `fn` **new**`(db: &Db) -> Self` — An empty set of failures, checking against `db`
- `fn` **unique**`(self: &mut Self, field: &str, condition: Cond<M>) -> Result<()>` — Fails `field` with "has already been taken" when a row of `M` matches
- `fn` **unique_except**`(self: &mut Self, field: &str, condition: Cond<M>, this: Cond<M>) -> Result<()>` — `unique` for an update: the row matching `this` (usually

### `ValidPayload`

- `fn` **inner**`(self: &Self) -> &Self::Inner` — The extracted params

### `ValidateWith` (needs feature `postgres` or `sqlite`)

- `fn` **validate_with**`(self: &Self, rules: &mut Rules) -> impl Trait` — Checks the rules, recording each failure on `rules`
## `controller::extractor::webhook` (needs feature `auth`)

- `const` **HMAC_HEADER** — Default signature header of [`WebhookScheme::Hmac`] (GitHub's)
- `const` **LOCO_SIGNATURE_HEADER** — Signature header of [`WebhookScheme::Loco`]
- `const` **LOCO_TIMESTAMP_HEADER** — Timestamp header of [`WebhookScheme::Loco`]
- `struct` **SignedWebhook** — A request body whose signature has been verified against
- `const` **TIMESTAMPED_HEADER** — Default signature header of [`WebhookScheme::Timestamped`] (Stripe's)
- `enum` **WebhookError** — Why a webhook was refused
- `trait` **WebhookSource** — Names the `webhooks:` config entry a [`SignedWebhook`] verifies against
- `fn` **sign**`(config: &Webhook, body: &[u8], now: i64) -> Vec<(String, String)>` — The headers a sender would attach to `body` at `now` (Unix seconds) under
- `fn` **verify**`(config: &Webhook, headers: &HeaderMap, body: &[u8], now: i64) -> Result<(), WebhookError>` — Checks that `headers` carry a valid signature of `body` under `config`, at

### `SignedWebhook<S>`

- `fn` **body**`(self: &Self) -> &Bytes` — The verified raw body
- `fn` **header**`(self: &Self, name: &str) -> Option<&str>` — One request header as text, if present and valid UTF-8
- `fn` **headers**`(self: &Self) -> &HeaderMap` — The request headers (event name, delivery ID, ...)
- `fn` **into_body**`(self: Self) -> Bytes` — Takes the verified raw body
- `fn` **json**`(self: &Self) -> Result<T>` — Parses the verified body as JSON

### `WebhookError`

- `variant` **EmptySecret** — The configured secret is empty
- `variant` **Expired** — The signed timestamp is outside the tolerance window
- `variant` **Malformed** — The signature header could not be parsed
- `variant` **Mismatch** — The signature does not sign this body under the secret
- `variant` **MissingHeader** — A header the scheme needs is absent
- `variant` **NotConfigured** — No `webhooks.<name>` entry in the config
## `controller::form` (needs feature `postgres` or `sqlite`)

- `trait` **DateTimeInput** — A column a `datetime-local` input fills: [`Timestamp`], which reads the
- `fn` **blank_as_none**`(deserializer: D) -> Result<Option<T>, D::Error> where D: Deserializer, T: DeserializeOwned` — `None` for an empty input, as Rails reads one for a nullable number or
- `fn` **datetime**`(deserializer: D) -> Result<T, D::Error> where D: Deserializer, T: DateTimeInput` — A time from a `datetime-local` input
- `fn` **datetime_or_none**`(deserializer: D) -> Result<Option<T>, D::Error> where D: Deserializer, T: DateTimeInput` — [`datetime`], with `None` for an empty input
- `fn` **json**`(deserializer: D) -> Result<T, D::Error> where D: Deserializer, T: DeserializeOwned` — A value typed as JSON
- `fn` **json_or_none**`(deserializer: D) -> Result<Option<T>, D::Error> where D: Deserializer, T: DeserializeOwned` — [`json()`], with `None` for an empty input

### `DateTimeInput`

- `fn` **from_input**`(text: &str) -> Option<Self>` — The value of the input's text, or `None` when it is not a time
## `controller::format`

- `trait` **JsonBody** — What [`json()`] sends: any type that is [`Serialize`]. The trait is here for the error a type
- `struct` **RenderBuilder**
- `struct` **Responder** — Built by [`respond_to`]; see there
- `fn` **empty**`() -> Result<Response>` — Returns an empty response
- `fn` **empty_json**`() -> Result<Response>` — Respond with empty json (`{}`)
- `fn` **html**`(content: &str) -> Result<Response>` — Returns an HTML response
- `fn` **json**`(t: T) -> Result<Response>` — Returns a JSON response containing the provided data
- `fn` **redirect**`(to: &str) -> Result<Response>` — Returns an redirect response
- `fn` **render**`() -> RenderBuilder`
- `fn` **respond_to**`(format: &RespondTo) -> Responder` — Answers one action in the format the request asked for, like Rails'
- `fn` **respond_with**`(v: &V, format: &RespondTo, key: &str, data: S) -> Result<Response> where V: ViewRenderer, S: JsonBody` — Renders `key` with `data` for a browser, or `data` itself as JSON for a
- `fn` **template**`(template: &str, data: S) -> Result<Response> where S: Serialize` — Render template from string
- `fn` **text**`(t: &str) -> Result<Response>` — Returns a response containing the provided text
- `fn` **view**`(v: &V, key: &str, data: S) -> Result<Response> where V: ViewRenderer, S: Serialize` — Render template located by `key`
- `fn` **yaml**`(content: &str) -> Result<Response>` — Returns a YAML response

### `RenderBuilder`

- `fn` **cookies**`(self: Self, cookies: &[Cookie]) -> Result<Self>` — Add a collection of cookies to the response
- `fn` **empty**`(self: Self) -> Result<Response>` — Finalize and return an empty response
- `fn` **etag**`(self: Self, etag: &str) -> Result<Self>` — Add an etag
- `fn` **header**`(self: Self, key: K, value: V) -> Self where HeaderName: TryFrom<K>, HeaderName::Error: Into<Error>, HeaderValue: TryFrom<V>, HeaderValue::Error: Into<Error>` — Add a single header
- `fn` **html**`(self: Self, content: &str) -> Result<Response>` — Finalize and return a HTML response
- `fn` **json**`(self: Self, item: T) -> Result<Response> where T: JsonBody` — Finalize and return a JSON response
- `fn` **new**`() -> Self`
- `fn` **redirect**`(self: Self, to: &str) -> Result<Response>` — Finalize and redirect request
- `fn` **redirect_with_header_key**`(self: Self, key: K, to: &str) -> Result<Response> where K: TryInto<HeaderName>, K::Error: Into<Error>` — Finalizes the HTTP response and redirects to a specified location using
- `fn` **response**`(self: Self) -> Builder` — Get an Axum response builder (escape hatch, leaving this builder)
- `fn` **session** (needs feature `auth`)`(self: Self, session: Session) -> Result<Self>` — Send `session` with the response: what the handler changed in it, and
- `fn` **status**`(self: Self, status: T) -> Self where StatusCode: TryFrom<T>, StatusCode::Error: Into<Error>` — Add a status code
- `fn` **template**`(self: Self, template: &str, data: S) -> Result<Response> where S: Serialize` — Render template located by `key`
- `fn` **text**`(self: Self, content: &str) -> Result<Response>` — Finalize and return a text response
- `fn` **view**`(self: Self, v: &V, key: &str, data: S) -> Result<Response> where V: ViewRenderer, S: Serialize` — Render template located by `key`

### `Responder`

- `fn` **any**`(self: Self, f: F) -> Self where F: FnOnce` — The answer for any format no earlier branch took, like Rails'
- `fn` **html**`(self: Self, f: F) -> Self where F: FnOnce` — The answer for a browser (`text/html`)
- `fn` **json**`(self: Self, f: F) -> Self where F: FnOnce` — The answer for `application/json`, `.json` paths and the JSON
- `fn` **render**`(self: Self) -> Result<Response>` — The chosen branch's response
- `fn` **xml**`(self: Self, f: F) -> Self where F: FnOnce` — The answer for `application/xml` or `text/xml`
## `controller::inertia`

- `struct` **Inertia** — Inertia for one request. Take it as a handler argument
- `struct` **InertiaConfig** — The app's Inertia settings, registered in
- `const` **PLACEHOLDER** — The placeholder in the HTML shell that becomes the page element
- `const` **X_INERTIA** — Request header: the request comes from the Inertia client
- `const` **X_INERTIA_ERROR_BAG** — Request header: the name the page wants its validation errors under
- `const` **X_INERTIA_LOCATION** — Response header: a client-side visit to an address the client must load
- `const` **X_INERTIA_PARTIAL_COMPONENT** — Request header: the component a partial reload is for
- `const` **X_INERTIA_PARTIAL_DATA** — Request header: the props a partial reload asks for
- `const` **X_INERTIA_PARTIAL_EXCEPT** — Request header: the props a partial reload leaves out
- `const` **X_INERTIA_REDIRECT** — Response header: a page of this app the client must visit, when a plain
- `const` **X_INERTIA_VERSION** — Request header: the asset version the client has. Also on the `409` that

### `Inertia`

- `fn` **is_inertia**`(self: &Self) -> bool` — Whether the request comes from the Inertia client rather than a
- `fn` **location**`(self: &Self, to: &str) -> Result<Response>` — Send the client to an address it must load itself, such as another
- `fn` **page**`(self: &Self, component: &str, props: impl Trait) -> Result<Value>` — The page object of the protocol: `component`, `props`, `url`,
- `fn` **redirect**`(self: &Self, to: &str) -> Result<Response>` — Send the client to `to`, inside the app: `303` after a `PUT`, `PATCH`
- `fn` **render**`(self: &Self, component: &str, props: impl Trait) -> Result<Response>` — The page `component` with `props`, which must serialize to a JSON
- `fn` **session** (needs feature `auth`)`(self: Self, session: Session) -> Result<Self>` — Send `session` with the response: what the handler changed in it, and
- `fn` **share**`(self: Self, key: &str, value: impl Trait) -> Self` — Props every page of this request carries, besides its own (Rails'

### `InertiaConfig`

- `fn` **from_file**`(path: impl Trait) -> Self` — Takes the shell from the HTML file the frontend build writes, and a
- `fn` **new**`(version: impl Trait) -> Self` — A config whose asset version is `version`, with the default shell
- `fn` **share**`(self: Self, key: &str, value: impl Trait) -> Self` — A prop every page of the app carries, such as the app's name
- `fn` **shell**`(self: Self, shell: impl Trait) -> Self` — The HTML a browser visit gets. [`PLACEHOLDER`] (`@inertia`) is replaced
## `controller::jobs_dashboard`

- `struct` **Filter**
- `fn` **draw**`(routes: &mut RouteSet)` — Draws the dashboard; the boot does, unless the app has a route at the same
- `fn` **index**`(__arg0: State<AppContext>, __arg1: Query<Filter>) -> Result<Response>` — `GET /_loco/jobs`, filtered by `?queue=` and `?status=`
- `fn` **show**`(__arg0: State<AppContext>, __arg1: Path<String>) -> Result<Response>` — `GET /_loco/jobs/{id}`: one job
## `controller::middleware`

- `struct` **Config**` { compression: Option<Compression>, etag: Option<Etag>, limit_payload: Option<LimitPayload>, logger: Option<Config>, catch_panic: Option<CatchPanic>, timeout_request: Option<TimeOut>, cors: Option<Cors>, static_assets: Option<StaticAssets>, spa: Option<Spa>, secure_headers: Option<SecureHeader>, remote_ip: Option<RemoteIpMiddleware>, fallback: Option<Fallback>, request_id: Option<RequestId>, method_override: Option<Config>, respond_to: Option<Config>, forgery_protection: Option<ForgeryProtection> }` — Server middleware configuration structure
- `trait` **MiddlewareLayer** — Trait representing the behavior of middleware components in the application
- `struct` **MiddlewareStack** — The ordered middleware of an app, outermost first: Rails'
- `fn` **build_stack**`(ctx: &AppContext) -> Result<MiddlewareStack>` — The stack `H` serves: [`default_stack`] edited by
- `fn` **default_stack**`(ctx: &AppContext) -> MiddlewareStack` — The built-in middleware as a [`MiddlewareStack`], outermost first, each

### `MiddlewareLayer`

- `fn` **apply**`(self: &Self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>>` — Applies the middleware to the given Axum router and returns the modified
- `fn` **config**`(self: &Self) -> Result<Value>` — Returns middleware config
- `fn` **is_enabled**`(self: &Self) -> bool` — Returns whether the middleware is enabled or not
- `fn` **name**`(self: &Self) -> &str` — Returns the name of the middleware

### `MiddlewareStack`

- `fn` **check**`(self: &Self) -> Result<()>` — Every anchor an `insert_*`, `swap` or `remove` named that was not in
- `fn` **contains**`(self: &Self) -> bool` — Whether a layer of type `M` is in the stack
- `fn` **insert_after**`(self: &mut Self, layer: impl Trait) -> &mut Self` — Adds `layer` just inside the `M` layer, so it sees requests after
- `fn` **insert_before**`(self: &mut Self, layer: impl Trait) -> &mut Self` — Adds `layer` just outside the `M` layer, so it sees requests before
- `fn` **into_layers**`(self: Self) -> Vec<Box<dyn MiddlewareLayer>>` — The layers in the order they are applied to the router: innermost
- `fn` **is_empty**`(self: &Self) -> bool` — Whether the stack has no layers
- `fn` **len**`(self: &Self) -> usize` — The number of layers
- `fn` **names**`(self: &Self) -> Vec<&str>` — The names of the layers, outermost first, as `cargo loco middleware`
- `fn` **new**`() -> Self` — An empty stack
- `fn` **push**`(self: &mut Self, layer: L) -> &mut Self` — Adds `layer` at the inner end, next to the routes (Rails' `use`)
- `fn` **remove**`(self: &mut Self) -> &mut Self` — Removes the `M` layer (Rails' `delete`)
- `fn` **swap**`(self: &mut Self, layer: impl Trait) -> &mut Self` — Replaces the `M` layer with `layer`, in the same place (Rails'
- `fn` **type_names**`(self: &Self) -> Vec<&str>` — The Rust type each layer was added as, outermost first
- `fn` **unshift**`(self: &mut Self, layer: L) -> &mut Self` — Adds `layer` at the outer end, before everything else (Rails'
## `controller::middleware::auth_session` (needs feature `auth`)

- `struct` **AuthSession**` { enable: bool }` — The `auth_session` middleware

### `AuthSession`

- `fn` **new**`(ctx: &AppContext) -> Self` — Enabled when the configured session store is server-side
## `controller::middleware::catch_panic`

- `struct` **CatchPanic**` { enable: bool }`
## `controller::middleware::compression`

- `struct` **Compression**` { enable: bool }`
## `controller::middleware::content_security_policy`

- `struct` **ContentSecurityPolicy**` { default_src: Option<Vec<String>>, script_src: Option<Vec<String>>, style_src: Option<Vec<String>>, img_src: Option<Vec<String>>, font_src: Option<Vec<String>>, connect_src: Option<Vec<String>>, media_src: Option<Vec<String>>, object_src: Option<Vec<String>>, frame_src: Option<Vec<String>>, child_src: Option<Vec<String>>, worker_src: Option<Vec<String>>, manifest_src: Option<Vec<String>>, base_uri: Option<Vec<String>>, form_action: Option<Vec<String>>, frame_ancestors: Option<Vec<String>>, upgrade_insecure_requests: bool, report_uri: Option<String>, report_only: bool, nonce_directives: Vec<String> }` — The policy. See the module docs
- `struct` **CspNonce** — This request's nonce. As an argument of a handler it fails with a `500`
- `struct` **Middleware** — The `content_security_policy` middleware: `server.csp`

### `ContentSecurityPolicy`

- `fn` **base_uri**`(self: Self, sources: impl Trait) -> Self` — What `<base>` may point at
- `fn` **child_src**`(self: Self, sources: impl Trait) -> Self` — Where workers and frames load from
- `fn` **connect_src**`(self: Self, sources: impl Trait) -> Self` — What scripts may connect to (`fetch`, `WebSocket`)
- `fn` **default_src**`(self: Self, sources: impl Trait) -> Self` — The sources of everything without a directive of its own
- `fn` **font_src**`(self: Self, sources: impl Trait) -> Self` — Where fonts load from
- `fn` **form_action**`(self: Self, sources: impl Trait) -> Self` — Where forms may post
- `fn` **frame_ancestors**`(self: Self, sources: impl Trait) -> Self` — Who may frame the page
- `fn` **frame_src**`(self: Self, sources: impl Trait) -> Self` — What the page may frame
- `fn` **header_value**`(self: &Self, nonce: &str) -> String` — The header's value for a request with `nonce`
- `fn` **img_src**`(self: Self, sources: impl Trait) -> Self` — Where images load from
- `fn` **manifest_src**`(self: Self, sources: impl Trait) -> Self` — Where the web app manifest loads from
- `fn` **media_src**`(self: Self, sources: impl Trait) -> Self` — Where audio and video load from
- `fn` **new**`() -> Self` — An empty policy: no header is sent until a directive is set
- `fn` **nonce_directives**`(self: Self, names: impl Trait) -> Self` — The directives that get the nonce (`["script_src", "style_src"]`)
- `fn` **object_src**`(self: Self, sources: impl Trait) -> Self` — Where plugins load from; `none` is the usual value
- `fn` **report_only**`(self: Self) -> Self` — Reports violations without blocking anything
- `fn` **report_uri**`(self: Self, uri: impl Trait) -> Self` — Posts violations to `uri`
- `fn` **script_src**`(self: Self, sources: impl Trait) -> Self` — Where scripts load from
- `fn` **style_src**`(self: Self, sources: impl Trait) -> Self` — Where styles load from
- `fn` **upgrade_insecure_requests**`(self: Self) -> Self` — Loads `http:` resources over `https:`
- `fn` **worker_src**`(self: Self, sources: impl Trait) -> Self` — Where workers load from

### `Middleware`

- `fn` **new**`(policy: Option<ContentSecurityPolicy>) -> Self` — Sends `policy`; `None` leaves the middleware off
## `controller::middleware::cors`

- `struct` **Cors**` { enable: bool, allow_origins: Vec<String>, allow_headers: Vec<String>, allow_methods: Vec<String>, expose_headers: Vec<String>, allow_credentials: bool, max_age: Option<u64>, vary: Vec<String> }` — CORS middleware configuration

### `Cors`

- `fn` **cors**`(self: &Self) -> Result<CorsLayer>` — Creates cors layer
## `controller::middleware::error_pages`

- `struct` **ErrorPages** — The error pages middleware; see the module docs
- `fn` **error_pages_middleware**`(req: Request, next: Next) -> Response` — Renders `errors/<status>.html` for a browser's error response

### `ErrorPages`

- `fn` **new**`(ctx: &AppContext) -> Self` — On unless `errors.pages: false` is set
## `controller::middleware::etag`

- `struct` **Etag**` { enable: bool }`
## `controller::middleware::fallback`

- `struct` **Fallback**` { enable: bool, code: StatusCode, file: Option<String>, not_found: Option<String> }`
- `struct` **StatusCodeWrapper**
## `controller::middleware::flash` (needs feature `auth`)

- `struct` **FlashMessages**` { enable: bool }` — The `flash` middleware

### `FlashMessages`

- `fn` **new**`(ctx: &AppContext) -> Self` — Enabled when `auth.session` is configured
## `controller::middleware::forgery_protection`

- `struct` **CsrfToken** (needs feature `auth`) — The request's authenticity token (`mode: token`)
- `const` **DEFAULT_COOKIE** — Default name of the cookie that holds the token
- `const` **DEFAULT_FIELD** — Default name of the form field that carries the token
- `const` **DEFAULT_HEADER** — Default name of the request header that carries the token
- `struct` **ForgeryProtection**` { enable: bool, mode: Mode, exempt: Vec<String>, trusted_origins: Vec<String>, field: String, header: String, cookie: String }` — `server.middlewares.forgery_protection` configuration
- `struct` **Middleware** — The configured middleware, ready to apply. Built by
- `enum` **Mode** — How requests are checked
- `fn` **current_token** (needs feature `auth`)`() -> Option<CsrfToken>` — The token of the request being handled, if `forgery_protection` runs
- `fn` **is_cross_site**`(headers: &HeaderMap, trusted: &[String]) -> bool` — Whether `headers` say a browser sent the request from another site
- `fn` **is_unsafe**`(method: &Method) -> bool` — Whether `method` can change state. `GET`, `HEAD`, `OPTIONS` and `TRACE`

### `CsrfToken` (needs feature `auth`)

- `fn` **field**`(self: &Self) -> &str` — The form field name the middleware reads
- `fn` **header**`(self: &Self) -> &str` — The request header the middleware reads
- `fn` **masked**`(self: &Self) -> String` — A masked copy of the token, safe to embed in a page
- `fn` **verify**`(self: &Self, candidate: &str) -> bool` — Whether `candidate` (a value from `masked`) matches

### `Middleware`

- `fn` **new**`(config: ForgeryProtection, ctx: &AppContext) -> Self` — The middleware for `config` in `ctx`

### `Mode`

- `variant` **Header** — Refuse requests whose `Sec-Fetch-Site` / `Origin` say they came from
- `variant` **Token** — Require the authenticity token on every unsafe request
## `controller::middleware::format`

- `struct` **Format**
- `enum` **RespondTo** — The format a request asked for
- `fn` **get_respond_to**`(headers: &HeaderMap) -> RespondTo`

### `RespondTo`

- `variant` **Html**
- `variant` **Json**
- `variant` **None**
- `variant` **Other**
- `variant` **Xml**
## `controller::middleware::host_authorization`

- `struct` **HostAuthorization** — The `host_authorization` middleware

### `HostAuthorization`

- `fn` **allowing**`(hosts: impl Trait) -> Self` — Allows exactly `hosts`, written as in `server.hosts`
- `fn` **new**`(ctx: &AppContext) -> Self` — Allows the hosts in `server.hosts`. Without a list, production allows
## `controller::middleware::limit_payload`

- `enum` **DefaultBodyLimitKind**
- `struct` **LimitPayload**` { body_limit: DefaultBodyLimitKind }`

### `DefaultBodyLimitKind`

- `variant` **Disable**
- `variant` **Limit**
## `controller::middleware::logger`

- `struct` **Config**` { enable: bool }`
- `struct` **Middleware** — [`Middleware`] struct responsible for logging HTTP requests
- `fn` **new**`(config: &Config, environment: &Environment) -> Middleware` — Creates a new instance of [`Middleware`] by cloning the [`Config`]
## `controller::middleware::method_override`

- `struct` **Config**` { enable: bool }` — `server.middlewares.method_override`
- `struct` **MethodOverride** — The `method_override` middleware
- `struct` **Overridden** — Marks a request whose method is no longer the one it was routed by

### `MethodOverride`

- `fn` **new**`(config: Config, ctx: &AppContext) -> Self` — Follows `config`
## `controller::middleware::powered_by`

- `struct` **Middleware** — [`Middleware`] struct responsible for managing the identifier value for the
- `type` **PoweredBy** — The `X-Powered-By` layer, as `stack.remove::<PoweredBy>()` names it
- `fn` **new**`(ident: Option<&str>) -> Middleware` — Creates a new instance of [`Middleware`] by cloning the [`crate::config::Config`]
## `controller::middleware::remote_ip`

- `enum` **RemoteIP** — The resolved remote IP for a request, as determined by the
- `struct` **RemoteIpMiddleware**` { enable: bool, source: ClientIpSource }` — Resolves the client's IP address from a single, configured, trusted

### `RemoteIP`

- `variant` **Forwarded** — Resolved from the configured header-based [`ClientIpSource`] (e.g
- `variant` **None** — The remote-ip middleware is not enabled, or no IP could be resolved by
- `variant` **Socket** — Resolved from the raw socket peer address: either because the
## `controller::middleware::request_id`

- `struct` **LocoRequestId** — Wrapper struct for storing the request ID in the request's extensions
- `struct` **RequestId**` { enable: bool }`
- `fn` **request_id_middleware**`(request: Request, next: Next) -> Response` — Middleware function to ensure or generate a unique request ID

### `LocoRequestId`

- `fn` **get**`(self: &Self) -> &str` — Retrieves the request ID as a string slice
## `controller::middleware::respond_to`

- `struct` **Config**` { enable: bool, prefix: Option<String>, extension: bool, sign_in_path: Option<String> }` — `server.middlewares.respond_to` configuration
- `struct` **Middleware** — The `respond_to` middleware. Build it with [`new`]
- `fn` **new**`(config: &Config, ctx: &AppContext) -> Middleware` — Creates the middleware. It needs the [`AppContext`] because it routes
## `controller::middleware::secure_headers`

- `struct` **SecureHeader**` { enable: bool, preset: String, overrides: Option<BTreeMap<String, String>> }` — Sets a predefined or custom set of secure headers
- `struct` **SecureHeaders**
- `struct` **SecureHeadersMiddleware** — The secure headers middleware

### `SecureHeaders`

- `fn` **new**`(config: &SecureHeader) -> Result<Self>` — Creates a new [`SecureHeaders`] instance with the provided
## `controller::middleware::spa`

- `struct` **CacheControl**` { assets: Option<String>, assets_prefix: String, html: Option<String>, other: Option<String> }` — Cache-Control values by response kind
- `const` **IMMUTABLE** — Cache-Control used for hashed build assets by default
- `const` **NO_CACHE** — Cache-Control used for HTML (the app shell) by default
- `struct` **Spa**` { enable: bool, uri: String, path: PathBuf, index: PathBuf, must_exist: bool, precompressed: bool, cache_control: CacheControl }` — SPA middleware configuration
## `controller::middleware::static_assets_embedded` (needs feature `embedded-assets`)

- `struct` **EmbeddedAssets**
- `struct` **FolderConfig**` { uri: String, path: PathBuf }`
- `struct` **StaticAssets**` { enable: bool, must_exist: bool, folder: FolderConfig, fallback: PathBuf, precompressed: bool, cache_control: Option<String> }` — Static asset middleware configuration
- `fn` **get_embedded_static_assets**`() -> HashMap<String, &[u8]>`
## `controller::middleware::timeout`

- `struct` **TimeOut**` { enable: bool, timeout: u64 }` — Timeout middleware configuration
## `controller::monitoring`

- `struct` **Health**` { ok: bool }` — Represents the health status of the application
- `fn` **draw**`(routes: &mut RouteSet)` — Draws `/_readiness`, `/_ping`, `/_health` and `/up`. The boot draws them
- `fn` **health**`() -> Result<Response>` — Check application ping endpoint
- `fn` **ping**`() -> Result<Response>` — Check application ping endpoint
- `fn` **readiness**`(__arg0: State<AppContext>) -> (StatusCode, Response)` — Whether the database, the queue and the cache answer, those the app has
- `fn` **up**`(__arg0: State<AppContext>) -> (StatusCode, Response)` — Rails' `/up`: 200 once the application has booted, 503 until then
## `controller::rate_limit`

- `struct` **RateLimit** — A limit on the routes it is layered on. See the module docs
- `struct` **RateLimited** — The service of [`RateLimit`]

### `RateLimit`

- `fn` **by**`(self: Self, by: impl Trait) -> Self` — Counts by what `by` returns instead of by address (Rails' `by:`)
- `fn` **name**`(self: Self, name: impl Trait) -> Self` — Tells two limits on one route apart (Rails' `name:`)
- `fn` **new**`(to: u32, within: Duration) -> Self` — At most `to` requests from one address to one route in `within`
- `fn` **with**`(self: Self, with: impl Trait) -> Self` — Answers a request over the limit with `with` (Rails' `with:`), such as
## `controller::routing`

- `struct` **Recognized** — A request line the table knows: the route and the values its path holds
- `struct` **RouteFilter**` { controller: Option<String>, grep: Option<String> }` — What to print: Rails' `-c` and `-g`
- `trait` **RouteHandler** — What a route runs: an axum handler over [`AppContext`]. Every handler is one; the trait is
- `struct` **RouteReport** — The rows to print
- `struct` **RouteRow**` { prefix: String, verb: String, uri: String, action: String, source: String, layers: Vec<String>, constraints: Vec<String>, kind: String }` — One printed route
- `fn` **subdomain**`(parts: &Parts, tld_length: usize) -> String` — The subdomain of the host a request is for: `admin` for `admin.example.com`

### `Recognized`

- `fn` **param**`(self: &Self, name: &str) -> Option<&str>` — One parameter by name
- `fn` **params**`(self: &Self) -> &[(String, String)]` — The path's parameters, decoded, then the route's defaults, in order
- `fn` **route**`(self: &Self) -> &Route` — The route that answers
- `fn` **to_action**`(self: &Self) -> String` — `controller#action`, as `cargo loco routes` prints it

### `RouteReport`

- `fn` **expanded**`(self: &Self) -> String` — Rails' `--expanded`: a block per route, with where it was drawn, its
- `fn` **filtered**`(self: Self, filter: &RouteFilter) -> Self` — Keeps the rows `filter` lets through
- `fn` **json**`(self: &Self) -> String` — The routes as JSON, for tooling
- `fn` **new**`(rows: Vec<RouteRow>) -> Self` — A report of rows in drawing order
- `fn` **of**`(table: &RouteTable) -> Self` — The report of a route table
- `fn` **rows**`(self: &Self) -> &[RouteRow]` — The rows
- `fn` **table**`(self: &Self) -> String` — Rails' table. A prefix that repeats the row above is left blank, as

### `RouteRow`

- `fn` **of**`(route: &Route) -> Self` — The row of one drawn route
## `controller::turbo`

- `enum` **Action** — What a `<turbo-stream>` element does to its target
- `struct` **Broadcaster** — In-process hub that delivers Turbo Stream messages to subscribers of a
- `const` **CONTENT_TYPE** — The media type of a Turbo Stream response
- `struct` **TurboStream** — One `<turbo-stream>` element
- `struct` **TurboStreamRequest** — Extractor: `true` when the request accepts a Turbo Stream answer
- `struct` **TurboStreams** — Several `<turbo-stream>` elements sent together
- `fn` **accepts_turbo_stream**`(headers: &HeaderMap) -> bool` — Whether the request's `Accept` header asks for a Turbo Stream answer

### `Action`

- `variant` **After** — Insert the template after the target
- `variant` **Append** — Append the template to the target's children
- `variant` **Before** — Insert the template before the target
- `variant` **Prepend** — Prepend the template to the target's children
- `variant` **Refresh** — Ask the page to refresh itself
- `variant` **Remove** — Remove the target element
- `variant` **Replace** — Replace the target element itself
- `variant` **Update** — Replace the target's children
- `fn` **as_str**`(self: Self) -> &str` — The value of the `action` attribute

### `Broadcaster`

- `fn` **broadcast**`(self: &Self, stream: &str, message: impl Trait) -> usize` — Send `message` to everyone subscribed to `stream` and return how many
- `fn` **from_store**`(store: &SharedStore) -> Result<Self>` — Fetch the broadcaster from the shared store
- `fn` **new**`(capacity: usize) -> Self` — A hub whose subscribers buffer up to `capacity` messages each
- `fn` **shutdown**`(self: &Self)` — End every open [`Broadcaster::sse`] stream, now and from now on, so a
- `fn` **sse**`(self: &Self, stream: &str) -> Sse<impl Trait>` — Subscribe to `stream` and answer with a Server-Sent Events response, for
- `fn` **subscribe**`(self: &Self, stream: &str) -> Receiver<String>` — Subscribe to `stream`. The receiver yields each message as HTML
- `fn` **subscriber_count**`(self: &Self, stream: &str) -> usize` — Number of subscribers currently connected to `stream`

### `TurboStream`

- `fn` **after**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.after(target, html)`
- `fn` **append**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.append(target, html)`
- `fn` **before**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.before(target, html)`
- `fn` **new**`(action: Action, target: impl Trait) -> Self` — A stream element acting on the element whose id is `target`
- `fn` **new_all**`(action: Action, selector: impl Trait) -> Self` — A stream element acting on every element matching the CSS `selector`
- `fn` **prepend**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.prepend(target, html)`
- `fn` **refresh**`() -> Self` — `turbo_stream.refresh`: the page reloads itself (Turbo 8 morphing)
- `fn` **remove**`(target: impl Trait) -> Self` — `turbo_stream.remove(target)`
- `fn` **render**`(self: Self, v: &V, key: &str, data: S) -> Result<Self>` — Render the view at `key` and use it as the template
- `fn` **replace**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.replace(target, html)`
- `fn` **template**`(self: Self, html: impl Trait) -> Self` — Set the HTML placed inside `<template>`. It is inserted as is, so it
- `fn` **to_html**`(self: &Self) -> String` — The element as HTML
- `fn` **update**`(target: impl Trait, html: impl Trait) -> Self` — `turbo_stream.update(target, html)`

### `TurboStreams`

- `fn` **new**`() -> Self` — An empty list
- `fn` **push**`(self: Self, stream: TurboStream) -> Self` — Add an element
- `fn` **to_html**`(self: &Self) -> String` — All elements as HTML, one after another
## `controller::views`

- `struct` **ViewEngine**
- `trait` **ViewRenderer**
- `fn` **template**`(template: &str, data: S) -> Result<String> where S: Serialize` — A struct representing an inline Tera view renderer

### `ViewEngine<E>`

- `fn` **new**`(engine: E) -> Self` — Creates a new [`ViewEngine`] that wraps the given engine

### `ViewRenderer`

- `fn` **render**`(self: &Self, key: &str, data: S) -> Result<String>` — Render a view template located by `key`
## `controller::views::engine_embedded` (needs feature `embedded-assets`)

- `static` **DEFAULT_ASSET_FOLDER**
- `struct` **TeraView**` { tera: Arc<Tera>, default_context: Context }`
- `fn` **get_embedded_templates**`() -> BTreeMap<String, &str>`

### `TeraView`

- `fn` **build**`() -> Result<Self>` — Create a Tera view engine
- `fn` **build_with_post_process**`(post_process: impl Trait) -> Result<Self>` — Create a Tera view engine with a post-processing function, used to
- `fn` **from_embedded_templates**`() -> Result<Self>` — Load and initialize templates from embedded assets
- `fn` **has_template**`(self: &Self, key: &str) -> bool` — Whether a template named `key` (`"errors/404.html"`) is embedded
- `fn` **post_process**`(self: Self, post_process: impl Trait) -> Result<Self>` — Attach the Tera view engine with a post-processing function for subsequent instantiation
- `fn` **render_component**`(self: &Self, component: &str, data: S, body: Option<&str>) -> Result<String>` — Render one Tera 2 component by name, autoescaped like [`ViewRenderer::render`]
## `controller::views::helpers`

- `struct` **SentenceConnectors**` { words_connector: &str, two_words_connector: &str, last_word_connector: &str }` — The connectors [`to_sentence_with`] joins words with. The default is
- `fn` **distance_of_time_in_words**`(from: impl Trait, to: impl Trait, include_seconds: bool) -> String` — Approximate distance between two times, in words
- `fn` **number_to_human**`(number: f64) -> String` — A number in words for people: `1234` → `"1.23 Thousand"`,
- `fn` **number_to_human_with**`(number: f64, precision: u32, significant: bool) -> String` — [`number_to_human`] with Rails' `precision:` and `significant:` options
- `fn` **number_with_delimiter**`(number: impl Trait) -> String` — A number with `,` between thousands: `1234567.89` → `"1,234,567.89"`
- `fn` **number_with_delimiter_using**`(number: impl Trait, delimiter: &str, separator: &str) -> String` — [`number_with_delimiter`] with a custom delimiter and decimal separator,
- `fn` **ordinal**`(number: i64) -> &str` — The suffix [`ordinalize`] adds: `"st"`, `"nd"`, `"rd"` or `"th"`
- `fn` **ordinalize**`(number: i64) -> String` — A number as an ordinal: `"1st"`, `"2nd"`, `"11th"`, `"23rd"`, `"-1st"`
- `fn` **pluralize**`(count: impl Trait, singular: &str, plural: Option<&str>) -> String` — `count` followed by `singular` or its plural: `"1 person"`, `"2 people"`
- `fn` **pluralize_word**`(word: &str) -> String` — The plural of an English noun, by the rules of Rails that also name the
- `fn` **time_ago_in_words**`(from: impl Trait, include_seconds: bool) -> String` — Distance between `from` and now, in words: `"3 days"`, `"about 1 hour"`
- `fn` **to_sentence**`(words: &[S]) -> String` — Joins words into a sentence: `"a"`, `"a and b"`, `"a, b, and c"`
- `fn` **to_sentence_with**`(words: &[S], connectors: &SentenceConnectors) -> String` — [`to_sentence`] with custom connectors
## `controller::views::pagination` (needs feature `postgres` or `sqlite`)

- `struct` **Pager**` { results: T, info: PagerMeta }` — A page of results plus its pagination metadata
- `struct` **PagerMeta**` { page: u64, page_size: u64, total_pages: u64, total_items: u64 }`
- `struct` **PaginationQuery**` { page_size: u64, page: u64 }` — Structure representing the pagination query parameters
- `struct` **PaginationUpTo** — [`PaginationQuery`] for an endpoint with its own largest `page_size`, in

### `Pager<T>`

- `fn` **new**`(results: T, meta: PagerMeta) -> Self`

### `PaginationQuery`

- `fn` **page**`(page: u64) -> Self`
## `controller::views::tera_builtins::filters`

- `fn` **register_filters**`(tera: &mut Tera)`
## `controller::views::tera_builtins::filters::json`

- `fn` **to_json**`(value: &Value, _: Kwargs, _: &State) -> TeraResult<Value>` — `{{ post.settings | to_json }}` renders the value as JSON text, as Rails'
## `controller::views::tera_builtins::filters::number`

- `fn` **number_to_human**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — Writes a number in words for people: `1234` → `"1.23 Thousand"`,
- `fn` **number_to_human_size**`(value: &Value, _: Kwargs, _: &State) -> TeraResult<Value>` — Converts a numeric value (in bytes) into a human-readable size string with
- `fn` **number_to_percentage**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — Converts a numeric value into a formatted percentage string
- `fn` **number_with_delimiter**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — Formats a numeric value by adding commas as thousands separators
## `controller::views::tera_builtins::filters::text`

- `fn` **ordinalize**`(value: &Value, _: Kwargs, _: &State) -> TeraResult<Value>` — `{{ place | ordinalize }}` renders `"1st"`, `"22nd"`, `"113th"`
- `fn` **pluralize**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — `{{ count | pluralize(word="person") }}` renders `"2 people"`
- `fn` **to_sentence**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — `{{ names | to_sentence }}` renders `"a, b, and c"`
## `controller::views::tera_builtins::filters::time`

- `fn` **distance_of_time_in_words**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — `{{ started_at | distance_of_time_in_words(to=finished_at) }}` renders
- `fn` **time_ago_in_words**`(value: &Value, kwargs: Kwargs, _: &State) -> TeraResult<Value>` — `{{ post.created_at | time_ago_in_words }}` renders `"3 days"`
## `credentials`

- `struct` **CredentialFiles**` { encrypted: PathBuf, key: PathBuf }` — Where an environment's credentials live under a config folder
- `struct` **Credentials** — The decrypted credentials of one environment
- `const` **MASKED** — What a secret is replaced with in printed configuration
- `const` **MASTER_KEY_VAR** — The environment variable that holds the key (64 hex characters)
- `fn` **decrypt**`(key: &[u8; 32], env: &str, text: &str) -> Result<String>` — Decrypts what [`encrypt`] wrote for `env`
- `fn` **encrypt**`(key: &[u8; 32], env: &str, plain: &str) -> Result<String>` — Encrypts `plain` for `env`
- `fn` **mask**`(value: &mut Value, credentials: &Credentials, sources: &Sources)` — Replaces the secrets in `value` (a serialized [`crate::config::Config`])
- `fn` **secret_key**`(key: &str) -> bool` — Whether a key or a variable is named like a secret

### `CredentialFiles`

- `fn` **decrypt**`(self: &Self) -> Result<Option<String>>` — Decrypts the file. `Ok(None)` when there is no file
- `fn` **ensure_key**`(self: &Self) -> Result<bool>` — Creates the key file with a fresh random key, if neither a key file
- `fn` **load**`(self: &Self) -> Result<Credentials>` — Loads the decrypted credentials; empty when there is no file
- `fn` **new**`(config_folder: &Path, env: &str) -> Self` — The paths for `env` under `config_folder`
- `fn` **read_key**`(self: &Self) -> Result<Option<[u8; 32]>>` — Reads the key: `LOCO_MASTER_KEY`, else the key file. `None` when
- `fn` **write**`(self: &Self, yaml: &str) -> Result<()>` — Encrypts `yaml` and writes the file, creating the folder. The file gets

### `Credentials`

- `fn` **from_yaml**`(yaml: &str) -> Result<Self>` — Parses decrypted credentials YAML
- `fn` **get**`(self: &Self, name: &str) -> Option<String>` — The credential at a dotted name (`smtp.password`), a scalar rendered
- `fn` **is_empty**`(self: &Self) -> bool` — Whether no credential is held
## `data`

- `fn` **load_json_file**`(path: &str) -> Result<T>` — Load a data JSON file asynchronously
- `fn` **load_json_file_sync**`(path: &str) -> Result<T>` — Load a data JSON file synchronously
## `db` (needs feature `postgres` or `sqlite`)

- `struct` **MigrationFailed**` { version: i64, name: String, direction: Direction, stopped: bool, hint: Option<String>, source: Box<Error> }` — A migration failed: which one, what is left of it, and why (`source`)
- `struct` **MultiDb**` { db: HashMap<String, Db> }` — Several named databases, opened from a `name: database-config` map (the
- `struct` **OrmClock** — `ctx.clock` as the ORM's clock, so `created_at`/`updated_at` and `db.now()` follow
- `struct` **SelectDatabase** — Runs a `GET` or `HEAD` request on the read replica (`database.replica_uri`)
- `fn` **check_imported**`(db: &Db) -> Result<()>` — Refuse a database Loco 1.x migrated whose records `cargo loco db migrations import` has not
- `fn` **connect**`(config: &Database, clock: &Clock) -> Result<Db>` — Open the pool described by `config`, with the app's clock
- `fn` **converge**`(ctx: &AppContext, config: &Database) -> Result<()>` — Boot-time convergence, with the config switches Loco has always had
- `fn` **create**`(db_uri: &str) -> Result<()>` — `CREATE DATABASE` for the URI's database on PostgreSQL (through the `postgres` admin
- `fn` **create_if_missing**`(db_uri: &str) -> Result<Option<String>>` — Create the database unless it is there (`db prepare`)
- `fn` **down**`(db: &Db, steps: u32) -> Result<()>` — Roll back the last `steps` migrations
- `fn` **drop**`(db_uri: &str, environment: &Environment) -> Result<String>` — Drop the database (Rails `db:drop`): `Dropped database 'name'`
- `fn` **dump**`(db: &Db, path: &Path) -> Result<()> where M: Model + DeserializeOwned` — Write every row of `M` to a YAML file, which `seed` loads back unchanged
- `fn` **dump_schema**`(db: &Db) -> Result<SchemaDump>` — The live schema, to write as loco-orm migration source with
- `fn` **extract_db_name**`(conn_str: &str) -> Result<&str>` — The database name of a connection string (`postgres://u:p@host/name?x=y` → `name`)
- `fn` **load_fixtures**`(db: &Db, dir: &Path) -> Result<usize>` — Load the fixture folder `dir` (`tests/fixtures/<table>.yml`, Rails' fixture files) in
- `fn` **migrate**`(db: &Db) -> Result<()>` — Apply every pending migration
- `fn` **migrator**`(db: &Db) -> Migrator` — The app's migrator: `Migrator::new(db, H::migrations())`, logging each migration at INFO
- `fn` **redo**`(db: &Db, steps: u32) -> Result<()>` — Roll back the last `steps` migrations and apply them again
- `fn` **refuse_in_production**`(environment: &Environment, command: &str) -> Result<()>` — Rails' protected environments: a command that destroys data does not run in production
- `fn` **reset**`(db: &Db) -> Result<()>` — Drop every table, then apply every migration
- `fn` **seed**`(db: &Db, path: &Path) -> Result<()> where M: Writable + DeserializeOwned + NewRow<M>, Db: Writes<M>, Current: Writes<M>` — Load a YAML file (a list of rows) into `M`; [`dump`] writes one
- `fn` **status**`(db: &Db) -> Result<Vec<Status>>` — Every migration in the code or the database, in version order
- `fn` **status_table**`(db: &Db) -> Result<String>` — The table `cargo loco db status` prints: `Migrator::status_table`
- `fn` **truncate**`(db: &Db) -> Result<u64> where Db: Writes<M>, Current: Writes<M>` — Delete every row of `M` with one `DELETE` (no hooks, no callbacks) and say how many
- `fn` **unapplied_migrations**`(db: &Db) -> Result<Option<String>>` — The migrations of the code that `db` does not have, or has half of: one sentence that names
- `fn` **unconverted_values**`(db: &Db) -> Result<Option<String>>` — What to tell about values Loco 1.x wrote to a `SQLite` database in a form this version reads or

### `MigrationFailed`

- `fn` **is_blocked**`(self: &Self) -> bool` — It waited for a lock and gave up: nothing is wrong with the migration
- `fn` **is_denied**`(self: &Self) -> bool` — The database's user lacks a right; `hint` says which to grant

### `MultiDb`

- `fn` **get**`(self: &Self, name: &str) -> Result<&Db>` — The database called `name`
- `fn` **new**`(dbs_config: HashMap<String, Database>) -> Result<Self>` — Open every database in `dbs_config`, on the system clock

### `SelectDatabase`

- `fn` **around**`(self: Self, router: Router, ctx: &AppContext) -> Router` — `router`, with every request to it on the database it selects
- `fn` **new**`(delay: Duration) -> Self` — Reads go to the replica from `delay` after the last write
- `fn` **reading_when**`(self: Self, reads: impl Trait) -> Self` — Decides otherwise which requests only read (Rails'
## `db::encryption` (needs feature `postgres` or `sqlite`)

- `trait` **KeySource** — Where the encryption keys come from
- `struct` **MasterKey** — Keys made from the one secret in `LOCO_MASTER_KEY`
- `fn` **install**`(sources: &[&dyn KeySource]) -> Result<bool>` — Makes the keys of the first of `sources` that has any the ones `#[encrypts]`

### `KeySource`

- `fn` **keys**`(self: &Self) -> Result<Option<EncryptionConfig>>` — The keys; `None` when this source has none
## `describe`

- `struct` **AppDescription**` { app: &str, models: Vec<ModelInfo>, routes: Vec<RouteDescription>, jobs: Vec<&str>, tasks: Vec<TaskDescription> }` — The whole app, as `cargo loco describe --json` prints it
- `struct` **AssociationInfo** (needs feature `postgres` or `sqlite`)` { name: &str, kind: &str, model: &str, foreign_key: Option<&str>, through: bool }` — One association of a model
- `struct` **ColumnInfo** (needs feature `postgres` or `sqlite`)` { name: &str, ty: String, nullable: bool, default: bool, primary_key: bool, encrypted: bool }` — One column of a model
- `struct` **ModelInfo** (needs feature `postgres` or `sqlite`)` { name: &str, table: &str, columns: Vec<ColumnInfo>, associations: Vec<AssociationInfo>, scopes: Vec<&str> }` — One model: its table, columns, associations and scopes
- `struct` **Models** — The app's models, as `Hooks::models` lists them
- `struct` **RouteDescription**` { method: String, path: String, name: Option<String>, to: Option<String>, handler: Option<&str> }` — One route
- `struct` **TaskDescription**` { name: String, detail: String }` — One task of `cargo loco task`
- `fn` **describe**`() -> AppDescription` — Describes the app `H`
- `fn` **models**`() -> Models` — The models of `H`

### `AppDescription`

- `fn` **to_text**`(self: &Self) -> String` — The description as text for a person

### `Models`

- `fn` **list** (needs feature `postgres` or `sqlite`)`(self: &Self) -> &[ModelInfo]` — The registered models, in registration order
- `fn` **new**`() -> Self` — An empty list
- `fn` **register** (needs feature `console`, and `postgres` or `sqlite`)`(self: &mut Self) -> &mut Self where M: Model + ConsoleRegister` — Adds the model `M`. Registering the same model twice is a no-op
## `doctor`

- `struct` **Check**` { status: CheckStatus, message: String, description: Option<String> }` — Represents the result of a resource check
- `enum` **CheckStatus** — Represents the status of a resource check
- `enum` **Resource** — Represents different resources that can be checked
- `fn` **check_cratesio_version**`(crate_name: &str, current_version: &str) -> Result<Option<String>>` — Check latest crate version in crates.io
- `fn` **check_db** (needs feature `postgres` or `sqlite`)`(config: &Database) -> Check` — Checks the database connection
- `fn` **check_deps**`() -> Result<Check>` — Checks "blessed" / major dependencies in a Loco app Cargo.toml, and
- `fn` **check_dotenv**`(dir: &Path, production: bool) -> Check` — Reports which `.env*` files config rendering read, and warns when `.env`
- `fn` **check_linker**`() -> Option<Check>` — Warns when the toolchain's default linker is slow. See `linker_advice`
- `fn` **check_production_safety**`(config: &Config) -> Check` — Flags configuration that is fine in development and harmful in production
- `fn` **check_published_loco_version**`() -> Result<Check>` — Check for the latest Loco version
- `fn` **check_queue**`(config: &Config) -> Check` — Checks the queue's connection
- `fn` **check_rails_variables**`(config: &Config) -> Option<Check>` — Names each variable of Rails that is set and that the configuration does
- `fn` **check_routes**`() -> Check` — The boot-time route check, without booting: every conflict the router
- `fn` **check_schema** (needs feature `postgres` or `sqlite`)`(db: &Db) -> Check` — Compares each model of `Hooks::models` with its table
- `fn` **check_spawn**`(root: &Path) -> Check` — Finds each bare `tokio::spawn` whose future reaches the ORM
- `fn` **check_unscoped**`(root: &Path) -> Check` — Finds ORM statements on a path with no database scope
- `fn` **check_wiring**`(_ctx: &AppContext, root: &Path) -> Result<Vec<Check>>` — Finds code that exists but is never reached
- `fn` **run_all**`(app_context: &AppContext, production: bool) -> Result<BTreeMap<Resource, Check>>` — Runs checks for all configured resources

### `Check`

- `fn` **to_result**`(self: &Self) -> Result<()>` — Convert to a Result type
- `fn` **valid**`(self: &Self) -> bool`

### `CheckStatus`

- `variant` **NotConfigure**
- `variant` **NotOk**
- `variant` **Ok**

### `Resource`

- `variant` **Database**
- `variant` **Deps**
- `variant` **Dotenv** — Which `.env*` files fed config rendering, and whether they are safe
- `variant` **Initializer**
- `variant` **Linker** — A toolchain that links slowly on this platform
- `variant` **Migrations** — Migrations of the code that the database does not have
- `variant` **ProductionSafety** — Settings that are safe in development and dangerous in production
- `variant` **PublishedLocoVersion**
- `variant` **Queue**
- `variant` **RailsVariables** — Variables Rails reads that are set and that this app does not read
- `variant` **Rights** — Tables of the models that the database user may not read or write
- `variant` **Routes** — Route conflicts (which stop the boot) and suspicious routes
- `variant` **Scheduler** — Scheduled jobs that keep the scheduler from starting
- `variant` **Schema** — Models whose table lacks a column, or takes `NULL` where the field is
- `variant` **Server** — Settings under `server:` that keep the server from starting
- `variant` **Spawn** — A bare `tokio::spawn` whose future reaches the ORM
- `variant` **Unscoped** — ORM statements on a path with no database scope: a thread, a
- `variant` **Wiring** — Hand-written code that exists but is never reached
## `environment`

- `const` **DEFAULT_ENVIRONMENT**
- `enum` **Environment** — Application environment
- `fn` **resolve_from_env**`() -> String` — The environment name from `LOCO_ENV`, `RAILS_ENV`, `RACK_ENV` or

### `Environment`

- `variant` **Any**
- `variant` **Development**
- `variant` **Production**
- `variant` **Test**
- `fn` **load**`(self: &Self) -> Result<Config>` — Load environment variables from local configuration
- `fn` **load_from_folder**`(self: &Self, path: &Path) -> Result<Config>` — Load environment variables from the given config path
## `error_reporter`

- `type` **Context** — The extra facts of one report; build it with `context!`
- `struct` **ErrorReport**` { message: String, details: String, context: Context, handled: bool }` — One reported error
- `struct` **ErrorReporter** — `ctx.errors`: clones share their sinks
- `trait` **ErrorSink** — A destination for error reports

### `ErrorReporter`

- `fn` **new**`(enabled: Vec<String>) -> Self` — A reporter sending to the sinks named in `enabled`; `log` is built in
- `fn` **register**`(self: &Self, sink: impl Trait)` — Add a sink. It receives reports when `errors.sinks` names it
- `fn` **report**`(self: &Self, error: &E, context: Context)` — Report an error the app rescued

### `ErrorSink`

- `fn` **name**`(self: &Self) -> &str` — The name `errors.sinks` switches this sink on by
- `fn` **report**`(self: &Self, report: &ErrorReport)` — Take one report. It runs on the caller's task, so a sink that sends it
## `errors`

- `enum` **Error** — Application-wide error type
- `trait` **HttpError** — An error that knows which HTTP status it is
- `trait` **OrErr** — Turn a foreign `Result` or `Option` into a [`crate::Result`] with a message
- `trait` **OrNotFound** — Turn "nothing found" into [`Error::NotFound`], a `404`, so a lookup is
- `fn` **canonical_code**`(status: StatusCode) -> &str` — The `snake_case` code a status answers with when nothing more specific is given

### `Error`

- `variant` **Any**
- `variant` **Argument** — An argument that a command or task needs is missing or cannot be used
- `variant` **Axum**
- `variant` **AxumFormRejection**
- `variant` **AxumQueryRejection**
- `variant` **BadRequest**
- `variant` **Cache**
- `variant` **CustomError**
- `variant` **EmailSender** (needs feature `mailer`)
- `variant` **Generators** (needs feature `cli`)
- `variant` **Http** — An app error that knows its own status: anything implementing
- `variant` **IO**
- `variant` **InternalServerError**
- `variant` **InvalidHeaderName**
- `variant` **InvalidHeaderValue**
- `variant` **InvalidMethod**
- `variant` **JSON**
- `variant` **JsonRejection**
- `variant` **Message**
- `variant` **MissingEnvVars** — A config file uses `get_env` for variables that are not set and have
- `variant` **Model** (needs feature `postgres` or `sqlite`)
- `variant` **Multipart** — A multipart form that cannot be read; one over the body limit is `413`
- `variant` **NeedsConfirmation**
- `variant` **NoConfig** — There is no configuration file for the environment
- `variant` **NotFound**
- `variant` **Orm** (needs feature `postgres` or `sqlite`) — A loco-orm error. Maps to a status in the response (`NotFound` 404,
- `variant` **ParseAddress** (needs feature `mailer`)
- `variant` **QueueProviderMissing**
- `variant` **Redis** (needs feature `redis`)
- `variant` **Scheduler**
- `variant` **Smtp** (needs feature `mailer`)
- `variant` **Sqlx** (needs feature `postgres` or `sqlite`)
- `variant` **Storage**
- `variant` **TaskNotFound**
- `variant` **Tera**
- `variant` **Unauthorized**
- `variant` **Validation**
- `variant` **VersionCheck**
- `variant` **WithBacktrace**
- `variant` **Worker**
- `variant` **YAML**
- `variant` **YAMLFile**
- `fn` **bt**`(self: Self) -> Self`
- `fn` **msg**`(err: impl Trait) -> Self`
- `fn` **string**`(s: &str) -> Self`
- `fn` **wrap**`(err: impl Trait) -> Self`

### `HttpError`

- `fn` **code**`(self: &Self) -> &str` — The `"error"` field of the response body. Defaults to
- `fn` **description**`(self: &Self) -> Option<String>` — The `"description"` field of the response body: what the client is
- `fn` **status**`(self: &Self) -> StatusCode` — The response status

### `OrErr`

- `fn` **or_err**`(self: Self, msg: impl Trait) -> Result<T>` — # Errors
- `fn` **or_err_with**`(self: Self, f: impl Trait) -> Result<T>` — Like [`OrErr::or_err`], but the message is built only on failure

### `OrNotFound`

- `fn` **or_404**`(self: Self) -> Result<T>` — # Errors
## `hash`

- `fn` **hash_password** (needs feature `auth`)`(pass: &str) -> Result<String>` — Hashes a plain text password and returns the hashed result
- `fn` **random_string**`(length: usize) -> String` — Generates a random alphanumeric string of the specified length
- `fn` **verify_password** (needs feature `auth`)`(pass: &str, hashed_password: &str) -> bool` — Verifies a plain text password against a hashed password
## `initializers::multi_db` (needs feature `postgres` or `sqlite`)

- `struct` **MultiDbInitializer**
## `jobs`

- `struct` **ConfiguredJob** — A job with options for one enqueue, from [`Job::set`] (Rails'
- `const` **DEFAULT_QUEUE** — The queue a job goes to when [`Job::queue`] names none
- `trait` **Job** — A unit of work run outside the request, as Rails' `ApplicationJob`
- `trait` **JobArgs** — A value a job can take as its argument
- `struct` **Jobs** — The app's jobs, as `Hooks::jobs` lists them. A job that is not listed

### `ConfiguredJob<J>`

- `fn` **perform_all_later**`(self: Self, ctx: &AppContext, args: &[J::Args]) -> impl Trait` — Queues one job per entry of `args` with these options. See
- `fn` **perform_later**`(self: Self, ctx: &AppContext, args: &J::Args) -> impl Trait` — Queues the job with these options. See [`Job::perform_later`]
- `fn` **priority**`(self: Self, priority: i32) -> Self` — Runs the job before those with a lower priority (Rails' `priority:`,
- `fn` **priority_by**`(self: Self, priority: impl Trait) -> Self` — The priority as a function of the arguments, so each job of a
- `fn` **queue**`(self: Self, queue: impl Trait) -> Self` — Sends the job to `queue` instead of [`Job::queue`] (Rails' `queue:`)
- `fn` **unique**`(self: Self, key: impl Trait) -> Self` — Queues the job unless one with the same `key` is still waiting; then
- `fn` **wait**`(self: Self, delay: Duration) -> Self` — Runs the job once `delay` has passed (Rails' `wait:`)
- `fn` **wait_until**`(self: Self, time: DateTime<Utc>) -> Self` — Runs the job at `time`; a time in the past means now (Rails'

### `Job`

- `fn` **job_name**`() -> &str` — The name the job is queued under: the type's name without its module
- `fn` **max_retries**`() -> u32` — How many times a failed run is retried before the job is marked
- `fn` **perform**`(ctx: &AppContext, args: Self::Args) -> impl Trait` — Does the work. Runs in a worker (or inline in tests) with the app's
- `fn` **perform_all_later**`(ctx: &AppContext, args: &[Self::Args]) -> impl Trait` — Queues one job per entry of `args` in one round trip to the queue and
- `fn` **perform_later**`(ctx: &AppContext, args: &Self::Args) -> impl Trait` — Queues the job with `args` and returns its id once it is enqueued
- `fn` **perform_now**`(ctx: &AppContext, args: Self::Args) -> impl Trait` — Runs the job in place, without the queue (Rails' `perform_now`)
- `fn` **queue**`() -> Option<&str>` — The queue the job goes to; `None` is the default queue (Rails'
- `fn` **retry_backoff**`() -> Duration` — Delay before the first retry; each later retry waits twice as long,
- `fn` **set**`() -> ConfiguredJob<Self>` — Options for the next `perform_later` or `perform_all_later` (Rails'
- `fn` **tags**`() -> &[&str]` — The tags the job is queued with. A worker process started with

### `JobArgs`

- `fn` **deserialize_args**`(value: Value) -> impl Trait` — The argument again, from its queued form. A record is found again
- `fn` **serialize_args**`(self: &Self) -> Result<Value>` — The queued form of the argument

### `Jobs`

- `fn` **names**`(self: &Self) -> &[&str]` — The registered job names, in registration order
- `fn` **new**`() -> Self` — An empty list
- `fn` **register**`(self: &mut Self) -> &mut Self` — Adds the job `J`. Registering the same job twice is a no-op
## `logger`

- `type` **BoxedLayer** — A tracing layer [`Hooks::log_layers`] adds next to Loco's
- `enum` **Format**
- `enum` **LogLevel**
- `enum` **Rotation**
- `fn` **init**`(config: &Logger) -> Result<()>` — Tracing filtering rules:
- `fn` **init_env_filter**`(override_filter: Option<&String>, level: &LogLevel) -> EnvFilter` — Builds the [`EnvFilter`] Loco applies to its tracing subscriber, following
- `fn` **init_layer**`(make_writer: W2, format: &Format, ansi: bool) -> Box<dyn Layer + Sync + Send> where W2: MakeWriter + Sync + Send` — Builds a single boxed tracing [`Layer`] for `make_writer` in the given

### `Format`

- `variant` **Compact**
- `variant` **Json**
- `variant` **Pretty**
- `variant` **Rails** — Rails' development log: one block per request with its SQL, other

### `LogLevel`

- `variant` **Debug** — The "debug" level
- `variant` **Error** — The "error" level; Rails' `fatal` too, which Loco does not tell apart
- `variant` **Info** — The "info" level
- `variant` **Off** — The "off" level. Rails' `unknown` is above every level Loco logs at
- `variant` **Trace** — The "trace" level
- `variant` **Warn** — The "warn" level

### `Rotation`

- `variant` **Daily**
- `variant` **Hourly**
- `variant` **Minutely**
- `variant` **Never**
## `logger::filter`

- `const` **DEFAULT_PARAMETERS** — The parts of a name that filter its value when `logger.filter_parameters`
- `const` **FILTERED** — What a filtered value shows as
- `struct` **Filtered** — A [`MakeWriter`] whose lines go through the filter before `W` gets them
- `struct` **FilteredFields** — Formats `tracing` fields as the default does, with a filtered field's whole
- `struct` **FilteredWriter** — The writer of [`Filtered`]. An event is written in one call, so a value is
- `struct` **ParameterFilter** — Which names have their values filtered
- `fn` **add**`(name: &str)` — Adds `name` to the filter, as Rails does for an `encrypts` column
- `fn` **current**`() -> Arc<ParameterFilter>` — The filter log lines go through now
- `fn` **install**`(parameters: Option<&[String]>)` — Makes `parameters` (`logger.filter_parameters`), or the defaults, the
- `fn` **with_current**`(f: impl Trait) -> R` — Runs `f` with [`current`]'s filter

### `Filtered<W>`

- `fn` **new**`(writer: W) -> Self` — Filters what goes to `writer`, in the `compact` or `json` format
- `fn` **pretty**`(writer: W) -> Self` — Filters the `pretty` format, which lists fields as `name: value`

### `ParameterFilter`

- `fn` **line**`(self: &Self, line: &str) -> Cow<str>` — `line` with the value of every filtered name in it replaced
- `fn` **matches**`(self: &Self, name: &str) -> bool` — Whether the value of `name` is filtered
- `fn` **new**`(parts: impl Trait) -> Self` — Filters every name that contains one of `parts`, ignoring case
- `fn` **without**`(self: &Self, part: &str) -> Self` — This filter without `part`
## `mailer` (needs feature `mailer`)

- `struct` **Args**` { from: Option<String>, to: String, reply_to: Option<String>, locals: Value, bcc: Option<String>, cc: Option<String>, headers: Option<EmailHeaders> }` — The arguments struct for specifying email details such as sender, recipient,
- `const` **DEFAULT_FROM_SENDER**
- `const` **DEFAULT_MAILER_PRIORITY** — Default background-queue priority used when enqueuing mailer jobs. Higher
- `struct` **DeliverMailJob** — The job behind `deliver_later`: sends one rendered mail. The framework
- `struct` **Deliveries**` { count: usize, messages: Vec<String> }` — The mails sent so far under the test transport, as Rails'
- `struct` **Email**` { from: Option<String>, to: String, reply_to: Option<String>, subject: String, text: String, html: String, bcc: Option<String>, cc: Option<String>, headers: Option<EmailHeaders> }` — The structure representing an email details
- `struct` **EmailHeaders**` { references: Option<String>, in_reply_to: Option<String>, message_id: Option<String> }`
- `struct` **EmailSender**` { transport: EmailTransport }` — A structure representing the email sender, encapsulating the chosen
- `struct` **Mail** — One mail, built by a mailer method and not yet sent
- `struct` **MailDefaults** — Values a mailer applies to every mail it builds, returned by
- `trait` **Mailer** — The `Mailer` trait defines methods for sending emails and processing email
- `struct` **MailerOpts**` { from: String, reply_to: Option<String>, priority: i32 }` — The options struct for configuring the email sender
- `struct` **MailerWorker** — The job behind [`Mailer::deliver_email`] and [`Mailer::mail_template`]:
- `struct` **MultiArgs**` { from: Option<String>, to: Vec<String>, reply_to: Option<String>, locals: Value, bcc: Vec<String>, cc: Vec<String>, headers: Option<EmailHeaders> }` — The arguments struct for specifying email details with multiple recipients
- `struct` **MultiEmail**` { from: Option<String>, to: Vec<String>, reply_to: Option<String>, subject: String, text: String, html: String, bcc: Vec<String>, cc: Vec<String>, headers: Option<EmailHeaders>, extra_headers: BTreeMap<String, String> }` — The structure representing an email with multiple recipients
- `struct` **MultiMailerWorker** — The job behind [`Mailer::mail_multi`]: sends one email to several
- `struct` **RenderedMail**` { from: Option<String>, reply_to: Option<String>, to: Vec<String>, cc: Vec<String>, bcc: Vec<String>, headers: BTreeMap<String, String>, subject: String, text: Option<String>, html: Option<String> }` — A mail with its templates rendered and every default applied, as it goes
- `struct` **SubjectTranslator** — Looks a translation up by key (`post_mailer.updated.subject`), given the

### `EmailSender`

- `fn` **deliveries**`(self: &Self) -> Deliveries`
- `fn` **is_configured**`(self: &Self) -> bool` — Whether a transport is set up
- `fn` **mail**`(self: &Self, email: &Email) -> Result<()>` — Sends an email using the configured transport method
- `fn` **mail_multi**`(self: &Self, email: &MultiEmail) -> Result<()>` — Sends an email with multiple recipients using the configured transport
- `fn` **smtp**`(config: &SmtpMailer) -> Result<Self>` — Creates a new `EmailSender` using the SMTP transport method based on the
- `fn` **stub**`() -> Self`
- `fn` **unconfigured**`() -> Self` — A sender with no transport, what an app without a `mailer:` config

### `Mail<T>`

- `fn` **action**`(self: &Self) -> &str` — The action, e.g. `updated`
- `fn` **bcc**`(self: Self, bcc: impl Trait) -> Self` — Adds a `Bcc` recipient
- `fn` **cc**`(self: Self, cc: impl Trait) -> Self` — Adds a `Cc` recipient
- `fn` **deliver_later**`(self: Self, ctx: &AppContext) -> Result<()>` — Renders the mail and queues it as a job; a worker
- `fn` **deliver_now**`(self: Self, ctx: &AppContext) -> Result<()>` — Renders the mail and sends it before returning
- `fn` **from**`(self: Self, from: impl Trait) -> Self` — Overrides the sender
- `fn` **header**`(self: Self, name: impl Trait, value: impl Trait) -> Self` — Sets a header
- `fn` **layout**`(self: Self, name: impl Trait) -> Self` — Wraps this mail in another layout
- `fn` **locals**`(self: &Self) -> &T` — The template locals
- `fn` **mailer**`(self: &Self) -> &str` — The mailer's name in snake case, e.g. `post_mailer`
- `fn` **new**`(action: impl Trait, locals: T) -> Self` — A mail from mailer `M` for `action`, rendered with `locals`, starting
- `fn` **no_layout**`(self: Self) -> Self` — Sends this mail without a layout
- `fn` **options**`(self: &Self) -> &MailDefaults` — The sender, `Reply-To`, `Cc`, `Bcc` and headers this mail carries
- `fn` **recipients**`(self: &Self) -> &[String]` — The `To` recipients
- `fn` **render**`(self: &Self, ctx: &AppContext) -> Result<RenderedMail>` — Renders the templates and applies the defaults: `mailer.defaults` in
- `fn` **reply_to**`(self: Self, reply_to: impl Trait) -> Self` — Overrides the `Reply-To` address
- `fn` **subject**`(self: Self, subject: impl Trait) -> Self` — Sets the subject instead of looking it up
- `fn` **subject_override**`(self: &Self) -> Option<&str>` — The subject set with [`Mail::subject`], if any
- `fn` **to**`(self: Self, to: impl Trait) -> Self` — Adds a `To` recipient

### `MailDefaults`

- `fn` **bcc**`(self: Self, bcc: impl Trait) -> Self` — Adds a `Bcc` recipient
- `fn` **bcc_addresses**`(self: &Self) -> &[String]` — The `Bcc` recipients
- `fn` **cc**`(self: Self, cc: impl Trait) -> Self` — Adds a `Cc` recipient
- `fn` **cc_addresses**`(self: &Self) -> &[String]` — The `Cc` recipients
- `fn` **from**`(self: Self, from: impl Trait) -> Self` — The sender, e.g. `"Blog <notify@blog.example>"`
- `fn` **from_address**`(self: &Self) -> Option<&str>` — The sender, if set
- `fn` **header**`(self: Self, name: impl Trait, value: impl Trait) -> Self` — Sets a header on every mail; a later value for the same name wins
- `fn` **headers**`(self: &Self) -> &BTreeMap<String, String>` — The headers
- `fn` **layout**`(self: Self, name: impl Trait) -> Self` — Wraps every mail in `layouts/<name>.html.tera` and
- `fn` **layout_name**`(self: &Self) -> Option<&str>` — The layout's name: `None` when the mail has none
- `fn` **merged_with**`(self: Self, over: &Self) -> Self` — `self` with `over` applied on top: a value set in `over` wins, and
- `fn` **new**`() -> Self` — No defaults: every field is taken from the config or the call
- `fn` **no_layout**`(self: Self) -> Self` — Sends the mail without a layout
- `fn` **reply_to**`(self: Self, reply_to: impl Trait) -> Self` — The `Reply-To` address
- `fn` **reply_to_address**`(self: &Self) -> Option<&str>` — The `Reply-To` address, if set

### `Mailer`

- `fn` **defaults**`() -> MailDefaults` — The sender, `Reply-To`, `Cc`, `Bcc` and headers every [`Mail`] this
- `fn` **deliver_email**`(ctx: &AppContext, email: &Email) -> Pin<Box<dyn Future + Send>> where Self: Send` — Queues an already-built email through the background worker, filling
- `fn` **deliver_now**`(ctx: &AppContext, email: &Email) -> Pin<Box<dyn Future + Send>> where Self: Send` — Sends an email **synchronously**, bypassing the background worker queue
- `fn` **mail**`(action: impl Trait, locals: T) -> Mail<T> where Self: Sized` — Starts a [`Mail`] for `action`, rendered with `locals` from the
- `fn` **mail_multi**`(ctx: &AppContext, email: &MultiEmail) -> Pin<Box<dyn Future + Send>> where Self: Send` — Sends an email to multiple recipients using the provided [`AppContext`]
- `fn` **mail_template**`(ctx: &AppContext, dir: &Dir, args: Args) -> Pin<Box<dyn Future + Send>> where Self: Send` — Renders and sends an email using the provided [`AppContext`], template
- `fn` **mail_template_multi**`(ctx: &AppContext, dir: &Dir, args: MultiArgs) -> Pin<Box<dyn Future + Send>> where Self: Send` — Renders and sends an email to multiple recipients using the provided
- `fn` **mail_template_now**`(ctx: &AppContext, dir: &Dir, args: Args) -> Pin<Box<dyn Future + Send>> where Self: Send` — Renders a template and sends it **synchronously** (see
- `fn` **mail_template_with_shared**`(ctx: &AppContext, dir: &Dir, shared_dirs: &[&Dir], args: Args) -> Pin<Box<dyn Future + Send>> where Self: Send` — Renders and sends an email using the provided [`AppContext`], template
- `fn` **opts**`() -> MailerOpts` — Returns default options for the mailer

### `SubjectTranslator`

- `fn` **new**`(lookup: impl Trait) -> Self` — Wraps a lookup function
## `mailer::preview` (needs feature `mailer`)

- `struct` **MailPreviews** — The sample mails the preview route can show, by name

### `MailPreviews`

- `fn` **add**`(self: Self, name: &str, build: F) -> Self where T: Serialize + Send + Sync, F: Fn + Send + Sync, Fut: Future<Output = Result<Mail<T>>> + Send` — Adds a preview named like `post_mailer/updated`. `build` returns the
- `fn` **names**`(self: &Self) -> Vec<&str>` — The preview names, in the order they were added
- `fn` **new**`() -> Self` — No previews yet
## `mailer::render` (needs feature `mailer`)

- `struct` **Parts**` { html: Option<String>, text: Option<String> }` — The html and text parts of one mail
- `const` **VIEWS_DIR** — Where the templates live, relative to the app's root
- `fn` **render**`(mailer: &str, action: &str, layout: Option<&str>, locals: &Value) -> Result<Parts>` — Renders `<mailer>/<action>` in both parts that exist
## `model` (needs feature `postgres` or `sqlite`)

- `enum` **ModelError**
- `type` **ModelResult**
- `trait` **TenantModel** — Marks a loco-orm model as tenant-owned
- `trait` **TenantQueryExt** — Adds an explicit tenant filter to a tenant-owned model's queries

### `ModelError`

- `variant` **Any**
- `variant` **EntityAlreadyExists**
- `variant` **EntityNotFound**
- `variant` **Jwt** (needs feature `auth`)
- `variant` **Message**
- `variant` **Orm** — Any other ORM error. `NotFound`, `UniqueViolation` and `Validation` never land
- `variant` **Validation**
- `fn` **msg**`(s: &str) -> Self`
- `fn` **to_msg**`(err: impl Trait) -> Self`
- `fn` **wrap**`(err: impl Trait) -> Self`

### `TenantModel`

- `fn` **tenant_condition**`(tenant_id: Self::TenantId) -> Cond<Self> where Self: Sized` — The condition `tenant_column = tenant_id`

### `TenantQueryExt`

- `fn` **in_tenant**`(self: Self, tenant_id: Self::Model::TenantId) -> Self` — Restricts this query to one tenant
## `net`

- `struct` **BlockedAddress** — The error for a refused destination. Its message names the host, never
- `struct` **GuardedResolver** (needs feature `notifications` or `oauth`) — A DNS resolver that keeps only the addresses an [`OutboundGuard`]
- `struct` **OutboundGuard**` { allow_private: bool, allow: Vec<String> }` — Which outbound addresses are allowed
- `enum` **RefusedUrl** — Why `OutboundGuard::check_url` refused a URL
- `fn` **is_blocked** (needs feature `notifications` or `oauth`)`(err: &Error) -> bool` — Whether a reqwest error was caused by the guard refusing an address
- `fn` **is_public**`(ip: IpAddr) -> bool` — Whether `ip` is a publicly routable address

### `BlockedAddress`

- `fn` **host**`(self: &Self) -> &str` — The refused host or address

### `GuardedResolver` (needs feature `notifications` or `oauth`)

- `fn` **filter**`(self: &Self, host: &str, addrs: impl Trait) -> Result<Vec<SocketAddr>, BlockedAddress>` — Keeps the allowed addresses among `addrs` resolved for `host`
- `fn` **new**`(guard: OutboundGuard) -> Self` — A resolver enforcing `guard`

### `OutboundGuard`

- `fn` **allow_all**`() -> Self` — A guard that allows everything
- `fn` **allows_host**`(self: &Self, host: &str) -> bool` — Whether `host` (a name, not an address) is allowed by name
- `fn` **apply** (needs feature `notifications` or `oauth`)`(self: &Self, builder: ClientBuilder) -> ClientBuilder` — Installs the guard on a reqwest client: a resolver that drops
- `fn` **check_host**`(self: &Self, host: &str) -> Result<(), BlockedAddress>` — Checks a host as it appears in a URL: an IP literal (`127.0.0.1`,
- `fn` **check_url** (needs feature `notifications` or `oauth`)`(self: &Self, url: &str) -> Result<(), RefusedUrl>` — Checks a URL before sending: it must parse and have a host, and
- `fn` **is_allowed**`(self: &Self, ip: IpAddr) -> bool` — Whether a connection to `ip` is allowed: it is public, or the guard

### `RefusedUrl`

- `variant` **Blocked** — The host is an address the guard refuses
- `variant` **Invalid** — The URL does not parse, or has no host (`mailto:`, `data:`)
## `notifications` (needs feature `notifications`)

- `enum` **Channel** — Where a notification goes. Returned by [`super::Notifier::channels`]
- `struct` **Delivery**` { id: String, event: String, target: Target }` — A rendered notification for one channel: the job payload of
- `struct` **Field**` { name: String, value: String }` — One `name: value` line of a [`Message`]
- `struct` **Message**` { title: String, body: Option<String>, url: Option<String>, fields: Vec<Field> }` — What a notification says, independent of channel. Each channel renders
- `struct` **NotificationWorker** — Sends one [`Delivery`]
- `trait` **Notifier** — A notification type. Implement it on a `Serialize` struct holding the
- `const` **QUEUE** — The queue notification deliveries are enqueued on
- `struct` **Report**` { accepted: usize, skipped: usize, failed: usize }` — What a single [`Notifier::deliver_later`] call did, per channel
- `enum` **Target** — A rendered destination. `None` destinations are resolved from the

### `Channel`

- `variant` **Email** (needs feature `mailer`) — Email through the app's mailer. Empty `to` uses
- `variant` **Slack** — A Slack incoming webhook. `None` uses `notifications.slack.webhook_url`
- `variant` **SlackFor** — A Slack incoming webhook looked up by `key` through the app's
- `variant` **Webhook** — A JSON `POST`. `None` uses `notifications.webhook.url` together with
- `variant` **WebhookFor** — A JSON `POST` whose URL, secret and headers are looked up by `key`
- `fn` **and_to** (needs feature `mailer`)`(self: Self, recipient: impl Trait) -> Self` — Add another email recipient. No effect on other channels
- `fn` **email** (needs feature `mailer`)`() -> Self` — Email the default recipients from `notifications.email.to`
- `fn` **email_to** (needs feature `mailer`)`(to: impl Trait) -> Self` — Email a specific recipient. Chain [`Channel::and_to`] for more
- `fn` **from** (needs feature `mailer`)`(self: Self, sender: impl Trait) -> Self` — Set the email sender. No effect on other channels
- `fn` **header**`(self: Self, name: impl Trait, value: impl Trait) -> Self` — Add a request header to a webhook. No effect on other channels
- `fn` **name**`(self: &Self) -> &str` — The channel's name in logs and job payloads
- `fn` **signed**`(self: Self, with: impl Trait) -> Self` — Sign webhook requests with HMAC-SHA256 under `secret` (see
- `fn` **slack**`() -> Self` — The default Slack webhook from `notifications.slack.webhook_url`
- `fn` **slack_for**`(key: impl Trait) -> Self` — A Slack incoming webhook named by `key` (e.g. a project ID), looked up
- `fn` **slack_url**`(url: impl Trait) -> Self` — A specific Slack incoming-webhook URL, e.g. one stored per team or
- `fn` **webhook**`() -> Self` — The default webhook from `notifications.webhook`
- `fn` **webhook_for**`(key: impl Trait) -> Self` — A webhook named by `key`, whose URL, secret and headers are looked up
- `fn` **webhook_url**`(url: impl Trait) -> Self` — A specific webhook URL, unsigned unless [`Channel::signed`] is added

### `Message`

- `fn` **body**`(self: Self, body: impl Trait) -> Self`
- `fn` **field**`(self: Self, name: impl Trait, value: impl Trait) -> Self`
- `fn` **new**`(title: impl Trait) -> Self`
- `fn` **url**`(self: Self, url: impl Trait) -> Self`

### `Notifier`

- `fn` **channels**`(self: &Self, ctx: &AppContext) -> Vec<Channel>` — Where to deliver it. Decided per notification, so it can depend on
- `fn` **deliver_later**`(self: &Self, ctx: &AppContext) -> Pin<Box<dyn Future + Send>>` — Delivers to every channel in the background, through the
- `fn` **deliver_now**`(self: &Self, ctx: &AppContext) -> Pin<Box<dyn Future + Send>>` — Delivers to every channel now, in this task, bypassing the queue and
- `fn` **deliveries**`(self: &Self, ctx: &AppContext) -> Result<(Vec<Delivery>, usize)>` — Renders one [`Delivery`] per deliverable channel, and counts the
- `fn` **email** (needs feature `mailer`)`(self: &Self, message: &Message) -> Result<EmailContent>` — The email's parts. Defaults to [`EmailContent::from_message`]; use
- `fn` **event**`() -> String` — The event name sent to webhooks (`X-Loco-Event`). Defaults to the
- `fn` **message**`(self: &Self) -> Message` — The notification's content
- `fn` **priority**`() -> Option<i32>` — Background-queue priority for the deliveries
- `fn` **slack_payload**`(self: &Self, message: &Message) -> Value` — The JSON sent to a Slack incoming webhook. Defaults to
- `fn` **webhook_payload**`(self: &Self, payload: Value) -> Value` — The JSON body of a webhook. Receives the default payload (`id`,

### `Target`

- `variant` **Email** (needs feature `mailer`)
- `variant` **Slack**
- `variant` **SlackFor** — A Slack message to the URL [`Destinations`] gives for `key`
- `variant` **Webhook**
- `variant` **WebhookFor** — A webhook to the URL, secret and headers [`Destinations`] gives for
- `fn` **name**`(self: &Self) -> &str`
## `notifications::destination` (needs feature `notifications`)

- `struct` **Destination**` { url: String, secret: Option<String>, headers: BTreeMap<String, String> }` — Where one delivery goes, as returned by [`Destinations::resolve`]
- `trait` **Destinations** — Resolves the keys of `Channel::slack_for`
- `fn` **has_destinations**`(ctx: &AppContext) -> bool` — Whether `ctx` has [`Destinations`] registered
- `fn` **set_destinations**`(ctx: &AppContext, destinations: impl Trait)` — Registers the app's [`Destinations`]. Call it once, from

### `Destination`

- `fn` **header**`(self: Self, name: impl Trait, value: impl Trait) -> Self` — Add a webhook request header
- `fn` **new**`(url: impl Trait) -> Self` — A destination at `url`, unsigned and with no extra headers
- `fn` **signed**`(self: Self, secret: impl Trait) -> Self` — Sign webhook requests under `secret`
- `fn` **signed_opt**`(self: Self, secret: Option<String>) -> Self` — Sign webhook requests under `secret` when there is one

### `Destinations`

- `fn` **resolve**`(self: &Self, ctx: &AppContext, channel: &str, key: &str) -> Pin<Box<dyn Future + Send>>` — The destination for `key` on `channel` (`"slack"` or `"webhook"`),
## `notifications::email` (needs feature `mailer`, and `notifications`)

- `struct` **EmailContent**` { subject: String, text: String, html: String }` — The rendered parts of a notification email

### `EmailContent`

- `fn` **from_message**`(message: &Message) -> Self` — Plain email built from the message: the title as subject, then the
- `fn` **from_template**`(dir: &Dir, locals: &impl Trait) -> Result<Self>` — Renders a template directory (`subject.t`, `text.t`, `html.t`) with
## `notifications::slack` (needs feature `notifications`)

- `fn` **escape**`(text: &str) -> String` — Escapes the three characters Slack's `mrkdwn` treats as control
- `fn` **payload**`(message: &Message) -> Value` — The default Slack payload for `message`
## `notifications::testing` (needs feature `notifications`)

- `struct` **Recorded**` { id: String, event: String, channel: String, to: Vec<String>, payload: Value, headers: BTreeMap<String, String>, signed: bool }` — One delivery as it would have been sent
- `fn` **clear**`(ctx: &AppContext)` — Forgets the deliveries recorded on `ctx`; recording stays on
- `fn` **deliveries**`(ctx: &AppContext) -> Vec<Recorded>` — Every delivery recorded on `ctx` so far, oldest first. Empty when
- `fn` **is_recording**`(ctx: &AppContext) -> bool` — Whether deliveries on `ctx` are recorded instead of sent
- `fn` **record**`(ctx: &AppContext)` — Turns recording on for `ctx`, as `notifications.stub: true` does. Has no

### `Recorded`

- `fn` **text**`(self: &Self) -> String` — The human-readable text of the delivery, to assert on regardless of
## `notifications::webhook` (needs feature `notifications`)

- `const` **DELIVERY_HEADER** — Header carrying the delivery ID
- `const` **EVENT_HEADER** — Header carrying the event name
- `const` **SIGNATURE_HEADER** — Header carrying the `sha256=<hex>` signature
- `const` **TIMESTAMP_HEADER** — Header carrying the attempt's Unix timestamp
- `fn` **sign**`(secret: &str, timestamp: &str, body: &[u8]) -> String` — The `X-Loco-Signature` value for `body` sent at `timestamp`
- `fn` **verify_signature**`(secret: &str, timestamp: &str, body: &[u8], signature: &str) -> bool` — Checks a received `X-Loco-Signature` header in constant time. For apps
## `scheduler`

- `struct` **Config**` { jobs: HashMap<String, Job>, output: Output }` — Configuration structure for the scheduler
- `enum` **Error** — Errors that may occur while operating the scheduler
- `struct` **Job**` { run: String, shell: bool, run_on_start: bool, cron: String, tags: Option<Vec<String>>, output: Option<Output> }` — Representing a single job in the scheduler
- `struct` **JobDescription**` { command: String, output: Output, environment: Environment }` — Structure representing the job command
- `enum` **Output** — Enum representing the scheduler job output
- `type` **Result** — Result type used in the module, with a custom error type
- `struct` **Scheduler**` { jobs: HashMap<String, Job> }` — Representing the scheduler itself
- `struct` **Spec**` { name: Option<String>, tag: Option<String> }` — Specification used to filter all scheduler job with the given Spec

### `Error`

- `variant` **ConfigNotFound**
- `variant` **Empty**
- `variant` **IO**
- `variant` **InvalidConfigSchema**
- `variant` **InvalidCronSyntax**
- `variant` **TaskNotFound**

### `Job`

- `fn` **prepare_command**`(self: &Self, binary_path: &Path, default_output: &Output, environment: &Environment) -> JobDescription` — Prepares a command description based on the job's configuration

### `JobDescription`

- `fn` **run**`(self: &Self) -> Result<Output>` — Executes this command string through the platform shell

### `Output`

- `variant` **STDOUT** — The STDOUT or STDERR of the job will view propagated
- `variant` **Silent** — Silent output, the STDOUT or STDERR of the job will not view out

### `Scheduler`

- `fn` **by_spec**`(self: Self, include_jobs: &Spec) -> Self` — Filters the scheduler's jobs based on the provided specification
- `fn` **check_schedules**`(self: &Self) -> Result<()>` — Whether [`Self::run`] would start: it does not with a schedule that
- `fn` **from_config**`(config: &Path, environment: &Environment) -> Result<Self>` — Creates a new scheduler instance from the given configuration file
- `fn` **new**`(data: &Config, environment: &Environment) -> Result<Self>` — Creates a new scheduler instance from the provided configuration data
- `fn` **run**`(self: Self) -> Result<()>` — Runs the scheduled jobs according to their cron expressions, until
- `fn` **shutdown_timeout**`(self: Self, limit: Duration) -> Self` — How long running jobs have to finish once the scheduler stops, 25
## `storage`

- `struct` **Storage**` { stores: BTreeMap<String, Box<dyn StoreDriver>>, strategy: Box<dyn StorageStrategy> }`
- `enum` **StorageError**
- `type` **StorageResult**
- `fn` **create_storage_provider**`(config: &Config) -> StorageResult<Storage>` — Builds the default [`Storage`] from `config.storage`

### `Storage`

- `fn` **as_store**`(self: &Self, name: &str) -> Option<&dyn StoreDriver>` — Returns a reference to the store with the specified name if exists
- `fn` **as_store_err**`(self: &Self, name: &str) -> StorageResult<&dyn StoreDriver>` — Returns a reference to the store with the specified name
- `fn` **copy**`(self: &Self, from: &Path, to: &Path) -> StorageResult<()>` — Copies content from one path to another in the storage
- `fn` **copy_with_policy**`(self: &Self, from: &Path, to: &Path, strategy: &dyn StorageStrategy) -> StorageResult<()>` — Copies content from one path to another in the storage using a specific
- `fn` **delete**`(self: &Self, path: &Path) -> StorageResult<()>` — Deletes content from the storage at the specified path
- `fn` **delete_with_policy**`(self: &Self, path: &Path, strategy: &dyn StorageStrategy) -> StorageResult<()>` — Deletes content from the storage at the specified path using a specific
- `fn` **download**`(self: &Self, path: &Path) -> StorageResult<T>` — Downloads content from the storage at the specified path
- `fn` **download_stream**`(self: &Self, path: &Path) -> StorageResult<BytesStream>` — Downloads content from storage as a stream, enabling efficient
- `fn` **download_stream_with_policy**`(self: &Self, path: &Path, strategy: &dyn StorageStrategy) -> StorageResult<BytesStream>` — Downloads content from storage as a stream using a specific strategy
- `fn` **download_with_policy**`(self: &Self, path: &Path, strategy: &dyn StorageStrategy) -> StorageResult<T>` — Downloads content from the storage at the specified path using a
- `fn` **exists**`(self: &Self, path: &Path) -> StorageResult<bool>` — Checks whether content exists at the specified path
- `fn` **exists_with_policy**`(self: &Self, path: &Path, strategy: &dyn StorageStrategy) -> StorageResult<bool>` — Checks whether content exists at the specified path using a specific
- `fn` **list**`(self: &Self, path: &Path, recursive: bool) -> StorageResult<Vec<ListEntry>>` — Lists entries whose paths start with the given prefix
- `fn` **list_with_policy**`(self: &Self, path: &Path, recursive: bool, strategy: &dyn StorageStrategy) -> StorageResult<Vec<ListEntry>>` — Lists entries whose paths start with the given prefix using a specific
- `fn` **new**`(stores: BTreeMap<String, Box<dyn StoreDriver>>, strategy: Box<dyn StorageStrategy>) -> Self` — Creates a new storage instance with the provided stores and strategy
- `fn` **presign_get**`(self: &Self, path: &Path, expire: Duration) -> StorageResult<PresignedRequest>` — Builds a presigned `GET` URL for `path` using the selected strategy
- `fn` **presign_get_with_policy**`(self: &Self, path: &Path, expire: Duration, strategy: &dyn StorageStrategy) -> StorageResult<PresignedRequest>` — Builds a presigned `GET` URL using a specific strategy
- `fn` **presign_put**`(self: &Self, path: &Path, expire: Duration, options: PresignPutOptions) -> StorageResult<PresignedRequest>` — Builds a presigned `PUT` URL for `path` using the selected strategy
- `fn` **presign_put_with_policy**`(self: &Self, path: &Path, expire: Duration, options: PresignPutOptions, strategy: &dyn StorageStrategy) -> StorageResult<PresignedRequest>` — Builds a presigned `PUT` URL using a specific strategy
- `fn` **rename**`(self: &Self, from: &Path, to: &Path) -> StorageResult<()>` — Renames content from one path to another in the storage
- `fn` **rename_with_policy**`(self: &Self, from: &Path, to: &Path, strategy: &dyn StorageStrategy) -> StorageResult<()>` — Renames content from one path to another in the storage using a specific
- `fn` **single**`(store: Box<dyn StoreDriver>) -> Self` — Creates a new storage instance with a single store and the default
- `fn` **stat**`(self: &Self, path: &Path) -> StorageResult<ListEntry>` — Retrieves metadata for a single path without downloading its content
- `fn` **stat_with_policy**`(self: &Self, path: &Path, strategy: &dyn StorageStrategy) -> StorageResult<ListEntry>` — Retrieves metadata for a single path using a specific strategy
- `fn` **upload**`(self: &Self, path: &Path, content: &Bytes) -> StorageResult<()>` — Uploads content to the storage at the specified path
- `fn` **upload_stream**`(self: &Self, path: &Path, stream: BytesStream) -> StorageResult<()>` — Uploads content from a stream to storage, enabling efficient
- `fn` **upload_stream_with_policy**`(self: &Self, path: &Path, stream: BytesStream, strategy: &dyn StorageStrategy) -> StorageResult<()>` — Uploads content from a stream using a specific strategy
- `fn` **upload_with_strategy**`(self: &Self, path: &Path, content: &Bytes, strategy: &dyn StorageStrategy) -> StorageResult<()>` — Uploads content to the storage at the specified path using a specific

### `StorageError`

- `variant` **Any**
- `variant` **Io**
- `variant` **Multi**
- `variant` **Store** (needs feature `storage-azure` or `storage-gcs` or `storage-s3`)
- `variant` **StoreNotFound**
- `variant` **UnableToReadBytes**
## `storage::drivers`

- `struct` **GetResponse** — The response of a [`StoreDriver::get`] call
- `struct` **ListEntry**` { path: String, is_dir: bool, content_length: Option<u64>, last_modified: Option<DateTime<Utc>>, etag: Option<String> }` — A single entry returned by [`StoreDriver::list`] or [`StoreDriver::stat`]
- `struct` **PresignPutOptions**` { content_type: Option<String> }` — Optional parameters for [`StoreDriver::presign_put`]
- `struct` **PresignedRequest**` { method: Method, uri: Uri, headers: HeaderMap }` — A presigned HTTP request returned by [`StoreDriver::presign_get`] or
- `trait` **StoreDriver**
- `struct` **UploadResponse**` { e_tag: Option<String>, version: Option<String> }`

### `GetResponse`

- `fn` **bytes**`(self: &Self) -> StorageResult<Bytes>` — Read all content and return it as `Bytes`
- `fn` **from_bytes**`(content: Bytes) -> Self` — Builds a `GetResponse` from an already-materialized byte buffer
- `fn` **into_stream**`(self: Self) -> StorageResult<BytesStream>` — Convert the response into a streaming bytes reader

### `ListEntry`

- `fn` **new**`(path: String, is_dir: bool, content_length: Option<u64>, last_modified: Option<DateTime<Utc>>, etag: Option<String>) -> Self` — Builds a `ListEntry` from listing/stat metadata

### `PresignedRequest`

- `fn` **new**`(method: Method, uri: Uri, headers: HeaderMap) -> Self` — Builds a `PresignedRequest`
- `fn` **url**`(self: &Self) -> String` — The presigned URL as a string

### `StoreDriver`

- `fn` **copy**`(self: &Self, from: &Path, to: &Path) -> Pin<Box<dyn Future + Send>>` — Copies the content from one path to another in the object store
- `fn` **delete**`(self: &Self, path: &Path) -> Pin<Box<dyn Future + Send>>` — Deletes the content at the specified path in the object store
- `fn` **exists**`(self: &Self, path: &Path) -> Pin<Box<dyn Future + Send>>` — Checks if the content exists at the specified path in the object store
- `fn` **get**`(self: &Self, path: &Path) -> Pin<Box<dyn Future + Send>>` — Retrieves the content from the specified path in the object store
- `fn` **get_stream**`(self: &Self, path: &Path) -> Pin<Box<dyn Future + Send>>` — Retrieves content from the specified path and returns it as a stream
- `fn` **list**`(self: &Self, path: &Path, recursive: bool) -> Pin<Box<dyn Future + Send>>` — Lists entries whose paths start with the given prefix
- `fn` **presign_get**`(self: &Self, path: &Path, expire: Duration) -> Pin<Box<dyn Future + Send>>` — Builds a presigned URL that lets a client `GET` the content at `path`
- `fn` **presign_put**`(self: &Self, path: &Path, expire: Duration, options: PresignPutOptions) -> Pin<Box<dyn Future + Send>>` — Builds a presigned URL that lets a client `PUT` content to `path`
- `fn` **rename**`(self: &Self, from: &Path, to: &Path) -> Pin<Box<dyn Future + Send>>` — Renames or moves the content from one path to another in the object
- `fn` **stat**`(self: &Self, path: &Path) -> Pin<Box<dyn Future + Send>>` — Retrieves metadata for a single path without downloading its content
- `fn` **upload**`(self: &Self, path: &Path, content: &Bytes) -> Pin<Box<dyn Future + Send>>` — Uploads the content represented by `Bytes` to the specified path in the
- `fn` **upload_stream**`(self: &Self, path: &Path, stream: BytesStream) -> Pin<Box<dyn Future + Send>>` — Uploads content from a stream to the specified path

### `UploadResponse`

- `fn` **new**`(e_tag: Option<String>, version: Option<String>) -> Self` — Builds an `UploadResponse` from upload metadata
## `storage::drivers::aws` (needs feature `storage-s3`)

- `struct` **Credential**` { key_id: String, secret_key: String, token: Option<String> }` — A set of AWS security credentials
- `fn` **new**`(bucket_name: &str, region: &str) -> StorageResult<Box<dyn StoreDriver>>` — Create new AWS s3 storage with bucket and region
- `fn` **with_credentials**`(bucket_name: &str, region: &str, credentials: Credential) -> StorageResult<Box<dyn StoreDriver>>` — Create new AWS s3 storage with bucket, region and credentials
- `fn` **with_credentials_and_endpoint**`(bucket_name: &str, region: &str, endpoint: &str, credentials: Credential) -> StorageResult<Box<dyn StoreDriver>>` — Create new AWS s3 storage with bucket, region and credentials and URL
- `fn` **with_endpoint**`(bucket_name: &str, region: &str, endpoint: &str) -> StorageResult<Box<dyn StoreDriver>>` — Create new AWS s3 storage with bucket, region and a custom endpoint (for
## `storage::drivers::azure` (needs feature `storage-azure`)

- `fn` **new**`(container_name: &str, account_name: &str, access_key: &str, endpoint: &str) -> StorageResult<Box<dyn StoreDriver>>` — Create new Azure storage
## `storage::drivers::gcp` (needs feature `storage-gcs`)

- `fn` **new**`(bucket_name: &str, credential_path: &str) -> StorageResult<Box<dyn StoreDriver>>` — Create new GCP storage
## `storage::drivers::local`

- `struct` **LocalStore** — Filesystem storage on `tokio::fs`, rooted at a directory
- `fn` **new**`() -> Box<dyn StoreDriver>` — Create new filesystem storage rooted at the current working directory
- `fn` **new_with_prefix**`(prefix: impl Trait) -> StorageResult<Box<dyn StoreDriver>>` — Create new filesystem storage with `prefix` applied to all paths
## `storage::drivers::mem`

- `struct` **MemStore** — In-memory storage: a sorted map from key to content
- `fn` **new**`() -> Box<dyn StoreDriver>` — Create new in-memory storage
## `storage::drivers::null`

- `struct` **NullStorage**
- `fn` **new**`() -> Box<dyn StoreDriver>` — Constructor for creating a new `Store` instance
## `storage::drivers::opendal_adapter` (needs feature `storage-azure` or `storage-gcs` or `storage-s3`)

- `struct` **OpendalAdapter**

### `OpendalAdapter`

- `fn` **new**`(opendal_impl: Operator) -> Self` — Constructor for creating a new `Store` instance
## `storage::strategies`

- `trait` **StorageStrategy**

### `StorageStrategy`

- `fn` **copy**`(self: &Self, storage: &Storage, from: &Path, to: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **delete**`(self: &Self, storage: &Storage, path: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **download**`(self: &Self, storage: &Storage, path: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **download_stream**`(self: &Self, storage: &Storage, path: &Path) -> Pin<Box<dyn Future + Send>>` — Download content as a stream for memory-efficient large file handling
- `fn` **exists**`(self: &Self, storage: &Storage, path: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **list**`(self: &Self, storage: &Storage, path: &Path, recursive: bool) -> Pin<Box<dyn Future + Send>>`
- `fn` **presign_get**`(self: &Self, storage: &Storage, path: &Path, expire: Duration) -> Pin<Box<dyn Future + Send>>`
- `fn` **presign_put**`(self: &Self, storage: &Storage, path: &Path, expire: Duration, options: PresignPutOptions) -> Pin<Box<dyn Future + Send>>`
- `fn` **rename**`(self: &Self, storage: &Storage, from: &Path, to: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **stat**`(self: &Self, storage: &Storage, path: &Path) -> Pin<Box<dyn Future + Send>>`
- `fn` **upload**`(self: &Self, storage: &Storage, path: &Path, content: &Bytes) -> Pin<Box<dyn Future + Send>>`
- `fn` **upload_stream**`(self: &Self, storage: &Storage, path: &Path, stream: BytesStream) -> Pin<Box<dyn Future + Send>>` — Upload content from a stream for memory-efficient large file handling
## `storage::strategies::replicated`

- `enum` **FailurePolicy** — How many secondary-store failures a [`ReplicatedStrategy`] tolerates before
- `struct` **ReplicatedStrategy**` { primary: String, secondaries: Option<Vec<String>>, failure_policy: FailurePolicy, read_from_secondaries: bool }` — Replicates operations across a primary store and optional secondaries

### `FailurePolicy`

- `variant` **AllowAll** — Never fail because of secondary-store errors
- `variant` **AllowSingleFailure** — Tolerate a single secondary failure; fail if more than one errors
- `variant` **FailAtFailures** — Fail once the number of secondary failures reaches `count`
- `variant` **FailIfAny** — Fail if any secondary store errors
- `fn` **should_fail**`(self: &Self, errors: &BTreeMap<String, String>) -> bool`

### `ReplicatedStrategy`

- `fn` **backup**`(primary: &str, secondaries: Option<Vec<String>>, failure_policy: FailurePolicy) -> Self` — Backup configuration: reads are served from the primary only
- `fn` **mirror**`(primary: &str, secondaries: Option<Vec<String>>, failure_policy: FailurePolicy) -> Self` — Mirror configuration: reads fall back to secondaries when the primary
- `fn` **new**`(primary: &str, secondaries: Option<Vec<String>>, failure_policy: FailurePolicy, read_from_secondaries: bool) -> Self` — Creates a new [`ReplicatedStrategy`]
## `storage::strategies::single`

- `struct` **SingleStrategy**` { primary: String }` — Represents a single storage strategy

### `SingleStrategy`

- `fn` **new**`(primary: &str) -> Self` — Creates a new instance of `SingleStrategy` with the specified primary
## `storage::stream`

- `struct` **BytesStream** — A stream of bytes that abstracts over the underlying storage implementation

### `BytesStream`

- `fn` **collect**`(self: Self) -> Result<Bytes, Error>` — Collect the entire stream into a single `Bytes` buffer
- `fn` **from_body_stream**`(stream: S) -> Self where S: Stream<Item = Result<Bytes, Error>> + Send` — Create a `BytesStream` from an axum request body
- `fn` **into_body**`(self: Self) -> Body` — Convert the `BytesStream` into an axum `Body` for HTTP responses
## `task`

- `trait` **Task** — A trait defining the behavior of a task
- `struct` **TaskInfo**` { name: String, detail: String }` — Information about a task, including its name and details
- `struct` **Tasks** — Managing and running tasks
- `struct` **Vars**` { cli: BTreeMap<String, String> }` — Struct representing a collection of task arguments

### `Task`

- `fn` **run**`(self: &Self, app_context: &AppContext, vars: &Vars) -> impl Trait` — Execute the task with the provided application context and variables
- `fn` **task**`(self: &Self) -> TaskInfo` — Get information about the task

### `Tasks`

- `fn` **list**`(self: &Self) -> Vec<TaskInfo>` — List all registered tasks with their information
- `fn` **names**`(self: &Self) -> Vec<String>` — List of all tasks names
- `fn` **register**`(self: &mut Self, task: impl Trait)` — Register a new task to the registry
- `fn` **run**`(self: &Self, app_context: &AppContext, task: &str, vars: &Vars) -> Result<()>` — Run a registered task by name with provided variables

### `Vars`

- `fn` **args**`(self: &Self) -> &[String]` — Every argument given after the task name, verbatim and in order
- `fn` **cli_arg**`(self: &Self, key: &str) -> Result<&str>` — Retrieves the value associated with the given key from the `cli` list
- `fn` **confirm**`(self: &Self, question: &str) -> Result<()>` — Asks `question` before a task does what cannot be undone, and returns
- `fn` **from_args**`(args: Vec<String>) -> Self` — Create [`Vars`] from the raw tokens given after the task name
- `fn` **from_cli_args**`(args: Vec<(String, String)>) -> Self` — Create [`Vars`] instance from cli arguments
- `fn` **secret_arg**`(self: &Self, key: &str) -> Result<String>` — `cli_arg` for a secret: `password:-` reads it from the first line of standard input. The
## `testing::app` (needs feature `testing`)

- `struct` **BootTest** — [`boot_test`]'s options; `.await` it to boot
- `struct` **TestApp**` { ctx: AppContext, request: TestServer, app_context: AppContext, router: Option<Router> }` — A booted app for one test: its context and an in-process HTTP client
- `fn` **boot_test**`() -> BootTest<H>` — Boots the app `H` for a test. Await it for a [`TestApp`] whose database

### `BootTest<H>`

- `fn` **config**`(self: Self, config: Config) -> Self` — Boot with this configuration instead of `config/test.yaml`
- `fn` **fixture_path**`(self: Self, dir: impl Trait) -> Self` — Read the fixtures from `dir` instead of `tests/fixtures` (Rails
- `fn` **isolated**`(self: Self) -> Self` — Run without the wrapping transaction (Rails
- `fn` **request_config**`(self: Self, config: RequestConfig) -> Self` — Settings of the test server behind [`TestApp::request`]

### `TestApp`

- `fn` **assert_emails** (needs feature `mailer`)`(self: &Self, count: usize)` — Fails the test unless exactly `count` mails were sent
- `fn` **assert_enqueued_emails** (needs feature `mailer`)`(self: &Self, count: usize)` — Fails the test unless exactly `count` mails were queued with
- `fn` **assert_enqueued_jobs**`(self: &Self, count: usize)` — Fails the test unless exactly `count` jobs were queued
- `fn` **assert_enqueued_with**`(self: &Self, args: &J::Args)` — Fails the test unless a `J` was queued with `args` (Rails'
- `fn` **assert_no_emails** (needs feature `mailer`)`(self: &Self)` — Fails the test if any mail was sent
- `fn` **assert_no_enqueued_jobs**`(self: &Self)` — Fails the test if any job was queued
- `fn` **assert_performed_jobs**`(self: &Self, count: usize)` — Fails the test unless exactly `count` jobs ran
- `fn` **clear_enqueued_jobs**`(self: &Self)` — Forgets the jobs queued and run so far; the waiting ones are dropped
- `fn` **deliveries** (needs feature `mailer`)`(self: &Self) -> Deliveries` — The mails sent so far (Rails' `ActionMailer::Base.deliveries`)
- `fn` **enqueued_jobs**`(self: &Self) -> Vec<EnqueuedJob>` — Every job queued since boot (or the last
- `fn` **enqueued_jobs_of**`(self: &Self) -> Vec<EnqueuedJob>` — The queued jobs of `J`, oldest first
- `fn` **fixture** (needs feature `postgres` or `sqlite`)`(self: &Self, label: &str) -> Result<R> where R: FixtureRecord, R::Model: Keyed` — The fixture labelled `label`, as this test sees it (Rails'
- `fn` **perform_enqueued_jobs**`(self: &Self) -> Result<usize>` — Runs the jobs waiting on the queue, and the jobs they queue in turn,
- `fn` **performed_jobs**`(self: &Self) -> Vec<EnqueuedJob>` — Every job run so far, oldest first
- `fn` **run_task**`(self: &Self, name: &str, vars: &[(&str, &str)]) -> Result<()>` — Runs the task `name` with `vars` (`[("dry_run", "true")]`) as
- `fn` **scope** (needs feature `postgres` or `sqlite`)`(self: &Self, fut: F) -> impl Trait` — Run `fut` as app code runs: this test's database is the one statements
## `testing::db` (needs feature `testing`)

- `struct` **Any** (needs feature `postgres` or `sqlite`)
- `struct` **PostgresTest** (needs feature `postgres`)
- `struct` **SqliteTest** (needs feature `postgres` or `sqlite`)
- `trait` **TestSupport** (needs feature `postgres` or `sqlite`)
- `fn` **init_test_db_creation** (needs feature `postgres` or `sqlite`)`(conn_str: &str) -> Result<Box<dyn TestSupport>>` — Initializes a test database connection

### `Any` (needs feature `postgres` or `sqlite`)

- `fn` **new**`(conn_str: &str) -> Self`

### `PostgresTest` (needs feature `postgres`)

- `fn` **new**`(conn_str: &str) -> Result<Self>` — Creates a new `PostgreSQL` test database

### `SqliteTest` (needs feature `postgres` or `sqlite`)

- `fn` **new**`(conn_str: &str) -> Result<Self>` — Prepare new `SQLite` connection string

### `TestSupport` (needs feature `postgres` or `sqlite`)

- `fn` **cleanup_db**`(self: &Self)` — Cleans up the database
- `fn` **get_connection_str**`(self: &Self) -> &str` — Returns the connection string
- `fn` **init_db**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Initializes the database
## `testing::inertia` (needs feature `testing`)

- `fn` **inertia_page**`(res: &TestResponse) -> Value` — The page object of an Inertia response
## `testing::jobs` (needs feature `testing`)

- `struct` **EnqueuedJob**` { id: String, name: String, queue: String, args: Value, run_at: Option<DateTime<Utc>> }` — A job a test queued
## `testing::redaction` (needs feature `testing`)

- `fn` **cleanup_email**`() -> Vec<(&str, &str)>` — Combines cleanup filters from emails  that can be dynamic
- `fn` **cleanup_user_model**`() -> Vec<(&str, &str)>` — Combines cleanup filters from various categories (user model, date, and
- `fn` **get_cleanup_date**`() -> &Vec<(&str, &str)>`
- `fn` **get_cleanup_mail**`() -> &Vec<(&str, &str)>`
- `fn` **get_cleanup_model**`() -> &Vec<(&str, &str)>`
- `fn` **get_cleanup_user_model**`() -> &Vec<(&str, &str)>`
## `testing::request` (needs feature `testing`)

- `struct` **RequestConfig**` { save_cookies: bool, default_content_type: Option<String>, default_scheme: String }` — Configuration for making requests in the test server
- `struct` **RequestConfigBuilder** — Builder pattern for constructing [`RequestConfig`] instances
- `const` **TEST_BINDING_SERVER** — The hostname to which the test server binds
- `const` **TEST_PORT_SERVER** — The port on which the test server will run
- `fn` **get_available_port**`() -> i32` — Returns a port number that no other call and no other process gets while this process runs
- `fn` **get_base_url_port**`(port: i32) -> String` — Constructs and returns the base URL used for the test server
- `fn` **request**`(callback: F) where F: FnOnce, Fut: Future<Output = ()>` — Boots the app with `boot_test` and calls `callback`
- `fn` **request_with_config**`(config: RequestConfig, callback: F) where F: FnOnce, Fut: Future<Output = ()>` — `request` with a custom [`RequestConfig`]

### `RequestConfigBuilder`

- `fn` **build**`(self: Self) -> RequestConfig` — Builds and returns a `RequestConfig` instance
- `fn` **default_content_type**`(self: Self, content_type: S) -> Self` — Sets the default content type for requests
- `fn` **default_scheme**`(self: Self, scheme: S) -> Self` — Sets the default scheme to use for requests
- `fn` **new**`() -> Self` — Creates a new [`RequestConfigBuilder`] with default values
- `fn` **save_cookies**`(self: Self, save: bool) -> Self` — Sets whether cookies should be saved for future requests
## `testing::response` (needs feature `testing`)

- `enum` **Expected** — What [`assert_response`] expects: a kind of answer, or one status
- `fn` **assert_response**`(response: &TestResponse, expected: impl Trait)` — Asserts the status of a response. Unlike `assert_status`, a failure shows

### `Expected`

- `variant` **Error** — Any `5xx`: Rails' `:error`
- `variant` **Missing** — `404`: Rails' `:missing`
- `variant` **Redirect** — Any `3xx`: Rails' `:redirect`
- `variant` **Status** — This status
- `variant` **Success** — Any `2xx`: Rails' `:success`
## `testing::routing` (needs feature `testing`)

- `fn` **assert_generates**`(table: &RouteTable, path: &str, handler: H, params: [(&str, &str); N]) where H: RouteHandler<T>` — Asserts that `handler` filled with `params` builds `path`
- `fn` **assert_recognizes**`(table: &RouteTable, (method, path): (Method, &str), handler: H, params: [(&str, &str); N]) where H: RouteHandler<T>` — Asserts that `method` at `path` runs `handler` with exactly `params` in
- `fn` **assert_routing**`(table: &RouteTable, (method, path): (Method, &str), handler: H, params: [(&str, &str); N]) where H: RouteHandler<T> + Clone` — Both directions: `method path` runs `handler` with `params`, and
## `testing::selector` (needs feature `testing`, and `testing-html`)

- `fn` **assert_attribute_eq**`(html: &str, selector: &str, attribute: &str, expected_value: &str)` — Asserts that the specified attribute of an element matching the given CSS
- `fn` **assert_attribute_exists**`(html: &str, selector: &str, attribute: &str)` — Asserts that an element matching the given CSS selector has the specified
- `fn` **assert_count**`(html: &str, selector: &str, expected_count: usize)` — Asserts that the number of elements matching the given CSS selector in the
- `fn` **assert_css_eq**`(html: &str, selector: &str, expected_text: &str)` — Asserts that the text content of an element matching the given CSS selector
- `fn` **assert_css_eq_list**`(html: &str, selector: &str, expected_texts: &[&str])` — Collects the text content of all elements matching the given CSS selector
- `fn` **assert_css_exists**`(html: &str, selector: &str)` — Asserts that an element matching the given CSS selector exists in the
- `fn` **assert_css_not_exists**`(html: &str, selector: &str)` — Asserts that an element matching the given CSS selector does **not** exist
- `fn` **assert_link**`(html: &str, selector: &str, expected_href: &str)` — Asserts that an `<a>` element matching the given CSS selector has the `href`
- `fn` **select**`(html: &str, selector: &str) -> Vec<String>` — Parses the given HTML string and selects the elements matching the specified CSS selector
## `testing::session` (needs feature `auth`, and `testing`)

- `fn` **sign_in**`(server: &mut TestServer, ctx: &AppContext, user_id: impl Trait) -> Result<()>` — Signs `server` in as the user whose session id is `user_id`
## `validation`

- `const` **BASE_FIELD** — The key [`ModelValidationErrors::messages`] reports errors that belong to
- `struct` **ModelValidationErrors**` { errors: BTreeMap<String, Vec<ValidationError>> }`
- `trait` **Validatable** — Implement `Validatable` for a model or params struct when you want it to
- `struct` **ValidationError**` { code: String, message: Option<String>, params: HashMap<String, Value> }` — One failed rule on one field: its code, an optional message and the rule's
- `trait` **ValidatorTrait** — A type that can be validated with a normalized error type
- `fn` **not_blank**`(value: &str) -> Result<(), ValidationError>` — A `validator` custom rule: fails a string that is empty or only whitespace

### `ModelValidationErrors`

- `fn` **is_empty**`(self: &Self) -> bool` — `true` when no rule failed
- `fn` **messages**`(self: &Self) -> BTreeMap<String, Vec<String>>` — The errors as display strings, per field: each error's `message`, or

### `Validatable`

- `fn` **validate**`(self: &Self) -> Result<(), ModelValidationErrors>` — Perform validation
- `fn` **validator**`(self: &Self) -> Box<dyn Validate>`

### `ValidatorTrait`

- `fn` **validate**`(self: &Self) -> Result<(), ModelValidationErrors>` — Perform validation and return a normalized error type
