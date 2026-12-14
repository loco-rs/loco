# One app, four builds: Rails vs Loco (SeaORM) vs Loco (loco-orm), by hand and with `loco new` + generators

The same blog app (users, posts, comments, tags many-to-many, validations, slug callback,
`published`/`recent` scopes, counter cache, eager loading, pagination, a transaction, a
column-rename migration, JSON API for posts) built three times against `SPEC.md`:

| | Stack | Dir |
|---|---|---|
| **A** | Rails 8.1.4.1, Ruby 3.3.6, ActiveRecord, SQLite, the Rails way | `rails/` |
| **B** | Loco as released (loco-rs 1.4.0, SeaORM 2.0.4), `loco new` + `cargo loco generate` + sea-orm-cli | `loco-seaorm/blog/` |
| **C** | Loco from this branch with `loco-orm` (`orm` feature), SQLite, hand-assembled (phase 1, before generators existed) | `loco-orm/` |
| **C2** | Same branch after core + generators merged: `loco new` (built from this checkout, `LOCO_DEV_MODE_PATH`) + `cargo loco generate`, then edited | `loco-orm-gen/` |

All three pass the same 22 named SPEC tests (11 model + 11 request). Raw output is in
`rails/TEST_OUTPUT.txt`, `loco-seaorm/TEST_OUTPUT.txt`, `loco-orm/TEST_OUTPUT.txt`. B's other
commands are in `loco-seaorm/commands.log`. Machine-readable numbers: `compare.json`.

| | Result |
|---|---|
| A | `bin/rails test`: 22 runs, 89 assertions, 0 failures |
| B | `cargo test`: 51 passed, 0 failed (22 SPEC tests + 29 tests the starter generated); fmt and `clippy -D warnings` clean |
| C | `cargo test`: 22 passed (11 models + 11 requests), 0 failed; fmt and `clippy -D warnings` clean |
| C2 | `cargo test`: 52 passed, 0 failed (the same 22 SPEC tests + 30 the starter generated); fmt and `clippy -D warnings` clean. Output: `loco-orm-gen/TEST_OUTPUT.txt`; generator commands: `loco-orm-gen/commands.log` |

## Headline, stated plainly

**Update, phase 2 (C2, generators on this branch).** Rebuilt with `loco new` + generators, C2 has 1287 hand-written lines
(A 407, B 1571, C 1099) and 1667 starter/generated lines (B 1947). The domain layers (models + migrations + controllers/DTOs
+ tests, excluding wiring) are 1024 against B's 1315: 22% less than B, and 6% more than hand-assembled C because the starter's
`support.rs` and the generated controller/test layout add some lines. The generators are a real gain in wiring: the `mod`
lines, routes and migration registration were written by `generate`, not by me. Still not Rails-short. Cold build+test, 4 cores, one build at a time:
A 1.2 s (no compile), B 104 s, C 117 s, C2 157 s (see section 9). Generator friction is listed in section 6b.

- **C vs B (what this branch changes): clearly shorter and simpler.** Models 160 vs 402 lines,
  migrations 69 vs 116, total hand-written 1099 vs 1571, and C has no generated layer at all
  where B carries 1947 generated lines and an extra codegen step.
- **C vs A (Rails): not shorter.** Rails needs 407 hand-written lines; C needs 1099 (2.7x).
  C's *model* is close to Rails in shape (see side by side); the gap is Rust ceremony
  (DTOs, typed responses, test boot helpers, wiring) and that C has no `loco new` or
  generators yet.
- Language density differs: Ruby spends a line on `end`, Rust on `}` and imports, and rustfmt puts
  chained calls on separate lines. Treat cross-language ratios as indicative, not exact.

## 1. Lines of code per layer

