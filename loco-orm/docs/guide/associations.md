# Associations

Maps to the Rails guide *Active Record Associations*. Examples use the bookstore models of [basics, section 3](basics.md#3-creating-models).

## 1. Overview

A relation is declared once, as an attribute on the model struct, and becomes a
typed constant (`Author::books`). It is used in four ways:

| Use | Form | SQL |
|---|---|---|
| query one record's related rows | `author.related(Author::books)` | `SELECT … WHERE author_id = ?` |
| load it for many records | `.includes(Author::books)` | one extra statement (one per link of a `through`) |
| filter by it | `Author::books.any(cond)` | `EXISTS (…)` |
| filter by whether it has rows | `Author::books.exists()`, `.missing()` | `INNER JOIN …`, `LEFT OUTER JOIN … IS NULL` |
| join it | `.joins(Author::books)`, `.left_joins(..)` | `JOIN … ON …` |

What Rails does and Loco does not: a relation is never a field or a method that
loads on first touch. `author.books` in Rails may or may not hit the database;
in Loco every database call is awaited, and runs on the database in scope or on the one `.on(..)` names.

As with Rails' `where.associated`, a filter by `.exists()` returns an author once per book: add
`.distinct()`, or use `.any(cond)`, which returns each author once.

Without relations, deleting an author and their books means writing the key
equality by hand each time:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author) -> Result<()> {
db.transaction(async |tx| {
    Book::filter(Book::author_id.eq(author.id)).delete_all().on(tx).await?;
    author.destroy().on(tx).await?;
    Ok(())
}).await?;
# Ok(()) }
```

With them the key lives in one place — and usually the database does the cascade
([section 7.3](#73-the-schema-is-yours)).

## 2. Types of relations

### 2.1 `belongs_to`

The model holds the foreign key.

```rust
# fn main() {}
use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::Author;

#[model]
#[belongs_to(author: Author)]                 // uses the field `author_id`
pub struct Essay {
    pub id: Id<Essay>,
    pub author_id: Id<Author>,
    pub title: String,
}
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, book: Book) -> Result<()> {
let author: Author = book.related(Book::author).sole().on(db).await?;
// or simply, since the key is a typed id:
let author: Author = Author::find(book.author_id).on(db).await?;
# let _ = author;
# Ok(()) }
```

The relation is required when the key field is `Id<Author>` and optional when it is
`Option<Id<Author>>`. When the key is not written as a field, `optional` (Rails `optional: true`) makes the
one the macro adds an `Option<Id<Author>>`. A nullable key can still demand
a parent that exists, as Rails' `belongs_to` does by default: `required` adds "Author must exist" to a
save whose key is `NULL` or names no row. The parent is looked up by one `SELECT` when the key is new
or changed, and not when it did not move; `required = always` looks every time
(`belongs_to_required_validates_foreign_key`). A composite foreign key works the same way. A polymorphic reference takes the same option, `#[polymorphic(Post, Page, required)]`: the lookup goes to the table the type column names, and a change of the type column re-checks too.

```rust
# fn main() {}
use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::Author;

#[model]
#[belongs_to(author: Author, foreign_key = author_id, required)]
pub struct Draft {
    pub id: Id<Draft>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}
```

The error is listed under the relation's name, `author`, not under the key column `author_id`, as in Rails: in the
422 answer it is `"author": [..]`.

`required` also refuses an empty key. To allow an empty key and still refuse one that names no row, leave `required`
out and look the parent up in `validate_in`:

```rust
# fn main() {}
use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::Author;

#[model(callbacks)]
#[belongs_to(author: Author, foreign_key = author_id)]
pub struct Memo {
    pub id: Id<Memo>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

impl Callbacks for Memo {
    async fn validate_in<E: Primary>(
        draft: &Draft<'_, Self>,
        errors: &mut loco_orm::error::ValidationErrors,
        db: &E,
    ) -> Result<()> {
        if let Some(id) = draft.get(Memo::author_id) {
            if !Author::filter(Author::id.eq(id)).exists().on(db).await? {
                errors.add_base("author", "must exist");
            }
        }
        Ok(())
    }
}
```

A foreign key constraint in the table refuses such a key too, as an `Error::ForeignKeyViolation` and not as a
validation error.

`default = path` (Rails `belongs_to :x, default: -> { .. }`) names an async fn that picks the parent when the key is NULL, before validation (see [associations-loading, section 154](associations-loading.md#154-unsaved-records-translated-names-and-belongs_to-default)).

Migration:

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("essays", |t| {
            t.id();
            t.references("author_id", "authors");     // bigint NOT NULL + index + foreign key
            t.string("title");
        });
    }
}
```

Assigning the parent is setting the key: `essay.change().set(Essay::author_id, other.id).update().on(db)`.
`essay.assoc(Essay::author)` is the writer for it: `.set(&other)` is `essay.author = other`, `.create(Author::new()..)`
is `create_author` and answers the updated essay and the author, `.build(..)` is `build_author`, and `.clear()` empties
an optional key.

### 2.2 `has_one`

The other model holds the key; at most one row. Put a unique index on the key.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, supplier: Supplier) -> Result<()> {
let account: Option<Account> = supplier.related(Supplier::account).first().on(db).await?;

let account = Account::new()
    .set(Account::supplier_id, supplier.id)
    .set(Account::account_number, "ACC-1001")
    .create().on(db).await?;
# let _ = account;
# Ok(()) }
```

`.first()` orders by the key when the relation has no order; `.take()` sends no `ORDER BY`, as Rails' reader does.

`supplier.assoc(Supplier::account).create(..)` is Rails' `create_account`: it fills in the key and takes the old
account out as `dependent` says. It inserts first, so with a unique index on the key use `.set_new(..)`, which
takes the old account out before the insert.

An account that leaves without a `dependent` is saved without its key, and its rules run. When they refuse it, or
refuse the new one of `set` or `set_new`, nothing changes and the error is `Error::HasOneNotSaved`; its `validation()`
says what is wrong.

### 2.3 `has_many`

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author, supplier: Supplier) -> Result<()> {
// `related` gives a Query<Book>; everything from the querying chapter applies.
let recent: Vec<Book> = author.related(Author::books)
    .filter(Book::year_published.ge(2020))
    .order(Book::created_at.desc())
    .all().on(db).await?;
let n: i64 = author.related(Author::books).count().on(db).await?;
let any: bool = author.related(Author::books).exists().on(db).await?;
let ids: Vec<Id<Book>> = author.related(Author::books).ids().on(db).await?;

// Creating a child is an ordinary create with the key set.
let book = Book::new()
    .set(Book::author_id, author.id)
    .set(Book::supplier_id, supplier.id)
    .set(Book::title, "A New Book")
    .set(Book::year_published, 2026)
    .set(Book::isbn, "978-0000000001")
    .set(Book::price, Decimal::new(1999, 2))
    .create().on(db).await?;

// Removing children.
let removed: u64 = author.related(Author::books).filter(Book::out_of_print.eq(true)).delete_all().on(db).await?;
# let _ = (recent, n, any, ids, book, removed);
# Ok(()) }
```

In the table, `books` is the writer `author.assoc(Author::books)`:

| Rails collection method | Loco |
|---|---|
| `author.books` | `author.related(Author::books).all()` |
| `author.books << book` | `books.push(&book)` |
| `books.create(..)`, `books.build(..)` | `books.create(Book::new()…)`, `books.build(Book::new()…)` |
| `books.delete(book)`, `books.destroy(book)` | `books.delete(&book)`: as `dependent` says, without one the key is set to NULL; `books.destroy(&book)` |
| `books.clear` | `books.clear()`: the key is set to NULL, or the rows are deleted with `dependent = delete` or `delete_all` |
| `books.destroy_all` | `books.destroy_all()`: each through its own `destroy`; `author.related(Author::books).delete_all()` is one `DELETE` |
| `books.size`, `books.empty?` | `books.size()`, `books.is_empty()`: from the counter cache when there is one |
| `books.count`, `books.exists?` | `author.related(Author::books).count()`, `.exists()` |
| `books.find(id)`, `books.where(..)` | `author.related(Author::books).find(id)`, `.filter(..)` |
| `book_ids`, `book_ids = [..]` | `books.ids()`, `books.set_ids(ids)` ([associations-loading, section 49](associations-loading.md#49-association-writers)) |
| `books.reload` | run the query again |

### 2.4 `has_many … through`

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, order: Order, book: Book) -> Result<()> {
// The join model is an ordinary model, with its own columns.
LineItem::new().set(LineItem::order_id, order.id).set(LineItem::book_id, book.id).set(LineItem::quantity, 2).create().on(db).await?;
# Ok(()) }
```

> More on `through`: [associations-loading, section 40](associations-loading.md#40-through-nested-joins-grouping-over-a-join). `record.assoc(rel)` is the writer:
> `push`, `create`, `delete`, `clear`, `replace`, `set_ids` ([associations-loading, section 49](associations-loading.md#49-association-writers)).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, order: Order, book: Book, tag: Tag) -> Result<()> {
// Order → line_items → book
let books: Vec<Book> = order.related(Order::books).order(Book::title).all().on(db).await?;

// When the join model is nothing but the two keys, `push` and `delete` do the insert and delete.
book.assoc(Book::tags).push(&tag).on(db).await?;
let removed: u64 = book.assoc(Book::tags).delete(&tag).on(db).await?;
# let _ = (books, removed);
# Ok(()) }
```

`#[has_many(books: Book, through = line_items)]` on `Order` says: follow my relation
`line_items`, then the relation named `book` on `LineItem`. When the second relation
has a different name, add `source = that_name`. `through` can chain through another
`through`. Without `source`, a `has_many` looks for the singular of its own name on the
join model (`tags` reads `tag`); when the join model's relation is plural, say so:
`#[has_many(comments: Comment, through = posts, source = comments)]`. `related` reads
the whole chain in one statement, `includes(..)` sends one per link, and a record reached twice
comes back twice, as in Rails. `foreign_key` belongs on the relation `through` names;
the `through` relation refuses it. `dependent` on the `through` relation is about the join rows,
not the targets ([associations-loading, section 43](associations-loading.md#43-association-scopes-many-to-many-dependent-through-nested-through)).

### 2.5 `has_one … through`

The relation `through` names must reach at most one row: the compiler rejects a `has_many` there, where
Rails raises `HasOneThroughCantAssociateThroughCollection`. The `source` may be a `has_many`; the
first row is then the one.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model]
#[has_one(account: BillingAccount)]
#[has_one(history: AccountHistory, through = account)]
pub struct Vendor {
    pub id: Id<Vendor>,
    pub name: String,
}

#[model]
#[belongs_to(vendor: Vendor)]
#[has_one(history: AccountHistory)]
pub struct BillingAccount {
    pub id: Id<BillingAccount>,
    pub vendor_id: Id<Vendor>,
}

#[model]
#[belongs_to(billing_account: BillingAccount)]
pub struct AccountHistory {
    pub id: Id<AccountHistory>,
    pub billing_account_id: Id<BillingAccount>,
    pub credit_rating: i32,
}

pub async fn rating(vendor: &Vendor, db: &Db) -> Result<Option<i32>> {
    vendor.related(Vendor::history).select(AccountHistory::credit_rating).first().on(db).await
}
```

### 2.6 `has_and_belongs_to_many`

A relation over a join table that has no model of its own is built:
`#[has_and_belongs_to_many(courses: Course, join_table = "courses_students")]` on both
sides. `push`, `delete`, `replace` and `set_ids` on `student.assoc(Student::courses)` write the join
rows, and destroying a record deletes its own ([associations-loading, section 43](associations-loading.md#43-association-scopes-many-to-many-dependent-through-nested-through)).

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table_name = "students")]
#[has_and_belongs_to_many(courses: Course, join_table = "courses_students")]
pub struct Student { pub id: Id<Student>, pub name: String }

#[model(table_name = "courses")]
#[has_and_belongs_to_many(students: Student, join_table = "courses_students")]
pub struct Course { pub id: Id<Course>, pub title: String }

pub async fn enrol(db: &Db, ann: &Student, math: &Course) -> Result<Vec<Course>> {
    ann.assoc(Student::courses).push(math).on(db).await?;
    ann.related(Student::courses).all().on(db).await
}
```

Declare the join table as a model of its own and use `has_many … through`, as
`Book` ⇄ `Tag` does with `Tagging`, when the join row carries a column of its own:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, tag: Tag) -> Result<()> {
let books: Vec<Book> = tag.related(Tag::books).all().on(db).await?;
# let _ = books;
# Ok(()) }
```

The join table of the bookstore:

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("taggings", |t| {
            t.references("book_id", "books").on_delete(OnDelete::Cascade);
            t.references("tag_id", "tags").on_delete(OnDelete::Cascade);
            t.primary_key(["book_id", "tag_id"]);
        });
    }
}
```

A `through` join model has one advantage worth knowing: when the join table later needs a
column (a position, a timestamp, who added it), the relations and the code that uses them stay as they are.

### 2.7 What `record.assoc(Rel)` answers

`author.assoc(Author::books)` is the writer for a relation, and what it answers depends on the
kind: `HasManyOf` for a `has_many`, `HasOneOf` for a `has_one` over one link, `BelongsToOf` for a
`belongs_to`, `HabtmOf` for `has_and_belongs_to_many`, `ThroughManyOf` for a `has_many … through` and
`ThroughOneOf` for a `has_one … through`. A proxy holds no rows: `.load()` reads the collection into a
`Collection`, whose rows in memory are `as_slice()` (empty when not loaded). Beyond `push`,
`create` and `clear` there are the batch forms Rails gives its collection proxy:

- `HasManyOf::delete_many(&children).on(db)` takes the given children out and answers how many rows
  it took out (for `dependent: :delete_all` it is one `DELETE`, not a statement per child);
  `replace_with(&stored, new)` makes the collection exactly these, the `stored` rows and the `new`
  create shapes, removing the leavers and adding the rest in one transaction.
- `push_all(&targets)` on a `has_many .. through` is `post.tags.concat(a, b)`: one join row each, with its callbacks, in one transaction.
- `HabtmOf::push_all(&targets)` is `developer.projects.concat(a, b)`: one join row each, one
  statement; `delete_all_of(&targets)` unlinks every one of them.
- `HasOneOf::set_counted(&target).on(db)` replaces the target of a `has_one` that has a counter cache,
  moving the counters of the old and the new owner.

Counters on the rows themselves are one builder, `Model::counters(keys)`, from the `CounterCache` trait that
every keyed model has. `.add(column, by)` is Rails' `update_counters`, `increment_counter` and (with a negative
`by`) `decrement_counter`; `.reset(relation)` is `reset_counters`, for a has-many relation that names its column
with `counter_cache = col`, or a tuple of them. `.update()` sends it. What is added to one column twice is
added up, and a column that is also reset takes its count. The `#[lock_version]` moves by one, unless it is
itself added to: then it moves by that. On the rows of a query it is a change:
`Topic::filter(..).change().add(Topic::replies_count, 1)?.update_all()` (Rails `relation.update_counters(replies_count: 1)`).

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# #[model]
# #[has_many(replies: Reply, counter_cache = replies_count)]
# pub struct Topic { pub id: Id<Topic>, #[column(default)] pub replies_count: i32 }
# #[model]
# #[belongs_to(topic: Topic, counter_cache = replies_count)]
# pub struct Reply { pub id: Id<Reply>, pub topic_id: Option<Id<Topic>> }
# #[model]
# #[has_and_belongs_to_many(projects: Project, join_table = "dev_projects")]
# pub struct Dev { pub id: Id<Dev>, pub name: String }
# #[model]
# #[has_and_belongs_to_many(devs: Dev, join_table = "dev_projects")]
# pub struct Project { pub id: Id<Project>, pub name: String }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = &memory_db().await;
# create_table::<Topic>(db).await?;
# create_table::<Reply>(db).await?;
# create_table::<Dev>(db).await?;
# create_table::<Project>(db).await?;
# loco_orm::raw::execute("CREATE TABLE dev_projects (dev_id INTEGER NOT NULL, project_id INTEGER NOT NULL)").run().on(db).await?;
# let topic = Topic::new().create().on(db).await?;
# let dev = Dev::new().set(Dev::name, "d").create().on(db).await?;
# let a = Project::new().set(Project::name, "a").create().on(db).await?;
# let b = Project::new().set(Project::name, "b").create().on(db).await?;
# let replies = vec![Reply::new().set(Reply::topic_id, topic.id).create().on(db).await?];
// `Topic.increment_counter` / `decrement_counter` / `update_counters`:
Topic::counters([topic.id]).add(Topic::replies_count, 2).update().on(db).await?;
Topic::counters([topic.id]).add(Topic::replies_count, -1).update().on(db).await?;
// `Topic.reset_counters(id, :replies)`: set the column to the live row count.
Topic::counters([topic.id]).reset(Topic::replies).update().on(db).await?;

// `developer.projects.concat(a, b)`, then unlink both again.
let projects = dev.assoc(Dev::projects);
projects.push_all(&[a.clone(), b.clone()]).on(db).await?;
let unlinked: u64 = projects.delete_all_of(&[a, b]).on(db).await?;

// A has_many collection: take some children out, or make it exactly these.
let owned = topic.assoc(Topic::replies);
let removed: u64 = owned.delete_many(&replies).on(db).await?;
let now: Vec<Reply> = owned.replace_with(&replies, [Reply::new().set(Reply::topic_id, topic.id)]).on(db).await?;
# let _ = (unlinked, removed, now); Ok(()) }
```

`set_counted` is `set` for an owner whose has-one target keeps a counter on it: it also answers the
owner as it is held afterwards, with the in-memory counter moved up by the one the new link adds.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model]
# #[has_one(badge: Badge)]
# pub struct Member { pub id: Id<Member>, #[column(default)] pub badges_count: i32 }
# #[model]
# #[belongs_to(member: Member, counter_cache = badges_count)]
# pub struct Badge { pub id: Id<Badge>, pub member_id: Id<Member> }
# async fn demo(db: &Db, member: Member, badge: Badge) -> Result<()> {
let (stored, member): (Badge, Member) = member.assoc(Member::badge).set_counted(&badge).on(db).await?;
# let _ = (stored, member); Ok(()) }
```

When an autosaved child fails validation, its errors are filed on the owner as `replies.body` or `replies[0].body`.
`errors.nested(Topic::replies, &topic)` reads them as `NestedError`s (`ActiveRecord::Associations::NestedError`):
`base()` is the owner and `inner_error()` is the child's own failure as an `InnerError` (`attribute`, `kind`,
`message`).

## 3. Choosing a relation

### 3.1 `belongs_to` or `has_one`

The foreign key decides. The table that has the `<other>_id` column gets
`belongs_to`; the other side gets `has_one` or `has_many`. `Account` has
`supplier_id`, so `Account` belongs to `Supplier` and `Supplier` has one `Account`.

### 3.2 `through` or a plain join table

`has_and_belongs_to_many` ([section 2.6](#26-has_and_belongs_to_many)) is for join tables that will never carry a column of
their own; `through` is the form for every other join table.

### 3.3 Database constraints or `dependent`

Prefer the database: `on_delete(OnDelete::Cascade)` in the migration is atomic, runs
for every writer, and costs no round trip. Use the relation option
`dependent` ([section 8.1](#81-options)) when the schema is not yours ([section 7.3](#73-the-schema-is-yours)) or
the children have hooks to run.
`dependent = delete` loads each child and destroys it, so the child model's hooks run;
`dependent = delete_all` is one `DELETE` for all children and runs no hooks ([section 8.1](#81-options)).
`dependent = nullify` is one `UPDATE` for all children; it moves a child's `#[lock_version]`, so a copy
read before is refused as stale.

## 4. Advanced relations

### 4.1 Polymorphic relations

The attribute goes on the reference field of the model that holds it, and names the targets:
`#[polymorphic(Author, Book)] pub imageable: Imageable`. The type column and the id column are generated
from it; `Imageable` is the generated enum.

A polymorphic target whose row is gone is `Error::NotFound` for the whole `includes(Picture::imageable)` (loco-orm is strict where Rails answers `nil`); `.includes(Picture::imageable.optional())` is Rails' behaviour and the accessor then answers an `Option`.

A picture belongs to an author **or** a book. The reference is one field whose type
is an enum generated from the list of targets:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author, book: Book) -> Result<()> {
// `Imageable` is generated by #[polymorphic(Author, Book)]:
//     pub enum Imageable { Author(Id<Author>), Book(Id<Book>) }
let cover = Picture::new().set(Picture::imageable, book.id).set(Picture::name, "cover.png").create().on(db).await?;
let portrait = Picture::new().set(Picture::imageable, Imageable::Author(author.id)).set(Picture::name, "portrait.jpg").create().on(db).await?;

match cover.imageable {
    Imageable::Author(id) => println!("picture of author {id}"),
    Imageable::Book(id) => println!("picture of book {id}"),
}

// Filtering.
let of_books: i64 = Picture::filter(Picture::imageable.is_a::<Book>()).count().on(db).await?;
let of_this: Vec<Picture> = Picture::filter(Picture::imageable.eq(Imageable::Book(book.id))).all().on(db).await?;

// Loading the targets: one statement per target type.
let loaded = Picture::query().includes(Picture::imageable).all().on(db).await?;
for picture in &loaded {
    match picture.imageable() {
        ImageableRecord::Author(a) => println!("{}: {}", picture.name, a.last_name),
        ImageableRecord::Book(b) => println!("{}: {}", picture.name, b.title),
    }
}
# let _ = (portrait, of_books, of_this);
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author, book: Book) -> Result<()> {
// From the owning side it is an ordinary has_many / has_one.
let pictures = book.related(Book::pictures).all().on(db).await?;
let portrait_again = author.related(Author::picture).first().on(db).await?;
# let _ = (pictures, portrait_again);
# Ok(()) }
```

The owner says `#[has_many(pictures: Picture, as = imageable)]`. When `Picture` is in another file, import its
module as well as the struct, `use super::picture::{picture, Picture};`: `#[model]` makes the module next to the
struct, and the relation reads the column names from it. `inverse_of = ..` needs the same import.

The columns are `imageable_type` and `imageable_id`, as in Rails:

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("pictures", |t| {
            t.id();
            t.morph("imageable");          // imageable_type, imageable_id, and an index on both
            t.string("name");
        });
    }
}
```

In Rails `imageable_type` may hold any class name and is turned into a class at run
time. In Loco the set is closed: `match` is exhaustive, adding a target is a change
to the attribute that the compiler then walks you through, and an unknown stored
type is `Error::Decode`.

### 4.2 Composite primary keys

A foreign key of several columns is a tuple, in the key's order (Rails `foreign_key: [:shop_id, :invoice_number]`).
On a `belongs_to` the fields are the model's own and map onto the target's key; on a `has_many` / `has_one` they are
columns of the target and map onto this model's key. The number of fields must equal the width of the key and each
field must have the key component's type, or the model does not compile. A nullable component makes the relation
optional, and a row with any NULL component belongs to nobody.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(primary_key = (shop_id, number))]
#[has_many(lines: InvoiceLine, foreign_key = (shop_id, invoice_number))]
pub struct Invoice {
    pub shop_id: i32,
    pub number: i32,
    #[column(decimal(12, 2))]
    pub total: Decimal,
}

#[model]
#[belongs_to(invoice: Invoice, foreign_key = (shop_id, invoice_number))]
pub struct InvoiceLine {
    pub id: Id<InvoiceLine>,
    pub shop_id: i32,
    pub invoice_number: i32,
    pub description: String,
}

pub async fn lines(db: &Db) -> Result<()> {
    let invoice = Invoice::find((3, 1042)).on(db).await?;
    let lines = invoice.related(Invoice::lines).all().on(db).await?;
    let both = Invoice::query().includes(Invoice::lines).all().on(db).await?;
    let owner = InvoiceLine::query().joins(InvoiceLine::invoice).all().on(db).await?;
    let _ = (lines, both, owner);
    Ok(())
}
```

Find, preload, join, `exists` and `in_list` on key tuples all work with composite keys. A composite key is never
compared as a row value (`(a, b) IN (..)`): a join is `ON t.a = o.a AND t.b = o.b`, a preload is
`(a = ? AND b = ?) OR (..)` in chunks, so SQLite and PostgreSQL send the same text. [models-and-types, section 108](models-and-types.md#108-relations-over-a-composite-key) lists the
writers, `primary_key = (a, b)`, `touch` and `counter_cache` over a composite link.

### 4.3 Self joins

An alias names the second occurrence of the table; `join_alias` joins it along a
relation, so the key equality is written once, on the relation:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# fn main() {}
alias!(pub Manager = Employee as "managers");
# fn named() {
let named = Employee::query()
    .join_alias::<Manager, _, _>(Employee::manager)
    .select((Employee::name, Manager::col(Employee::name)));
// INNER JOIN "employees" AS "managers" ON "managers"."id" = "employees"."manager_id"
# let _ = named; }
```

A habtm or `through` join from a table read under `from_alias` names its join
table `<join_table>_<parent table>_join`, as Rails does:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "categories")]
# pub struct Category { pub id: Id<Category>, pub name: String }
# #[model(table_name = "posts")]
# #[has_and_belongs_to_many(categories: Category, join_table = "categories_posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
alias!(pub CategoriesPosts = Post as "categories_posts");
# async fn first(db: &Db) -> Result<Option<Post>> {
let post = Post::query()
    .from_alias::<CategoriesPosts>()
    .joins(Post::categories)
    .first().on(db).await?;
// INNER JOIN "categories_posts" AS "categories_posts_posts_join" ON ...
# Ok(post) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, employee: Employee) -> Result<()> {
let manager: Option<Employee> = employee.related(Employee::manager).first().on(db).await?;
let reports: Vec<Employee> = employee.related(Employee::subordinates).all().on(db).await?;

// Two levels down, in three statements.
let tree = Employee::filter(Employee::manager_id.is_null())
    .includes(Employee::subordinates.includes(Employee::subordinates))
    .all().on(db).await?;
# let _ = (manager, reports, tree);
# Ok(()) }
```

A recursive walk is a query of its own, not a relation method: `descendants_of(key, parent, root)`
is the row with key `root` and every row below it, `ancestors_of` walks up (one `WITH RECURSIVE`
statement, SQLite and PostgreSQL; [querying, section 189](querying.md#189-trees-descendants_of-and-ancestors_of)). The self-join is the explicit form below.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
alias!(pub Boss = Employee as "bosses");

# async fn run(db: &Db, employee: Employee) -> Result<()> {
// The whole chain upwards, and everything below, each in one recursive statement. Both hold the employee too.
let chain: Vec<Employee> = Query::<Employee>::ancestors_of(Employee::id, Employee::manager_id, employee.id).all().on(db).await?;
let below: i64 = Query::<Employee>::descendants_of(Employee::id, Employee::manager_id, employee.id).count().on(db).await?;

// A self-join needs an alias for the second occurrence of the table.
let named: Vec<(String, String)> = Employee::query()
    .join_as::<Boss, _, _>(Employee::manager_id.eq(Boss::col(Employee::id)))
    .select((Employee::name, Boss::col(Employee::name)))
    .all().on(db).await?;
# let _ = (chain, below, named);
# Ok(()) }
```

## 5. Single table inheritance

One table mapped to several models, chosen by the discriminator column, is built
([models-and-types, section 53](models-and-types.md#53-single-table-inheritance)). The class names Rails stores in `type` are a closed
`#[db_enum]`; each subtype is a model over the same table that names its kinds, so its every
query adds `WHERE kind IN (..)` and its create writes its own kind. A `#[sti_enum]` says what a
base row is.

One table, a discriminator column, and a closed Rust family. Rails'
`inheritance_column` is a `#[db_enum]` whose `#[stored("..")]` names are the class names. The base model
declares `sti(column = kind)` and holds every column; each subtype is its own model over the same table with
`sti(column = kind, kinds = [Kind::X])` and a non-optional `kind`. A subtype's query carries the `kind IN (..)`
condition, and `create` writes the subtype's own `kind`. `#[sti_enum]` is the closed family: what `Artwork.find` answers.

A subtype below an abstract class is its own `base_class` in Rails. `sti(column = kind, kinds = [Kind::X], within = [Artwork], base = Self)` says
so: `base_class_name()`, the type a polymorphic reference stores and the signed ids name the subtype. Of every other subtype they name the base,
so `Artwork::find_signed` finds the record of a `Painting`'s signed id.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[db_enum]
pub enum Kind {
    #[stored("Painting")]
    Painting,
    #[stored("Sculpture")]
    Sculpture,
}

#[model(table_name = "artworks", sti(column = kind))]
pub struct Artwork {
    pub id: Id<Artwork>,
    pub title: String,
    pub kind: Option<Kind>, // NULL is a base row
}

#[model(table_name = "artworks", sti(column = kind, kinds = [Kind::Painting]))]
pub struct Painting {
    pub id: Id<Painting>,
    pub title: String,
    pub kind: Kind,
}
```

## 6. Delegated types

Built as a declaration of its own ([models-and-types, section 128](models-and-types.md#128-delegated-types-typed-events-and-what-rails-reads-from-strings)):
`#[delegated_type(entryable(Message, Comment))]` on an `Entry` whose
`#[polymorphic(Message, Comment)] pub entryable` field is the polymorphic reference of [section 4.1](#41-polymorphic-relations).
It adds `entry.is_message()`, `Entry::messages()`, `entry.message_id()`,
`entry.message().on(db)` and `Entry::build_entryable(..)`; `.includes(Entry::entryable)` loads the
concrete rows.

## 7. Tips and warnings

### 7.1 Caching

Rails caches the result of `author.books` on the object and offers `reload` to
refresh it. Loco has no such cache on the record: `related(..)` is a query, and a loaded value
(`author::With<(author::books,)>`) is an immutable snapshot of what the statement returned. To see new
data, run the query again. To hold a collection on purpose, `author.assoc(Author::books).load()` answers a
`Collection`, a value with `loaded()`, `size()`, `reset()` and `reload()`.

### 7.2 Name collisions

A relation name shares the struct's namespace with column names and model verbs.
`#[has_many(filter: Filter)]` is rejected by the macro with a message naming the
collision; rename the relation (`filters`). So is a name that a record has as a
method, such as `destroy` or `valid`, where Rails raises `ArgumentError`: on a loaded
record the association would answer in place of the method. The same holds for an
attachment and a polymorphic reference.

### 7.3 The schema is yours

Declaring a relation creates nothing in the database. The migration adds the key
column, its index and, normally, the foreign key:

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.add_reference("books", "author_id", "authors").on_delete(OnDelete::Restrict);
        s.add_reference("reviews", "book_id", "books").on_delete(OnDelete::Cascade);
        s.add_reference("employees", "manager_id", "employees").null().on_delete(OnDelete::SetNull);
    }
}
```

With `Restrict`, deleting an author who still has books fails:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author) -> Result<()> {
match author.destroy().on(db).await {
    Err(Error::ForeignKeyViolation(v)) => println!("still referenced ({:?})", v.constraint),
    other => other?,
}
# Ok(()) }
```

### 7.4 Scoping what a relation returns

Rails attaches a lambda to the association (`has_many :books, -> { where(out_of_print: false) }`).
Loco puts refinements at the call site, where the reader sees them, and shares them
as scope functions:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author) -> Result<()> {
fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }

let one = author.related(Author::books).filter(in_print()).all().on(db).await?;
let many = Author::query().includes(Author::books.filter(in_print()).order(Book::title)).all().on(db).await?;
# let _ = (one, many);
# Ok(()) }
```

A refinement declared on the relation itself is the `scope` option (Rails
`has_many :books, -> { where(..).order(:title) }`): a typed function from the target's
query to a query, `#[has_many(books: Book, scope = |q| q.order(Book::title))]`
([associations-loading, section 57](associations-loading.md#57-association-scopes-limits-joins-and-the-owner)). There is no separate `order =` option.

### 7.5 Bi-directional relations

Rails needs `inverse_of` so that `author.books.first.author` is the same object as
`author`, and so that reading it sends no query. `inverse_of = other` is built: name the
relation of the target that points back, on both sides, and a row loaded through a relation
carries the row it was loaded through in the other side's slot. Reading it sends no statement.
The compiler checks that `other` goes from the target back to the source. With it, the inverse is filled
however the rows are read: by a `includes(..)` preload and by a lazy `author.related(Author::books)`, so
`book.author()` sends nothing.

A relation that names no inverse gets the one Rails finds (`automatic_inverse_of`): the target's relation
named after this model, over the same foreign key, composite keys included. As in Rails there is none when
either side is a `through` or names a `foreign_key` of one column, when the relation back has a `scope`, or
with `inverse_of = false`; and none that is a plural name (`Comment::post` needs `inverse_of = comments`).
`has_inverse(..)` and `inverse_of(..)` report the one found, a nested child counts its owner as present, and
a `Graph` counts through it. **Unlike Rails, only a written `inverse_of` fills the slot**: the slot is part of
the loaded row's type, and a macro cannot read the other model. Only an inverse that reaches one
row is filled, and it is filled with the row's own owner: when the query returns rows of another one
(`author.related(Author::books).unscope(Clause::Where)`), their owners are read with one more statement, and a row
without an owner holds none. A polymorphic inverse (`as = subject`) is filled too: a note loaded through its author reads `note.subject()` from the author, with no statement.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# use loco_orm::{has_inverse, inverse_of};
# #[model]
# #[has_many(comments: Comment, inverse_of = post)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model]
# #[belongs_to(post: Post, inverse_of = comments)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn demo(db: &Db) -> Result<()> {
let posts = Post::query().includes(Post::comments).all().on(db).await?;
for post in &posts {
    for comment in post.comments() {
        // The parent comes from memory: no `Comment::post` query.
        assert_eq!(comment.post().title, post.title);
    }
}
assert!(has_inverse(Post::comments));
assert!(inverse_of(Post::comments).is_some()); // the reflection of `Comment::post`
# Ok(()) }
```

### 7.4 Records that are not stored yet

Rails lets a new record hold a collection (`author.books << book`, `author.book_ids = [1, 2]`)
and answers reads without touching the database. Loco splits that in two, and neither sends a
statement until the save:

- **Reading a relation of a create shape.** `Author::new().set(Author::name, "David").related(Author::books)`
  is the relation the database holds for the values the shape sets: one statement when the
  link's key is set, and none when it is not (the null relation, `WHERE key IS NULL AND (1=0)`;
  `.all`, `.count`, `.pluck`, `.sum` answer `[]`, `0`, `[]`, `0`, and `.first` answers `None`).
  A `belongs_to` of a shape whose foreign key is unset is `None`, also with no statement.
- **Holding records for the save.** A [`Graph`] keeps what is attached. `.has_many(..)`,
  `.belongs_to(..)` and `.set_ids(..)` add, `.detach(..)` takes a record back, and
  `.attached(rel)`, `.targets(rel)` and `.ids(rel)` read the graph (Rails `size`, `to_a` and
  `book_ids` of a record that is not stored); `.save().on(db)` writes everything in one transaction.

```rust
# fn main() {}
# use loco_orm::{prelude::*, Graph};
# #[model]
# #[has_many(contracts: Contract)]
# pub struct Company { pub id: Id<Company>, pub name: String }
# #[model]
# #[belongs_to(company: Company)]
# pub struct Contract { pub id: Id<Contract>, pub company_id: Option<Id<Company>> }
# async fn run(db: &Db, a: Contract, b: Contract) -> Result<()> {
let graph = Graph::create(Company::new().set(Company::name, "Some Company"))
    .set_ids(Company::contracts, [a.id, b.id]);
assert_eq!(graph.ids(Company::contracts), vec![a.id, b.id]); // nothing was read
let company = graph.save().on(db).await?; // links both contracts to the new company
# let _ = company;
# Ok(()) }
```

`ids(rel)` answers the keys `set_ids` was given, in order, and `[]` when none was. There is no `loaded?` to
ask of a relation, which is a query; a `Collection` has it ([section 7.1](#71-caching)).

## 8. Reference

### 8.1 Options

| Option | On | Meaning | Rails |
|---|---|---|---|
| `foreign_key = field` | all | the key field; a tuple for composite keys; on a `has_and_belongs_to_many` the join table's column, as text | `foreign_key:` |
| `primary_key = field` | all but `has_and_belongs_to_many` | the referenced field when it is not the primary key | `primary_key:` |
| `through = relation` | `has_one`, `has_many` | go through another relation of this model | `through:` |
| `source = relation` | with `through` | the relation on the join model | `source:` |
| `source_type = Model` | with `through` | pick one target of a polymorphic `source` | `source_type:` |
| `disable_joins` | with `through` | read one statement per link | `disable_joins:` |
| `as = field` | `has_one`, `has_many` | the target's `#[polymorphic]` field | `as:` |
| `join_table = "name"`, `association_foreign_key = "col"` | `has_and_belongs_to_many` | the join table, and its column for the target | the same |
| `required`, `required = always`, `optional` | `belongs_to` (`required` also on `has_one`) | the parent must exist; the key field the macro adds is an `Option` | `required:`, `optional:` |
| `default = path` | `belongs_to` | pick the parent when the key is NULL | `default:` |
| `inverse_of = relation`, `inverse_of = false` | all | the relation that points back, or none ([section 7.5](#75-bi-directional-relations)) | `inverse_of:` |
| `dependent = delete` | all but `has_and_belongs_to_many` | destroying the owner destroys each row through its own `destroy` | `:destroy` |
| `dependent = delete_all` | the same | one `DELETE`, no hooks | `:delete_all`; `:delete` on a `has_one` or `belongs_to` |
| `dependent = nullify` | `has_one`, `has_many` | one `UPDATE .. SET NULL` | `:nullify` |
| `dependent = restrict` | `has_one`, `has_many` | refuse with a foreign-key violation | none |
| `dependent = restrict_with_error`, `restrict_with_exception` | `has_one`, `has_many` | refuse, see [below](#85-restrict_with_error-and-restrict_with_exception) | the same |
| `dependent = destroy_async` | all but `has_and_belongs_to_many` | destroy the rows in a job, see [below](#86-dependent--destroy_async) | `:destroy_async` |
| `counter_cache = field` | `belongs_to`, `has_many` | the count column on the parent: a `belongs_to` keeps it; a `has_many` names it to read it, to reset it, and to keep it when the `belongs_to` does not | `counter_cache:` |
| `touch`, `touch = field` | `belongs_to` (`touch` also on `has_one`) | bump the parent's `updated_at`, and `field`, on write | `touch:` |
| `scope = function` | all | a typed refinement of the target's query, for example a default order | scope lambda |
| `scope_with = function` | all | a scope that reads the owner ([associations-loading, section 197](associations-loading.md#197-preloading-a-scope-that-reads-the-owner)) | a lambda that takes the owner |
| `scope_on = function` | with `through` | a scope on one link ([associations-loading, section 148](associations-loading.md#148-a-scope-on-one-link-of-a-through)) | a lambda that names the link's table |
| `deprecated` | all | report each use ([associations-loading, section 66](associations-loading.md#66-deprecated-associations-scoping-blocks-and-events)) | `deprecated:` |

There are also `autosave`, `validate`, `nested` and the association callbacks `before_add` / `after_add` /
`before_remove` / `after_remove`, each also with `_in` for one that gets the database
([writes, section 51](writes.md#51-autosave-saving-a-record-with-what-it-owns), [callbacks-and-validations, section 110](callbacks-and-validations.md#110-through-in-a-graph-where-an-autosave-runs-association-callbacks)), `readonly` ([writes, section 119](writes.md#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait)), and `presence` and `size(min = n, max = m)` ([callbacks-and-validations, section 120](callbacks-and-validations.md#120-what-loco-orm-refuses-that-rails-refuses)).
Two Rails options need no counterpart: `class_name` (the type is written in the attribute) and `polymorphic` (the
`#[polymorphic]` field).

`strict_loading` is a mark on the query or the row, a call-site form on an
association, `includes(Book::reviews.strict_loading())`, and a declaration:
`#[has_many(books: Book, strict_loading)]` or `#[model(strict_loading_by_default)]`; see
[associations-loading, section 353](associations-loading.md#353-strict_loading-rows-that-refuse-a-lazy-association-query). The `n_plus_one_only` mode and
propagation into nested includes are [associations-loading, section 358](associations-loading.md#358-strict_loadingmode-n_plus_one_only-and-the-mark-reaching-nested-includes).

The association callbacks are plain functions. A hook has the type `CollectionHook<Source, Target>`
(`loco_orm::load::CollectionHook`), `fn(Owner<'_, Source>, Member<'_, Target>) -> Result<()>`;
one that returns `Err` aborts the write and the transaction around it:

```rust
# fn main() {}
# use loco_orm::prelude::*;
# use loco_orm::{Member, Owner};
fn veto_spam(_: Owner<'_, Post>, member: Member<'_, Comment>) -> Result<()> {
    match member {
        Member::New(values) if values.get(Comment::body) == Some("spam".to_owned()) => {
            Err(Error::aborted::<Post>(Op::Create))
        }
        _ => Ok(()),
    }
}
# #[model]
# #[has_many(comments: Comment, before_add = veto_spam)]
# pub struct Post { pub id: Id<Post> }
# #[model]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
```

`has_and_belongs_to_many` relations (the `loco_orm::load::Habtm` marker) take the same callbacks and
are the only relations `Graph::habtm` accepts.

There is no `extend` option: an extension is a trait implemented for the writer proxy
([connections-and-schema, section 118](connections-and-schema.md#118-reflection-is-a-value-and-an-extension-is-a-trait)).

Every option is checked by the compiler: it expands to a reference to the named
field or relation, so a typo is a compile error at the attribute.

### 8.2 Counter caches, `touch`, `dependent` — and transactions

```rust
use loco_orm::prelude::*;
# fn main() {}

#[model]
#[has_many(replies: Reply, dependent = delete)]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
    #[column(default)]
    pub replies_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(topic: Topic, counter_cache = replies_count, touch)]
pub struct Reply {
    pub id: Id<Reply>,
    pub topic_id: Id<Topic>,
    pub body: String,
}

pub async fn reply(db: &Db, topic: &Topic, body: &str) -> Result<Reply> {
    db.transaction(async |tx| {
        Reply::new().set(Reply::topic_id, topic.id).set(Reply::body, body).create().on(tx).await
    }).await
}
```

Creating a `Reply` is two statements (the insert and
`UPDATE topics SET replies_count = replies_count + 1, updated_at = …`). Rails wraps
every save in a transaction to keep them together; so does Loco, but only where the
write has more than one statement: `Reply::new()…create()` on the pool opens
one, and on a transaction it joins yours. Destroying a `Topic` destroys each reply
first, inside the same transaction. A `Connection`, which cannot begin one, is
refused at compile time. Bulk operations (`insert_all`,
`update_all`, `delete_all`) do not maintain counters, as in Rails.

### 8.3 Loaded relations

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
// A function that needs the author and the reviews says so in its signature.
fn summary(book: &book::With<(book::author, book::reviews)>) -> String {
    format!("{} by {} ({} reviews)", book.title, book.author().last_name, book.reviews().len())
}

# async fn run(db: &Db) -> Result<()> {
let books = Book::query().includes(Book::author).includes(Book::reviews).all().on(db).await?;
let lines: Vec<String> = books.iter().map(summary).collect();

// Taking ownership of the plain row.
if let Some(first) = books.into_iter().next() {
    let book: Book = first.into_model();
}
# let _ = lines;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, first: book::With<(book::author,)>) -> Result<()> {
let (book, (author, ())) = first.into_parts();   // the Book, and what was loaded, in the order loaded
# let _: (Book, Author) = (book, author);
# Ok(()) }
```

| Relation | Accessor returns |
|---|---|
| `belongs_to` with a non-null key | `&Author` |
| `belongs_to` with an `Option` key, `has_one` | `Option<&Account>` |
| `has_many` | `&[Review]` |
| nested (`Book::reviews.includes(Review::customer)`) | `&[review::With<(review::customer,)>]` |
| `#[polymorphic]` | `&ImageableRecord`; an `Option` for an optional reference or `.optional()` |

### `strict_loading`: refusing the lazy read

Rails' `strict_loading` raises when a record reads an association it did not preload. Here the
mark makes reading the rows of an explicit `related(..)` on that row return `Error::StrictLoading` and send
no statement; an association loaded with `includes(..)` reads as usual, and a query built on the association
(`.filter(..)`, `.order(..)`, ..) runs, as in Rails.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
// the whole query's rows are strict; the preloaded author is still readable
let books = Book::query().includes(Book::author).strict_loading().all().on(db).await?;
let book = &books[0];
assert!(book.is_strict_loading());
assert!(matches!(
    book.related(Book::reviews).all().on(db).await,
    Err(Error::StrictLoading { .. })
));

// one association only: the loaded authors are strict, the books are not
let books = Book::query().includes(Book::author.strict_loading()).all().on(db).await?;
assert!(!books[0].is_strict_loading());
# Ok(()) }
```

Declared on the model, every row it loads is strict; declared on one relation (Rails `has_many :books,
strict_loading: true`), the lazy read of that relation is refused and the rows a preload reads are not marked
([associations-loading, section 353](associations-loading.md#353-strict_loading-rows-that-refuse-a-lazy-association-query)). These two only declare, so they compile and are not run here:

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(strict_loading_by_default)]
#[has_many(posts: Post)]
pub struct Blog { pub id: Id<Blog>, pub name: String }

#[model]
#[belongs_to(blog: Blog)]
pub struct Post { pub id: Id<Post>, pub blog_id: Id<Blog>, pub title: String }

#[model]
#[has_many(entries: Entry, strict_loading)]
pub struct Journal { pub id: Id<Journal> }

#[model]
#[belongs_to(journal: Journal)]
pub struct Entry { pub id: Id<Entry>, pub journal_id: Id<Journal> }
```

The `n_plus_one_only` mode and propagation into nested includes are [associations-loading, section 358](associations-loading.md#358-strict_loadingmode-n_plus_one_only-and-the-mark-reaching-nested-includes).

### 8.4 Relation methods

| Method | Result |
|---|---|
| `record.related(R)` | `Query<Target>` scoped to the record |
| `query.includes(R)` | load for every row |
| `R.includes(nested)` | nested load |
| `R.filter(c)`, `R.order(o)`, `R.with_deleted()`, `R.limit_per_parent(n)` | refine what `includes` loads ([soft delete](writes.md#115-soft-delete), [the first `n` of each parent](associations-loading.md#352-limit_per_parent-the-first-n-rows-of-each-parent-in-one-preload)) |
| `R.any(c)` | a condition on the source model: some related row matches (`EXISTS`) |
| `R.exists()`, `R.missing()` | some related row exists, or none does: in `filter` Rails' `where.associated` and `where.missing`, an inner join (a source row comes back once per related row) and a left join along the chain; under `!` or `or` a subquery |
| `query.joins(R)`, `.left_joins(R)`, `.join_as::<Alias, _, _>(condition)` | join |
| `Model::query().includes(R).preload_onto(rows).on(db)` | wrap rows already in hand as loaded values, one statement per relation (Rails `Preloader`) |
| `record.assoc(R).push(&target).on(db)`, `.delete(&target).on(db)`, `.replace(&targets).on(db)`, `.set_ids(ids).on(db)` | write a collection ([section 2.7](#27-what-recordassocrel-answers)) |
| `Query::<M>::ancestors_of(key, parent, root)`, `descendants_of(..)` | recursive queries on a self-relation ([section 4.3](#43-self-joins)) |

### 8.5 `restrict_with_error` and `restrict_with_exception`

`dependent = restrict_with_error` refuses the delete and files a `base` error ("Cannot delete record because
dependent locks exist"): `destroy` returns it as `Error::Validation`, and `try_destroy` answers `Ok(false)` as
Rails' `destroy` returns false. `dependent = restrict_with_exception` is `Error::DeleteRestricted`
(label `delete_restricted`, "Cannot delete record because of dependent docks"), Rails' `DeleteRestrictionError`;
`try_destroy` does not swallow it, nor an abort by a `before_destroy` callback, which is `Error::NotDestroyed`
where Rails' `destroy` returns false. `dependent = restrict` keeps answering a foreign-key violation.

### 8.6 `dependent = destroy_async`

Rails' `dependent: :destroy_async`: destroying the owner does not destroy its children in the same transaction.
Once that transaction commits, a `DestroyJob` (the children's model, table and keys; `job.run(&db)` destroys them,
each through its own `delete`) goes to the pool's `AsyncDestroyer`. An app registers one with
`ConnectOptions::async_destroyer(Arc<dyn AsyncDestroyer>)` and puts the job on its background queue; with none, the job
runs at once, in process, after the commit (Rails with the `:inline` adapter). A rolled back owner enqueues nothing.

It is accepted where Rails accepts it:

| On | What the job destroys |
|---|---|
| `has_many`, `has_one` | the children |
| `has_many` with `through` | the records at the end, not the join rows, as Rails does; a foreign key from the join rows needs its own `dependent` or `ON DELETE` |
| `belongs_to`, `#[polymorphic(.., dependent = destroy_async)]` | the record the key names |

A `has_many` queues one job for all its children. `#[model(destroy_async_batch_size = 1000)]` on the owner splits them
into jobs of at most that many, Rails' `destroy_association_async_batch_size`. Rails can also set it for the whole app;
here each model says it.

The job looks the owner up first. When its row is still there, the job destroys nothing and fails with
`Error::OwnerNotDestroyed` (label `owner_not_destroyed`), Rails' `DestroyAssociationAsyncError`, so that the queue
can retry it. An owner that is soft-deleted keeps its row: name a function that says when it counts as destroyed,
`ensuring_owner_was = Yard::is_closed` (`fn(&Yard) -> bool`), next to `dependent = destroy_async`.
