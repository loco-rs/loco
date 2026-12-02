# Associations

Maps to the Rails guide *Active Record Associations*. Contract: `../../SPEC.md` §5,
§6.6. Examples use the bookstore models of `basics.md` §3.

## 1. Overview

A relation is declared once, as an attribute on the model struct, and becomes a
typed constant (`Author::books`). It is used in four ways:

| Use | Form | SQL |
|---|---|---|
| query one record's related rows | `author.related(Author::books)` | `SELECT … WHERE author_id = ?` |
| load it for many records | `.with(Author::books)` | one extra statement |
| filter by it | `Author::books.any(cond)`, `.exists()`, `.none()` | `EXISTS (…)` |
| join it | `.join(Author::books)`, `.left_join(..)` | `JOIN … ON …` |

What Rails does and Loco does not: a relation is never a field or a method that
loads on first touch. `author.books` in Rails may or may not hit the database;
in Loco every database call ends in `.await` with an executor.

Without relations, deleting an author and their books means writing the key
equality by hand each time:

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author) -> Result<()> {
db.transaction(async |tx| {
    Book::filter(Book::author_id.eq(author.id)).delete_all(tx).await?;
    author.delete(tx).await?;
    Ok(())
}).await?;
# Ok(()) }
```

With them the key lives in one place — and usually the database does the cascade
(§7.3).

## 2. Types of relations

### 2.1 `belongs_to`

The model holds the foreign key.

```rust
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
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, book: Book) -> Result<()> {
let author: Author = book.related(Book::author).one(db).await?;
// or simply, since the key is a typed id:
let author: Author = Author::find(book.author_id, db).await?;
# let _ = author;
# Ok(()) }
```

The relation is required when the key field is `Id<Author>` and optional when it is
`Option<Id<Author>>`; there is no separate `optional: true`. Migration:

> Not yet implemented — planned (deferred: migrations).
```rust,ignore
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

Assigning the parent is setting the key: `essay.change().author_id(other.id).update(db)`.
Rails `build_author` / `create_author` are `Author::new()…create(db)` followed by
that.

### 2.2 `has_one`

The other model holds the key; at most one row. Put a unique index on the key.

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, supplier: Supplier) -> Result<()> {
let account: Option<Account> = supplier.related(Supplier::account).first(db).await?;

let account = Account::new()
    .supplier_id(supplier.id)
    .account_number("ACC-1001")
    .create(db).await?;
# let _ = account;
# Ok(()) }
```

### 2.3 `has_many`

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author, supplier: Supplier) -> Result<()> {
// `related` gives a Query<Book>; everything from the querying chapter applies.
let recent: Vec<Book> = author.related(Author::books)
    .filter(Book::year_published.ge(2020))
    .order_by(Book::created_at.desc())
    .all(db).await?;
let n: i64 = author.related(Author::books).count(db).await?;
let any: bool = author.related(Author::books).exists(db).await?;
let ids: Vec<Id<Book>> = author.related(Author::books).ids(db).await?;

// Creating a child is an ordinary create with the key set.
let book = Book::new()
    .author_id(author.id)
    .supplier_id(supplier.id)
    .title("A New Book")
    .year_published(2026)
    .isbn("978-0000000001")
    .price(Decimal::new(1999, 2))
    .create(db).await?;

// Removing children.
let removed: u64 = author.related(Author::books).filter(Book::out_of_print.eq(true)).delete_all(db).await?;
# let _ = (recent, n, any, ids, book, removed);
# Ok(()) }
```

| Rails collection method | Loco |
|---|---|
| `author.books` | `author.related(Author::books).all(db)` |
| `author.books << book`, `books.create`, `books.build` | `Book::new().author_id(author.id)…create(db)` |
| `books.delete(book)`, `books.destroy(book)` | `book.delete(db)` or `book.change().author_id(..)` |
| `books.clear`, `books.destroy_all` | `author.related(Author::books).delete_all(db)` |
| `books.empty?`, `books.exists?`, `books.size` | `.exists(db)`, `.count(db)` |
| `books.find(id)`, `books.where(..)` | `.find(id, db)`, `.filter(..)` |
| `book_ids`, `book_ids = [..]` | `.ids(db)`; assignment is not provided (it is a hidden diff) |
| `books.reload` | run the query again |

### 2.4 `has_many … through`

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, order: Order, book: Book) -> Result<()> {
// The join model is an ordinary model, with its own columns.
LineItem::new().order_id(order.id).book_id(book.id).quantity(2).create(db).await?;
# Ok(()) }
```

> Not yet implemented — planned (deferred: relation-through).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, order: Order, book: Book, tag: Tag) -> Result<()> {
// Order → line_items → book
let books: Vec<Book> = order.related(Order::books).order_by(Book::title).all(db).await?;

// When the join model is nothing but the two keys, attach and detach do the insert and delete.
let newly_attached: bool = book.attach(Book::tags, tag.id, db).await?;
let was_attached: bool = book.detach(Book::tags, tag.id, db).await?;
# let _ = (books, newly_attached, was_attached);
# Ok(()) }
```

`#[has_many(books: Book, through = line_items)]` on `Order` says: follow my relation
`line_items`, then the relation named `book` on `LineItem`. When the second relation
has a different name, add `source = that_name`. `through` can chain through another
`through`.

### 2.5 `has_one … through`

> Not yet implemented — planned (deferred: relation-through).
```rust,ignore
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
    vendor.related(Vendor::history).select(AccountHistory::credit_rating).first(db).await
}
```

### 2.6 `has_and_belongs_to_many`

Not provided. Declare the join table as a model (two lines longer) and use
`has_many … through`, as `Book` ⇄ `Tag` does with `Tagging`:

> Not yet implemented — planned (deferred: relation-through).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, tag: Tag) -> Result<()> {
let books: Vec<Book> = tag.related(Tag::books).all(db).await?;
# let _ = books;
# Ok(()) }
```

The join table of the bookstore:

> Not yet implemented — planned (deferred: migrations).
```rust,ignore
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

Why: every HABTM join table eventually needs a column (a position, a timestamp, who
added it), and Rails then requires a migration from HABTM to `through`. Loco starts
with the form that survives.

## 3. Choosing a relation

### 3.1 `belongs_to` or `has_one`

The foreign key decides. The table that has the `<other>_id` column gets
`belongs_to`; the other side gets `has_one` or `has_many`. `Account` has
`supplier_id`, so `Account` belongs to `Supplier` and `Supplier` has one `Account`.

### 3.2 `through` or a plain join table

Always `through` (§2.6).

### 3.3 Database constraints or `dependent`

Prefer the database: `on_delete(OnDelete::Cascade)` in the migration is atomic, runs
for every writer, and costs no round trip. Use the relation option
`dependent = delete | nullify | restrict` only when the child model's hooks must run
or the schema is not yours (§7.3).

## 4. Advanced relations

### 4.1 Polymorphic relations

A picture belongs to an author **or** a book. The reference is one field whose type
is an enum generated from the list of targets:

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author, book: Book) -> Result<()> {
// `Imageable` is generated by #[morph_to(Author, Book)]:
//     pub enum Imageable { Author(Id<Author>), Book(Id<Book>) }
let cover = Picture::new().imageable(book.id).name("cover.png").create(db).await?;
let portrait = Picture::new().imageable(Imageable::Author(author.id)).name("portrait.jpg").create(db).await?;

match cover.imageable {
    Imageable::Author(id) => println!("picture of author {id}"),
    Imageable::Book(id) => println!("picture of book {id}"),
}

// Filtering.
let of_books: i64 = Picture::filter(Picture::imageable.is_a::<Book>()).count(db).await?;
let of_this: Vec<Picture> = Picture::filter(Picture::imageable.eq(Imageable::Book(book.id))).all(db).await?;

// Loading the targets: one statement per target type.
let loaded = Picture::query().with(Picture::imageable).all(db).await?;
for picture in &loaded {
    match picture.imageable() {
        ImageableRecord::Author(a) => println!("{}: {}", picture.name, a.last_name),
        ImageableRecord::Book(b) => println!("{}: {}", picture.name, b.title),
    }
}
# let _ = (portrait, of_books, of_this);
# Ok(()) }
```

> Not yet implemented — planned (deferred: relation-as).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author, book: Book) -> Result<()> {
// From the owning side it is an ordinary has_many / has_one.
let pictures: Vec<Picture> = book.related(Book::pictures).all(db).await?;
let portrait_again: Option<Picture> = author.related(Author::picture).first(db).await?;
# let _ = (pictures, portrait_again);
# Ok(()) }
```

The columns are `imageable_type` and `imageable_id`, as in Rails:

> Not yet implemented — planned (deferred: migrations).
```rust,ignore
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

> Not yet implemented — planned (deferred: composite-keys).
```rust,ignore
use loco_orm::prelude::*;

#[model(key = (shop_id, number))]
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
    let invoice = Invoice::find((3, 1042), db).await?;
    let lines = invoice.related(Invoice::lines).all(db).await?;
    let both = Invoice::query().with(Invoice::lines).all(db).await?;
    let _ = (lines, both);
    Ok(())
}
```

Find, preload, join and `in_list` on key tuples all work with composite keys; SQL
row values are used where the dialect has them.

### 4.3 Self joins

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, employee: Employee) -> Result<()> {
let manager: Option<Employee> = employee.related(Employee::manager).first(db).await?;
let reports: Vec<Employee> = employee.related(Employee::subordinates).all(db).await?;

// Two levels down, in three statements.
let tree = Employee::filter(Employee::manager_id.is_null())
    .with(Employee::subordinates.with(Employee::subordinates))
    .all(db).await?;
# let _ = (manager, reports, tree);
# Ok(()) }
```