Tool: `apps3/loc.py` (`python3 loc.py --files` for per-file numbers, `--json` writes `loc.json`).
Rules: count non-blank, non-comment lines (Rust `//` and `/* */`; Ruby/YAML/TOML `#`) in
`.rs .rb .yaml .yml .toml`. Skipped: `target/ log/ tmp/ storage/ vendor/ node_modules/ snapshots/ .claude/ .agents/ .github/`.
Buckets: **models**, **migrations**, **controllers** (controllers + DTO/view types + route files),
**tests** (including support helpers), **wiring** (`app.rs`, `lib.rs`, `main.rs`, `Cargo.toml`,
`config/*.yaml`), **generated** (code a generator or starter produced that I did not write
for the domain: B's `_entities/`, the starter's auth/user/mailer/worker/task/fixtures/test stubs;
Rails' `config/`, `schema.rb`, etc.). "Hand-written" = everything except generated.
C has nothing in "generated" only because it has no generator; its wiring was written by hand.
C2 follows B's rule: starter files I did not edit (user model, auth controller/views/mailer/tasks/workers/fixtures, the users migration, the starter's users/auth/task/worker tests) are "generated"; files a generator wrote and I rewrote are counted by final content, as hand-written. C2's wiring (263) is mostly the starter's own config/Cargo/app.rs, so compare "domain excl. wiring": A 407, B 1315, C 967, C2 1024.

| Layer | A Rails | B Loco+SeaORM | C Loco+loco-orm (hand) | C2 (`loco new`+generators) |
|---|---:|---:|---:|---:|
| models | 56 | 402 | 160 | 148 |
| migrations | 51 | 116 | 69 | 64 |
| controllers (+DTOs, routes) | 61 | 237 | 219 | 222 |
| tests | 239 | 560 | 519 | 590 |
| wiring (app/lib/main/Cargo/config) | 0 | 256 | 132 | 263 |
| **hand-written total** | **407** | **1571** | **1099** | **1287** |
| generated / starter | 143 | 1947 | 0 | 1667 |
| **grand total** | 550 | 3518 | 1099 | 2954 |

Selected files: Post model: A `post.rb` 36, B `models/posts.rs` 233, C `models/posts.rs` 123.
Posts DTOs: B 103, C 112. B `_entities/*` 220 lines for 5 entities (starter `users.rs` alone is 251
because it carries the auth code). B-only glue `validation.rs`: 51.

Caveat: starter-generated test stubs and wiring are counted under "generated" in B, so B's
`tests` and `wiring` rows hold only what I wrote or edited.

## 2. E1: add one model, a relation and a validation

Task: `Bookmark`: belongs_to user and post, `note` string at most 140, `user_id` unique scoped to
`post_id`, `has_many :bookmarks` on User and Post, plus one test. Done on throw-away copies of each app.
Records: `e1/a-e1.txt`, `e1/b-gen.txt`, `e1/b-migrate.txt`, `e1/b-test.txt`, `e1/c-e1.txt`.

| | A Rails | B Loco+SeaORM | C Loco+loco-orm |
|---|---|---|---|
| Commands | `bin/rails g model Bookmark user:references post:references note:string`; `bin/rails db:migrate`; `bin/rails test` | `cargo loco generate model bookmark user:references post:references note:string` (it ran migrate and regenerated entities itself); `cargo test` (needs `sea-orm-cli` on PATH) | none to generate; `cargo fmt`; `cargo test` |
| Files created | 3 (migration, model, test) | 4 (migration, model stub, entity, model test stub) | 2 (migration, model) |
| Files modified | 2 (`post.rb`, `user.rb`) + `schema.rb` regenerated | 7 (`migration/lib.rs`, `models/mod.rs`, `tests/models/mod.rs`, `_entities/{mod,prelude,posts,users}.rs`), all generated | 5 (`migrations/mod.rs`, `models/mod.rs`, `users.rs`, `posts.rs`, `tests/models/main.rs`) |
| Files you edit by hand | 4 (model, 2 has_many, test) | 2 (model, test) | 7 |
| Hand-written lines | 27 | 39 | 43 |
| Generated lines touched | migration 10, schema +12 | migration 19, entity 42, other ~20 | 0 |
| Wiring done for you? | yes | yes (generator wired mod and migrator) | no: 4 one-line `mod`/registration edits by hand |
| Relation on User/Post | `has_many` 1 line each | generated into `_entities/*` by `db entities` | 2 lines each (attribute + import) |
| Uniqueness validation | `validates :user_id, uniqueness: { scope: :post_id }` | hand-written query in `before_save` (23 lines in model) | `#[validate(unique(scope = post_id))]` |
| Length validation | `validates :note, length: { maximum: 140 }` | `Validator` struct with `#[validate(length(max = 140))]` + `Validatable` impl | `#[validate(length(max = 140))]` |
| Model file | 6 lines | 45 lines | 13 lines |

