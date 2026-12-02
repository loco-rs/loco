# Loco ORM — API card

For G1. Every Rust line below compiles against `loco-orm` today; `loco-orm/tests/brief.rs` runs the full scenario. Every call names its executor (`db` or `tx`), and nothing loads lazily.

## One scenario, both ways (BRIEF: users have many posts)

```ruby
class User < ApplicationRecord; has_many :posts; end
class Post < ApplicationRecord; belongs_to :user; scope :popular, -> { where("votes > ?", 10).where.not(published_at: nil) }; end
alice = User.create!(email: "alice@x.test", name: "Alice")                 # create
alice.posts.create!(title: "A1", votes: 5)
top   = Post.popular.order(published_at: :desc).limit(10)                  # scoped query
users = User.includes(:posts).order(:id); users.first.posts.size           # preload
post  = Post.find_by!(title: "A1"); post.update!(title: "A1-edited")       # find + update
User.left_joins(:posts).group(:id, :email).count("posts.id")               # count per user
Post.order(:id).page(2).per(2)                                             # paginate (kaminari)
ActiveRecord::Base.transaction do                                          # transaction
  carol = User.create!(email: "carol@x.test", name: "Carol"); carol.posts.create!(title: "C1"); raise ActiveRecord::Rollback
end
post.destroy                                                               # delete
```

```rust
#[model] #[has_many(posts: Post)]
pub struct User { pub id: Id<User>, pub email: String, pub name: String, pub created_at: Timestamp }
#[model] #[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>, pub user_id: Id<User>, pub title: String, pub body: Option<String>,
    #[column(default)] pub votes: i32, pub published_at: Option<Timestamp>,
    pub created_at: Timestamp, pub updated_at: Timestamp,
}
impl Post { fn popular() -> Query<Post> { Post::filter(Post::votes.gt(10) & Post::published_at.is_not_null()) } }
let alice = User::new().email("alice@x.test").name("Alice").create(db).await?;          // create
Post::new().user_id(alice.id).title("A1").votes(5).create(db).await?;
let top = Post::popular().order_by(Post::published_at.desc()).limit(10).all(db).await?; // scoped query
let users = User::query().with(User::posts).order_by(User::id).all(db).await?;          // preload: 2 statements
let n = users[0].posts().len();                                                         // compiles only after .with
let post = Post::find_by(Post::title.eq("A1"), db).await.required()?;                   // find_by!
let post = post.change().title("A1-edited").update(db).await?;                          // also sets updated_at
let counts: Vec<(String, i64)> = User::query().left_join(User::posts)                   // count per user
    .group_by((User::id, User::email)).select((User::email, count_of(Post::id))).all(db).await?;
let page = Post::query().order_by(Post::id).paginate(2, 2, db).await?;                  // page.items, page.total
db.transaction(async |tx| {                                                             // transaction
    let carol = User::new().email("carol@x.test").name("Carol").create(tx).await?;
    Post::new().user_id(carol.id).title("C1").create(tx).await?;
    tx.set_rollback_only();                                                             // raise ActiveRecord::Rollback
    Ok(())
}).await?;
post.delete(db).await?;                                                                 // delete
```

## What the types catch

The first line rustc prints, copied from `loco-orm/tests/ui/*.stderr`:
- `Post::votes.gt("ten")` → ``column `post::votes` is `i32`; it cannot be compared with `&str` ``
- `Post::new().user_id(id).create(db)` → ``cannot create `Post`: required column `post::title` (`String`) is not set``
- `post.comments()` after only `.with(Post::user)` → ``relation `post::comments` is not loaded; add `.with(Post::comments)` to the query``

Also refused at compile time: a column of a table not in the query (`Post::filter(User::email.eq(..))`), `None` into a NOT NULL column, and any typed write or `raw::execute` on a `Replica`.

## Three open choices

Taste questions where your answer would change the API. Nothing waits on them; the default ships if you say nothing. The alternative lines are not part of today's API.

**1. Name of a row with relations loaded.** Default: `post::With<..>` (D69.2).
```rust
fn summary(p: &post::With<(post::user,)>) -> String { p.user().email.clone() }   // default
fn summary(p: &LoadedPost<(post::user,)>) -> String { p.user().email.clone() }   // alternative
```
`post::With` keeps every generated name inside the model's module; `LoadedPost` reads better in a signature but adds one more top-level name per model.

**2. "Not found is an error".** Default: one adapter, `.required()`, on any finder that returns `Option` (D69.7).
```rust
Post::find_by(Post::title.eq("A1"), db).await.required()?;     // default
Post::find_by_or_not_found(Post::title.eq("A1"), db).await?;   // alternative: one named finder per Rails bang
```
`.required()` is one spelling for `find_by`, `first`, `last` and loaded rows; named finders map one-to-one to Rails' `find_by!`/`first!`/`last!` but double the finder list.

**3. Case of column names.** Default: `Post::votes`, same as the field.
```rust
Post::filter(Post::votes.gt(10))   // default
Post::filter(Post::VOTES.gt(10))   // alternative
```
Lower case reads like the field, but columns share `Post::` with the model's verbs, which is why most of the 23 reserved field names (`count`, `first`, `find`, ...) exist; upper case frees the query-verb names and follows Rust's constant convention, but reads differently from the field.

## State at G1

- Compile-fail probes: 80/80 give the intended error (KPI 5, verify 8).
- API scan: 0 violations over 340 public items.
- BRIEF returns the same ten values as ActiveRecord on SQLite and Postgres (verify 8).