> Not yet implemented — planned (deferred: recursive-relations, join-aliases).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
alias!(pub Boss = Employee);

# async fn run(db: &Db, employee: Employee) -> Result<()> {
// The whole chain upwards, and everything below, each in one recursive statement.
let chain: Vec<(Employee, u32)> = Employee::manager.ancestors(employee.id).all(db).await?;
let below: i64 = Employee::subordinates.descendants(employee.id).count(db).await?;

// A self-join needs an alias for the second occurrence of the table.
let named: Vec<(String, String)> = Employee::query()
    .join_as::<Boss, _>(Employee::manager)
    .select((Employee::name, Boss::col(Employee::name)))
    .all(db).await?;
# let _ = (chain, below, named);
# Ok(()) }
```

## 5. Single table inheritance

Not provided. Rust has no class inheritance to map it onto. The same table shape —
one table, a discriminator column — is a model with an enum column and a `match`:

```rust
use loco_orm::prelude::*;

#[db_enum(text)]
pub enum VehicleKind { Car, Motorcycle, Bicycle }

#[model]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub kind: VehicleKind,
    pub color: String,
    pub price: i32,
}

impl Vehicle {
    pub fn cars() -> Cond<Vehicle> {
        Vehicle::kind.eq(VehicleKind::Car)
    }
    pub fn wheels(&self) -> u8 {
        match self.kind {
            VehicleKind::Car => 4,
            VehicleKind::Motorcycle | VehicleKind::Bicycle => 2,
        }
    }
}
```

## 6. Delegated types

Not provided as a feature; it is the polymorphic reference of §4.1 pointed the other
way. An `Entry` with `#[morph_to(Message, Comment)] pub entryable: Entryable` is the
Rails `delegated_type :entryable`, and `.with(Entry::entryable)` loads the concrete
rows.