Honest points:
- A is the fastest to *do*: three commands, 27 hand lines, a generator for everything.
- B's generator does more for you than C's nothing: it wired mods and produced the has_many relations. But the
  model's validation and uniqueness are still hand-written (23 extra lines), with trait imports to chase.
- C's model is the smallest of the Rust two (13 lines, all declarative), but the surrounding wiring
  is manual because this branch has no generator for loco-orm.
- Migration-test breakage: in B and C my migration test said "revert the last 1 migration", so adding a
  6th migration broke it (B and C copies each had 1 existing test fail; the new Bookmark test passed).
  Rails' version of that test targets a version, so it kept passing (24 runs, 0 failures). That is my test design, not a stack
  property. The same targeting would fix B and C.

## 3. Things that exist only in B, and what replaced them in C

| Only in B | In C |
|---|---|
| `sea-orm-cli` install (`cargo install sea-orm-cli`); `cargo loco generate model` refuses to run without it | nothing to install |
| `db entities` step; `models/_entities/` (generated, never hand-edited): 220 lines for 5 entities | no codegen step: `#[model]` on the struct is the entity |
| entity/model split (`pub use super::_entities::posts::{ActiveModel, Column, Entity, Model}`) plus `impl ActiveModelBehavior` | one struct, one file |
| Hand-written `Validator` structs + `Validatable`; no uniqueness validator at all | `#[validate(presence, length(max = 200), unique)]` on fields |
| Validation errors rendered 400 by the released controller layer, and a hook's `DbErr::Custom` rendered as an internal error: needed `validation.rs` (51 lines) to return 422 | validation errors are 422 with `errors` out of the box |
| Counter cache hand-written in hooks (`comments_count`) | `#[belongs_to(post: Post, counter_cache = comments_count)]` |
| `dependent: destroy` hand-written in `before_delete` (loop comments, delete join rows) | `#[has_many(comments: Comment, dependent = delete)]` |
| Eager loading by hand: `load_one`, `load_many_to_many`, zip into a struct | `.with(Post::author).with(Post::tags)` |
| Pagination by hand: `paginate`, `num_items_and_pages`, `fetch_page`, build `Page` | `.paginate(page, per_page, db)` returning `Page<T>` |
| Tag filter by subquery with `select_only`/`join`/`into_subquery` | `Post::tags.any(Tag::name.eq(name))` |
| Starter code: users/auth/mailers/workers/tasks/fixtures (~1.9k generated lines, 29 starter tests) | not present (C started from nothing) |
| Trait imports (`ExprTrait`, `LoaderTrait`, `QueryTrait`, `RelationTrait`, `ActiveModelTrait`, `Select`, ...) | mostly prelude |
| Generator rough edges (hand-fixed): `author:references` pointed at a nonexistent table; unknown migration names generate `todo!()`; join table came out `post_tags` instead of the SPEC's `posts_tags` | `migrations!` macro and a schema DSL (`create_table`, `references`, `timestamps`) |

## 4. Same model: Post

**A: Rails** (`rails/app/models/post.rb`, relevant part)
```ruby
class Post < ApplicationRecord
  belongs_to :author, class_name: "User"
  has_many :comments, dependent: :destroy
  has_and_belongs_to_many :tags

  validates :title, presence: true, length: { maximum: 200 }
  validates :content, presence: true
  validates :slug, presence: true, uniqueness: true

  before_validation :generate_slug, on: :create, if: -> { slug.blank? }

  scope :published, -> { where(published_at: ..Time.current) }
  scope :recent, -> { order(published_at: :desc, id: :desc) }
  scope :tagged, ->(name) { where(id: joins(:tags).where(tags: { name: }).select(:id)) }
  ...
end
```

