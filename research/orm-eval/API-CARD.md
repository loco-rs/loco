# Loco ORM — API card

For G1. The Rust follows `loco-orm/SPEC.md` exactly; it is spec, not tested code (nothing is compiled yet). Every call names its executor (`&db` or `tx`), and nothing loads lazily.

## One scenario, both ways (BRIEF: users have many posts)

```ruby
class User < ApplicationRecord; has_many :posts; end
class Post < ApplicationRecord; belongs_to :user; scope :popular, -> { where("votes > ?", 10).where.not(published_at: nil) }; end

alice = User.create!(email: "alice@x.test", name: "Alice")                 # create
alice.posts.create!(title: "A1", votes: 5)
top   = Post.popular.order(published_at: :desc).limit(10)                  # scoped query
users = User.includes(:posts).order(:id); users.first.posts.size           # preload
post = Post.find_by!(title: "A1"); post.update!(title: "A1-edited")        # update
ActiveRecord::Base.transaction do                                          # transaction
  carol = User.create!(email: "carol@x.test", name: "Carol")
  carol.posts.create!(title: "C1")
  raise ActiveRecord::Rollback
end
```

```rust
#[model]
#[has_many(posts: Post)]
pub struct User { pub id: Id<User>, pub email: String, pub name: String, pub created_at: Timestamp }
#[model]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>, pub user_id: Id<User>, pub title: String, pub body: Option<String>,
    #[column(default)] pub votes: i64, pub published_at: Option<Timestamp>, pub created_at: Timestamp, pub updated_at: Timestamp,
}
fn popular() -> Cond<Post> { Post::votes.gt(10) & Post::published_at.is_not_null() }   // a scope is a function

let alice = User::new().email("alice@x.test").name("Alice").create(&db).await?;          // create
Post::new().user_id(alice.id).title("A1").votes(5).create(&db).await?;
let top: Vec<Post> = Post::filter(popular())                                             // scoped query
    .order_by(Post::published_at.desc()).limit(10).all(&db).await?;
let users = User::query().with(User::posts).order_by(User::id).all(&db).await?;          // preload: 2 statements
let n = users[0].posts().len();                                                          // compiles only after .with
let post = Post::filter(Post::title.eq("A1")).one(&db).await?;                           // update: title + updated_at
let post = post.change().title("A1-edited").update(&db).await?;
db.transaction(async |tx| {                                                              // transaction
    let carol = User::new().email("carol@x.test").name("Carol").create(tx).await?;
    Post::new().user_id(carol.id).title("C1").create(tx).await?;
    tx.set_rollback_only();
    Ok::<_, Error>(())
}).await?;
```

## What the compiler stops

- Wrong value type: `Post::votes.gt("ten")` — column `post::votes` is `i64`.
- Unloaded relation: `u.posts()` on a query without `.with(User::posts)`.
- Missing required column: `Post::new().user_id(id).create(&db)` — `post::title` is not set.
- Column from a table not in the query: `Post::filter(User::email.eq("x"))` — join it first.
- NULL into a NOT NULL column: `Post::new().title(None)`.
- Write on a replica: `Post::new()…create(&db.replica())` — `Replica` is not a primary executor.

## Three style forks
Real choices F1 made where the other side was reasonable. Nothing waits on your answer; the defaults go ahead.

**1. Create shape.** Default: type-state builder. Alternative: ActiveModel-style `Set`/`NotSet` struct (Sea-ORM).
```rust
Post::new().user_id(id).title("A1").create(&db).await?;                                   // default
post::ActiveModel { user_id: Set(id), title: Set("A1".into()), ..Default::default() }.insert(&db).await?;
```
Default costs: long generated type names in errors, and compile time on very wide tables is unmeasured. Alternative costs: a missing column is found by the database at run time.

**2. Preloaded data.** Default: typed wrapper `LoadedUser<L>` with `u.posts()`. Alternative: plain tuples.
```rust
for u in User::query().with(User::posts).all(&db).await? { u.posts(); }           // default
for (u, posts) in User::query().with(User::posts).all(&db).await? { posts; }      // alternative: Vec<(User, Vec<Post>)>
```
Default costs: a generated type per model, and function signatures need `loaded!(User { posts })`. Alternative costs: tuples nest badly past one level and lose names.

**3. Column names in code.** Default: `Post::title`, lower case, same as the field. Alternative: `Post::TITLE`.
```rust
Post::filter(Post::title.eq("A1"))                                                      // default
Post::filter(Post::TITLE.eq("A1"))                                                      // alternative
```
Default costs: a field named like a verb (`order`, `find`) must be renamed, and the constant breaks Rust's upper-case convention. Alternative costs: the column reads differently from the field it maps to.