## 7. Tips and warnings

### 7.1 Caching

Rails caches the result of `author.books` on the object and offers `reload` to
refresh it. Loco has no such cache: `related(..)` is a query, and a loaded value
(`LoadedAuthor`) is an immutable snapshot of what the statement returned. To see new
data, run the query again.

### 7.2 Name collisions

A relation name shares the struct's namespace with column names and model verbs.
`#[has_many(filter: Filter)]` is rejected by the macro with a message naming the
collision; rename the relation (`filters`).

### 7.3 The schema is yours

Declaring a relation creates nothing in the database. The migration adds the key
column, its index and, normally, the foreign key:

> Not yet implemented — planned (deferred: migrations).
```rust,ignore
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
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author) -> Result<()> {
match author.delete(db).await {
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
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, author: Author) -> Result<()> {
fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }

let one = author.related(Author::books).filter(in_print()).all(db).await?;
let many = Author::query().with(Author::books.filter(in_print()).order_by(Book::title)).all(db).await?;
# let _ = (one, many);
# Ok(()) }
```

The only refinement that can be declared on the relation is a default order:
`#[has_many(books: Book, order_by = Book::title)]`.

### 7.5 Bi-directional relations

Rails needs `inverse_of` so that `author.books.first.author` is the same object as
`author`. Loco has no object identity to preserve — rows are values — so `inverse`
matters only for nested preloads that would load the parent again:
`.with(Author::books.with(Book::author))` reuses the authors already loaded when
`Book::author` is declared as the inverse (it is inferred when the names follow the
conventions).

## 8. Reference

### 8.1 Options

> Not yet implemented — planned (deferred: relation-options). Only `foreign_key` is accepted today.