**C: loco-orm** (`loco-orm/src/models/posts.rs`)
```rust
#[model(crate = loco_rs::orm, timestamps, callbacks)]
#[belongs_to(author: User)]
#[has_many(comments: Comment, dependent = delete)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<User>,
    #[validate(presence, length(max = 200))]
    pub title: String,
    #[column(generate)]
    #[validate(presence, unique)]
    pub slug: String,
    #[validate(presence)]
    pub content: String,
    pub published_at: Option<Timestamp>,
    #[column(default)]
    pub comments_count: i32,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|post| {
            if let (Some(title), None) = (post.get(Post::title), post.get(Post::slug)) {
                post.set(Post::slug, parameterize(&title));
            }
            Ok(())
        });
    }
}

impl Post {
    pub fn only_published() -> Cond<Post> {
        Post::published_at.is_not_null() & Post::published_at.le(loco_rs::clock::now())
    }
    pub fn recent(q: orm::Query<Post>) -> orm::Query<Post> {
        q.order_by(Post::published_at.desc()).order_by(Post::id.desc())
    }
    pub fn tagged(name: &str) -> Cond<Post> {
        Post::tags.any(Tag::name.eq(name))
    }
}
```

**B: Loco + SeaORM** (`loco-seaorm/blog/src/models/posts.rs`, the entity itself lives in the generated `_entities/posts.rs`)
```rust
pub use super::_entities::posts::{ActiveModel, Column, Entity, Model};

#[derive(Debug, Validate)]
pub struct Validator {
    #[validate(length(min = 1, max = 200, message = "must be 1 to 200 characters"))]
    pub title: String,
    #[validate(length(min = 1, message = "can't be blank"))]
    pub content: String,
}
impl Validatable for ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator { title: self.title.as_ref().to_owned(), content: self.content.as_ref().to_owned() })
    }
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, db: &C, insert: bool) -> Result<Self, DbErr> where C: ConnectionTrait {
        let mut this = self;
        if insert {
            this.comments_count = ActiveValue::Set(0);
            if this.slug.is_not_set() || this.slug.as_ref().is_empty() {
                this.slug = ActiveValue::Set(parameterize(this.title.as_ref()));
            }
        }
        this.validate()?;
        let mut same_slug = Entity::find().filter(Column::Slug.eq(this.slug.as_ref().as_str()));
        if !insert { same_slug = same_slug.filter(Column::Id.ne(*this.id.as_ref())); }
        if this.slug.as_ref().is_empty() || same_slug.one(db).await?.is_some() {
            return Err(taken("slug"));
        }
        if !insert && this.updated_at.is_unchanged() {
            this.updated_at = ActiveValue::Set(chrono::Utc::now().into());
        }
        Ok(this)
    }
    async fn before_delete<C>(self, db: &C) -> Result<Self, DbErr> where C: ConnectionTrait { /* delete comments one by one, then post_tags: 15 lines */ }
}

impl Entity {
    pub fn published() -> Select<Self> {
        Self::find().filter(Column::PublishedAt.lte(chrono::Utc::now().fixed_offset()))
    }
    pub fn recent(self_: Select<Self>) -> Select<Self> {
        self_.order_by_desc(Column::PublishedAt).order_by_desc(Column::Id)
    }
    pub fn tagged(name: &str) -> Condition {
        let ids = post_tags::Entity::find().select_only().column(post_tags::Column::PostId)
            .join(JoinType::InnerJoin, post_tags::Relation::Tags.def())
            .filter(tags::Column::Name.eq(name)).into_query();
        Condition::all().add(Column::Id.in_subquery(ids))
    }
}
```

## 5. Same query: published posts with author and comment count, paginated

"Comment count" is the counter-cache column `comments_count` in all three (kept up to date by
the model layer), so no per-row count query is made.

**A: Rails**
```ruby
def self.feed(page, per_page, tag = nil)
  posts = published.recent
  posts = posts.tagged(tag) if tag
  [posts.includes(:author, :tags).offset((page - 1) * per_page).limit(per_page), posts.count]
end
```

**C: loco-orm**
```rust
pub async fn feed(page: u64, per_page: u64, tag: Option<&str>, db: &Db) -> orm::Result<Page<Listed>> {
    Post::filter(Post::only_published())
        .filter(tag.map(Post::tagged))
        .scope(Post::recent)
        .with(Post::author)
        .with(Post::tags)
        .paginate(page, per_page, db)
        .await
}
```

**B: Loco + SeaORM**
```rust
pub async fn feed(db: &DatabaseConnection, page: u64, per_page: u64, tag: Option<&str>) -> ModelResult<Page> {
    let mut query = Self::recent(Self::published());
    if let Some(tag) = tag {
        query = query.filter(Self::tagged(tag));
    }
    let paginator = query.paginate(db, per_page);
    let counts = paginator.num_items_and_pages().await?;
    let posts = paginator.fetch_page(page.saturating_sub(1)).await?;
    let authors = posts.load_one(users::Entity, db).await?;
    let tags = posts.load_many_to_many(tags::Entity, post_tags::Entity, db).await?;
    let items = posts.into_iter().zip(authors).zip(tags)
        .filter_map(|((post, author), tags)| Some(Listed { post, author: author?, tags }))
        .collect();
    Ok(Page { items, page, per_page, total: counts.number_of_items, total_pages: counts.number_of_pages })
}
```
Body lines: A 4, C 8 (rustfmt one call per line), B 17, plus B's hand-written `Page`/`Listed` structs.

## 6. Where C is NOT better than A or B

Stated plainly. None of these was fixed in the library (out of scope for this unit).

1. **(Obsolete after phase 2: C2 uses `loco new` and generators; see section 6b.) No `loco new` and no `cargo loco generate` for loco-orm on this branch.** I grepped `loco-gen/src` and
   `loco-new/src` for `loco_orm|loco-orm`: nothing. C is hand-assembled (modelled on `examples/orm_blog`):
   `Cargo.toml`, `main.rs`, `lib.rs`, `app.rs`, configs, `mod` files, migration registration. B and A
   have working generators. In E1, C needed 7 hand-edited files against B's 2 and A's 5.
2. **Rails is still the shortest**: 407 hand-written lines vs 1099 (C). Controllers 61 vs 219, tests 239 vs 519.
   Rust costs DTO structs, typed responses, explicit `Id::new(i64)` / `.into_inner()`, and test boot helpers.
3. **Name collisions from `#[model]`.** It reserves `New<Model>` and `<Model>Changes`; my request-body types
   `NewPost`/`PostChanges` collided, so I renamed them `PostInput`/`PostPatch`.
4. **Prelude clash:** `Query` in `loco_rs::prelude` is axum's; the ORM's is `orm::Query<Post>`. `request` is also
   ambiguous between the prelude and the test-support module.
5. **Hooks boilerplate:** `Hooks` needs `connect_workers`, `register_tasks`, `seed`, and `migrations()`, even for an
   app with no workers or tasks.
6. **Config keys required** that feel optional (logger needs `level` and `format`).
7. **clippy:** `fn main() -> loco_rs::Result<()>` trips `clippy::result_large_err`; I added an allow.
8. **Error body shapes differ from the SPEC.** NotFound renders `{"error":"not_found","description":"Resource was not found"}`
   (SPEC: `{"error":"not found"}`); validation renders 422 `{"error":"unprocessable_entity","description":"Validation failed","errors":...}`;
   unique-index violation is 409. C's request tests assert status and the `errors` key only. (Rails and B were
   written to the SPEC bodies.)
9. **Per-test-binary DB boot helper** is still hand-written; no shared fixture/harness equivalent to `rails test`.
10. **Library compile output:** building C prints dead-code warnings from `loco-orm/src/driver/*`. Not in app code.
11. **Migration test fragility** (see E1) exists in C as in B; it is a test-writing issue, but nothing in C's
    tooling nudges you toward the version-targeted form.