| Option | On | Meaning | Rails |
|---|---|---|---|
| `foreign_key = field` | all | the key field; a tuple for composite keys | `foreign_key:` |
| `primary_key = field` | all | the referenced field when it is not the primary key | `primary_key:` |
| `through = relation` | `has_one`, `has_many` | go through another relation of this model | `through:` |
| `source = relation` | with `through` | the relation on the join model | `source:` |
| `source_type = Model` | with `through` | pick one target of a polymorphic `source` | `source_type:` |
| `as = field` | `has_one`, `has_many` | the target's `#[morph_to]` field | `as:` |
| `dependent = delete \| nullify \| restrict` | `has_one`, `has_many` | what `delete` does to the children | `dependent:` |
| `counter_cache = field` | `belongs_to` | keep a count on the parent | `counter_cache:` |
| `touch` | `belongs_to` | bump the parent's `updated_at` on write | `touch:` |
| `order_by = expr` | `has_many` | default order of the related rows | scope lambda |
| `inverse = relation` | all | the opposite relation | `inverse_of:` |

Not provided: `class_name` (the type is written in the attribute), `optional`
(`Option<Id<_>>`), `autosave`, `validate`, `strict_loading`, `polymorphic` (the
`#[morph_to]` field), `readonly`, `extend` and association callbacks
(`before_add`, …): write the logic in the function that performs the write.

Every option is checked by the compiler: it expands to a reference to the named
field or relation, so a typo is an "no associated item" error at the attribute.

### 8.2 Counter caches, `touch`, `dependent` — and transactions

> Not yet implemented — planned (deferred: relation-options).
```rust,ignore
use loco_orm::prelude::*;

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
        Reply::new().topic_id(topic.id).body(body).create(tx).await
    }).await
}
```

Creating a `Reply` is now two statements (the insert and
`UPDATE topics SET replies_count = replies_count + 1, updated_at = …`). Rails wraps
every save in a transaction to keep them together. Loco does not open transactions
behind your back; instead `Reply::new()…create(db)` with the pool **does not
compile** — models with a counter cache, `touch` or `dependent` accept only a
transaction or savepoint, and the error says so. Bulk operations (`insert_many`,
`update_all`, `delete_all`) do not maintain counters, as in Rails.

### 8.3 Loaded relations

```rust
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
// A function that needs the author and the reviews says so in its signature.
fn summary(book: &book::With<(book::author, book::reviews)>) -> String {
    format!("{} by {} ({} reviews)", book.title, book.author().last_name, book.reviews().len())
}

# async fn run(db: &Db) -> Result<()> {
let books = Book::query().with(Book::author).with(Book::reviews).all(db).await?;
let lines: Vec<String> = books.iter().map(summary).collect();

// Taking ownership of the plain row.
if let Some(first) = books.into_iter().next() {
    let book: Book = first.into_model();
}
# let _ = lines;
# Ok(()) }
```

> Not yet implemented — planned (deferred: loaded-into-parts).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::{*, Order}};
# async fn run(db: &Db, first: Loaded<Book>) -> Result<()> {
let (book, related) = first.into_parts();     // the Book, and a tuple of what was loaded
# Ok(()) }
```

| Relation | Accessor returns |
|---|---|
| `belongs_to` with a non-null key | `&Author` |
| `belongs_to` with an `Option` key, `has_one` | `Option<&Account>` |
| `has_many` | `&[Review]` |
| nested (`Book::reviews.with(Review::customer)`) | `&[LoadedReview<…>]` |
| `with_count(Book::reviews)` (planned, deferred: eager-load-options) | `reviews_count() -> i64` |
| `#[morph_to]` | `&ImageableRecord` |

### 8.4 Relation methods

| Method | Result |
|---|---|
| `record.related(R)` | `Query<Target>` scoped to the record |
| `query.with(R)` / `.with_count(R)` (planned, deferred: eager-load-options) | load / count for every row |
| `R.with(nested)` | nested load |
| `R.filter(c)`, `R.order_by(o)`, `R.limit_per_parent(n)` (planned, deferred: eager-load-options), `R.with_deleted()` (planned, deferred: soft-delete) | refine what `with` loads |
| `R.any(c)`, `R.exists()`, `R.none()` | a condition on the source model |
| `query.join(R)`, `.left_join(R)`, `.join_as::<Alias, _>(R)` (planned, deferred: join-aliases) | join |
| `R.load_for(&rows, db)`, `R.count_for(&rows, db)` (planned, deferred: preload-helpers) | load for rows already in hand |
| `Model::preload(rows, R, db)` (planned, deferred: preload-helpers) | wrap rows already in hand as loaded values |
| `record.attach(R, key, db)`, `record.detach(R, key, db)` (planned, deferred: relation-through) | `through` over a pure join model |
| `R.ancestors(key)`, `R.descendants(key)` (planned, deferred: recursive-relations) | recursive queries on a self-relation |