Also not a C win: A's join table was folded into the `CreateTags` migration and `create_with_tags` has no explicit
transaction in A (Rails runs `save` and the HABTM inserts in one transaction implicitly).

## 6b. Generators on this branch: what worked and what did not (C2)

Commands are in `loco-orm-gen/commands.log`. Worked: `loco new` offline from the checkout; `generate model` writes model, migration,
test and wiring and injects `has_many` into the related models; `generate migration RenameBodyToContentOnPosts` produced the
correct `rename_column` with no edit. Friction, each reproducible:

1. `generate model posts author:references` creates a bogus `authors` table and `use super::authors::Author` (compile error E0432).
   Workaround: `user:references:author_id`.
2. `generate controller posts index show create update delete` emits `index` twice (E0428, the file does not compile) plus skeleton
   routes shaped `api/posts/show`, and tests that call them. The result is not a REST controller; I rewrote it.
3. `generate model` `comments_count:int` gave `i64` with no default; the migration needs `integer(..).default(0)`, the model `#[column(default)]` + `i32`.
4. Join-table migration has `timestamps` and no unique `(post_id, tag_id)` index; the `counter_cache`, `dependent = delete`,
   `has_and_belongs_to_many`, `#[column(generate)]` and `callbacks` attributes cannot be passed to the generator: hand edits.
5. Generated models spell `created_at`/`updated_at` out; the old hand-written `timestamps` attribute is shorter. (kept the hand version)
6. There is no generator for DTOs; `pub mod posts;` in `dtos/mod.rs` was one hand-written `mod` line.
7. First `cargo loco generate` was a cold dev build, 2m10s.
8. Starter `User` needs `password` and `name` of 2+ chars, so test helpers set a password (`user()` in `tests/support.rs`).

## 7. Deviations from the SPEC (each app)

- **B:** join table named `post_tags` (generator default), SPEC says `posts_tags`; 422 for validation needs
  `src/models/validation.rs`.
- **A:** join table created inside the `CreateTags` migration (so 5 migrations, not 6); uses `:unprocessable_content`.
- **C, C2:** 404/422 body shapes as in section 6 item 8.

## 8. Reproduce

```sh
cd apps3/rails        && bin/rails test
cd apps3/loco-seaorm/blog && cargo test        # B generator commands need: export PATH=<dir with loco, sea-orm-cli>:$PATH
cd apps3/loco-orm     && cargo test
cd apps3/loco-orm-gen && cargo test            # C2; regenerate: see loco-orm-gen/commands.log
cd apps3 && python3 loc.py --files             # line counts
```
Never run two cargo builds at once; C's `Cargo.toml` points at this branch's `loco-rs` by path.

## 9. Cold build + test time (phase 2)

4 cores, one build at a time, `rm -rf target` first, dev profile, `cargo test --no-run` then `cargo test` (script: timing in the
session, numbers below measured once each; noise is probably 5-10%). A has no compile step; it was run warm (bundle installed),
`bin/rails test`, median of 2 clean runs.

| | Build (cold) | Test run | Total | Tests |
|---|---:|---:|---:|---:|
| A Rails | n/a | 1.2 s | 1.2 s | 22 |
| B Loco+SeaORM | 89.3 s | 14.4 s | 103.7 s | 51 |
| C Loco+loco-orm (hand) | 114.9 s | 1.8 s | 116.7 s | 22 |
| C2 `loco new`+generators | 138.4 s | 18.8 s | 157.2 s | 52 |

C2's build is slower than C's because the starter pulls in auth, mailer, argon2 and more features; C's hand-assembled `Cargo.toml`
enabled fewer. C2's test run is dominated by the starter's auth tests (password hashing); hand-assembled C ran its 22 SPEC tests in 1.8 s.
Also measured: the `loco` CLI itself, release build, cold: 67 s (`cd loco-new && cargo build --release`).
