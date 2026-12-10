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
| filter by it | `Author::books.any(cond)`, `.exists()`, `.missing()` | `EXISTS (…)` |
| join it | `.join(Author::books)`, `.left_join(..)` | `JOIN … ON …` |

What Rails does and Loco does not: a relation is never a field or a method that
loads on first touch. `author.books` in Rails may or may not hit the database;
in Loco every database call ends in `.await` with an executor.

Without relations, deleting an author and their books means writing the key
equality by hand each time:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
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
let author: Author = book.related(Book::author).one(db).await?;
// or simply, since the key is a typed id:
let author: Author = Author::find(book.author_id, db).await?;
# let _ = author;
# Ok(()) }
```

The relation is required when the key field is `Id<Author>` and optional when it is
`Option<Id<Author>>`; there is no separate `optional: true`. A nullable key can still demand
a parent that exists, as Rails' `belongs_to` does by default: `required` adds "Author must exist" to a
save whose key is `NULL` or names no row. The parent is looked up by one `SELECT` when the key is new
or changed, and not when it did not move; `required = always` looks every time
(`belongs_to_required_validates_foreign_key`). A composite foreign key works the same way. A polymorphic reference takes the same option, `#[morph_to(Post, Page, required)]`: the lookup goes to the table the type column names, and a change of the type column re-checks too.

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

`default = path` (Rails `belongs_to :x, default: -> { .. }`) names an async fn that picks the parent when the key is NULL, before validation (see querying §154).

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

Assigning the parent is setting the key: `essay.change().author_id(other.id).update(db)`.
Rails `build_author` / `create_author` are `Author::new()…create(db)` followed by
that.

### 2.2 `has_one`

The other model holds the key; at most one row. Put a unique index on the key.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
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
# use loco_orm::{prelude::*, guide::bookstore::*};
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
| `book_ids`, `book_ids = [..]` | `.ids(db)`; assignment is planned (deferred: association-collection-writes), today `update_all` / `delete_all` on the related query |
| `books.reload` | run the query again |

### 2.4 `has_many … through`

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, order: Order, book: Book) -> Result<()> {
// The join model is an ordinary model, with its own columns.
LineItem::new().order_id(order.id).book_id(book.id).quantity(2).create(db).await?;
# Ok(()) }
```

> `through` is built (D95; a compiled example is querying.md §40). The habtm writers are
> built too: `record.assoc(rel)` gives `push`, `delete`, `replace`, `set_ids` (querying.md §63).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, order: Order, book: Book, tag: Tag) -> Result<()> {
// Order → line_items → book
let books: Vec<Book> = order.related(Order::books).order_by(Book::title).all(db).await?;

// When the join model is nothing but the two keys, `push` and `delete` do the insert and delete.
book.assoc(Book::tags).push(&tag, db).await?;
let removed: u64 = book.assoc(Book::tags).delete(&tag, db).await?;
# let _ = (books, removed);
# Ok(()) }
```

`#[has_many(books: Book, through = line_items)]` on `Order` says: follow my relation
`line_items`, then the relation named `book` on `LineItem`. When the second relation
has a different name, add `source = that_name`. `through` can chain through another
`through`. Without `source`, a `has_many` looks for the singular of its own name on the
join model (`tags` reads `tag`); when the join model's relation is plural, say so:
`#[has_many(comments: Comment, through = posts, source = comments)]`. One statement
loads the whole chain, and a record reached twice comes back twice, as in Rails.
`dependent` and `foreign_key` belong on the relation `through` names, not on the
`through` relation.

### 2.5 `has_one … through`

`has_one … through` is built (D95): both links must reach at most one row, and the
compiler rejects a `has_many` link.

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

Not yet implemented — planned (deferred: habtm): a relation over a join table that
has no model of its own.

Today's workaround: declare the join table as a model (two lines longer) and use
`has_many … through`, as `Book` ⇄ `Tag` does with `Tagging`:

> Not yet implemented — planned (deferred: relation-through).
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, tag: Tag) -> Result<()> {
let books: Vec<Book> = tag.related(Tag::books).all(db).await?;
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

The workaround has one advantage worth knowing: when the join table later needs a
column (a position, a timestamp, who added it), nothing has to be migrated.

### 2.7 What `record.assoc(Rel)` answers

`author.assoc(Author::books)` is the writer for a relation, and what it answers depends on the
kind: `HasManyOf` for a `has_many`, `HasOneOf` for a `has_one` over one link, `BelongsToOf` for a
`belongs_to`, `HabtmOf` for `has_and_belongs_to_many` and `ThroughOneOf` for a `has_one … through`
over one plain link. The rows in memory are `as_slice()` (empty when not loaded). Beyond `push`,
`create` and `clear`, each has the batch forms Rails gives its collection proxy:

- `HasManyOf::delete_many(&children, db)` takes the given children out and answers how many rows
  it removed (for `dependent: :delete_all` it is one `DELETE`, not a statement per child);
  `replace_with(children, db)` makes the collection exactly these, removing the leavers and adding
  the new ones in one transaction.
- `HabtmOf::push_all(&targets, db)` is `developer.projects.concat(a, b)`: one join row each, one
  statement; `delete_all_of(&targets, db)` unlinks every one of them.
- `HasOneOf::set_counted(&target, db)` replaces the target of a `has_one` that has a counter cache,
  moving the counters of the old and the new owner.

Counters on the rows themselves (`update_counters`, `increment_counter`, `decrement_counter`,
`reset_counters`) belong to the `CounterCache` trait, which every keyed model has, and
`reset_counters` takes a `CounterReset`: a has-many relation that names its column with
`counter_cache = col`, or a tuple of them.

A child that fails validation is reported to its owner as a `NestedError`
(`ActiveRecord::Associations::NestedError`): `base()` is the owner and `inner_error()` is the
child's own failure as an `InnerError` (`attribute`, `kind`, `message`).

## 3. Choosing a relation

### 3.1 `belongs_to` or `has_one`

The foreign key decides. The table that has the `<other>_id` column gets
`belongs_to`; the other side gets `has_one` or `has_many`. `Account` has
`supplier_id`, so `Account` belongs to `Supplier` and `Supplier` has one `Account`.

### 3.2 `through` or a plain join table

`through` is the form available today. `has_and_belongs_to_many` is planned
(deferred: habtm, §2.6) for join tables that will never carry a column of their own.

### 3.3 Database constraints or `dependent`

Prefer the database: `on_delete(OnDelete::Cascade)` in the migration is atomic, runs
for every writer, and costs no round trip. Use the relation option
`dependent = delete | nullify | restrict` only when the schema is not yours (§7.3).
`dependent = delete` is one `DELETE` for all children and does not run the child
model's hooks; a variant that loads each child and runs them is planned (deferred:
dependent-child-hooks).

## 4. Advanced relations

### 4.1 Polymorphic relations

A picture belongs to an author **or** a book. The reference is one field whose type
is an enum generated from the list of targets:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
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
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author, book: Book) -> Result<()> {
// From the owning side it is an ordinary has_many / has_one.
let pictures: Vec<Picture> = book.related(Book::pictures).all(db).await?;
let portrait_again: Option<Picture> = author.related(Author::picture).first(db).await?;
# let _ = (pictures, portrait_again);
# Ok(()) }
```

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

An alias names the second occurrence of the table; `join_alias` joins it along a
relation, so the key equality is written once, on the relation (D95):

```rust,ignore
alias!(pub Manager = Employee as "managers");
let named = Employee::query()
    .join_alias::<Manager, _, _>(Employee::manager)
    .select((Employee::name, Manager::col(Employee::name)));
// INNER JOIN "employees" AS "managers" ON "managers"."id" = "employees"."manager_id"
```

A habtm or `through` join from a table read under `from_alias` names its join
table `<join_table>_<parent>_join`, as Rails does (D582):

```rust,ignore
alias!(pub CategoriesPosts = Post as "categories_posts");
let post = Post::query()
    .from_alias::<CategoriesPosts>()
    .join(Post::categories)
    .first(db).await?;
// INNER JOIN "categories_posts" "categories_posts_categories_posts_join" ON ...
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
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

> Not yet implemented — planned (deferred: recursive-relations). The self-join at
> the end is built in its explicit form, shown here; see querying.md §31.
```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::*};
alias!(pub Boss = Employee as "bosses");

# async fn run(db: &Db, employee: Employee) -> Result<()> {
// The whole chain upwards, and everything below, each in one recursive statement.
let chain: Vec<(Employee, u32)> = Employee::manager.ancestors(employee.id).all(db).await?;
let below: i64 = Employee::subordinates.descendants(employee.id).count(db).await?;

// A self-join needs an alias for the second occurrence of the table.
let named: Vec<(String, String)> = Employee::query()
    .join_as::<Boss, _, _>(Employee::manager_id.eq(Boss::col(Employee::id)))
    .select((Employee::name, Boss::col(Employee::name)))
    .all(db).await?;
# let _ = (chain, below, named);
# Ok(()) }
```

## 5. Single table inheritance

One table, a discriminator column, and a closed Rust family (D116; corpus app `museum`, D1043). Rails'
`inheritance_column` is a `#[db_enum]` whose `#[stored("..")]` names are the class names. The base model
declares `sti(column = kind)` and holds every column; each subtype is its own model over the same table with
`sti(column = kind, kinds = [Kind::X])` and a non-optional `kind`. A subtype's query carries the `kind IN (..)`
condition, and `create` writes the subtype's own `kind`. `#[sti_enum]` is the closed family: what `Artwork.find` answers.

```rust,no_run
# fn main() {}
use loco_orm::prelude::*;

#[db_enum]
pub enum Kind {
    #[stored("Painting")]
    Painting,
    #[stored("Sculpture")]
    Sculpture,
}

#[model(table = "artworks", sti(column = kind))]
pub struct Artwork {
    pub id: Id<Artwork>,
    pub title: String,
    pub kind: Option<Kind>, // NULL is a base row
}

#[model(table = "artworks", sti(column = kind, kinds = [Kind::Painting]))]
pub struct Painting {
    pub id: Id<Painting>,
    pub title: String,
    pub kind: Kind,
}

#[model(table = "artworks", sti(column = kind, kinds = [Kind::Sculpture]))]
pub struct Sculpture {
    pub id: Id<Sculpture>,
    pub title: String,
    pub kind: Kind,
}

#[sti_enum(base = Artwork, kind = Kind, column = kind)]
pub enum AnyArtwork {
    #[base]
    Artwork(Artwork),
    Painting(Painting),
    Sculpture(Sculpture),
}

# async fn demo(db: &Db) -> Result<()> {
let made = Sculpture::new().title("Kinetic").create(db).await?; // kind = Sculpture
let paintings = Painting::query().count(db).await?; // WHERE kind = 'Painting'
let all = AnyArtwork::all(Artwork::query().order_by(Artwork::id.asc()), db).await?;
let one = AnyArtwork::find(Id::<Artwork>::new(made.id.into_inner()), db).await?;
let first = Artwork::find(1, db).await?;
let same_attrs: Sculpture = first.becomes()?; // Rails `becomes`: attributes kept, kind kept
let rewritten: Sculpture = first.becomes_as()?; // Rails `becomes!`: kind set to Sculpture
# let _ = (paintings, all, one, same_attrs, rewritten); Ok(()) }
```

`Sculpture::find(id, db)` of a painting's id is `RecordNotFound`. A subtype declares its own associations and
`#[lock_version]`; a family variant is matched exhaustively.

## 6. Delegated types

Not yet implemented — planned (deferred: delegated-type) as a declaration of its
own. Today's workaround is the polymorphic reference of §4.1 pointed the other way:
an `Entry` with `#[morph_to(Message, Comment)] pub entryable: Entryable` is the
Rails `delegated_type :entryable`, and `.with(Entry::entryable)` loads the concrete
rows.

## 7. Tips and warnings

### 7.1 Caching

Rails caches the result of `author.books` on the object and offers `reload` to
refresh it. Loco has no such cache: `related(..)` is a query, and a loaded value
(`author::With<(author::books,)>`) is an immutable snapshot of what the statement returned. To see new
data, run the query again.

### 7.2 Name collisions

A relation name shares the struct's namespace with column names and model verbs.
`#[has_many(filter: Filter)]` is rejected by the macro with a message naming the
collision; rename the relation (`filters`).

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
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, author: Author) -> Result<()> {
fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }

let one = author.related(Author::books).filter(in_print()).all(db).await?;
let many = Author::query().with(Author::books.filter(in_print()).order_by(Book::title)).all(db).await?;
# let _ = (one, many);
# Ok(()) }
```

Declaring a refinement on the relation itself is planned: a default order,
`#[has_many(books: Book, order_by = Book::title)]` (planned, deferred:
relation-options), and a condition (planned, deferred: association-scope).

### 7.5 Bi-directional relations

Rails needs `inverse_of` so that `author.books.first.author` is the same object as
`author`, and so that reading it sends no query. Loco has neither a shared in-memory
parent nor a lazy read, so there is no `inverse_of` option (D95): the attribute is a
compile error that says so. `.with(Author::books.with(Book::author))` loads the
authors again in one statement and returns equal values.

### 7.4 Records that are not stored yet

Rails lets a new record hold a collection (`author.books << book`, `author.book_ids = [1, 2]`)
and answers reads without touching the database. Loco splits that in two, and neither sends a
statement until the save:

- **Reading a relation of a create shape.** `Author::new().name("David").related(Author::books)`
  is the relation the database holds for the values the shape sets: one statement when the
  link's key is set, and none when it is not (the null relation, `WHERE key IS NULL AND (1=0)`;
  `.all`, `.count`, `.pluck`, `.sum` answer `[]`, `0`, `[]`, `0`, and `.first` answers `None`).
  A `belongs_to` of a shape whose foreign key is unset is `None`, also with no statement.
- **Holding records for the save.** A [`Graph`] keeps what is attached. `.has_many(..)`,
  `.belongs_to(..)` and `.set_ids(..)` add, `.detach(..)` takes a record back, and
  `.attached(rel)`, `.targets(rel)` and `.ids(rel)` read the graph (Rails `size`, `to_a` and
  `book_ids` of a record that is not stored); `.save(db)` writes everything in one transaction.

```rust,ignore
let graph = Graph::create(Company::new().name("Some Company"))
    .set_ids(Company::contracts, [a.id, b.id]);
assert_eq!(graph.ids(Company::contracts), vec![a.id, b.id]); // nothing was read
let company = graph.save(db).await?; // links both contracts to the new company
```

`ids(rel)` answers the keys `set_ids` was given, in order, and `[]` when none was. Rails' `loaded?`
has no counterpart: a relation is a query, not a cached collection (§7.1).

## 8. Reference

### 8.1 Options

| Option | On | Meaning | Rails |
|---|---|---|---|
| `foreign_key = field` | all | the key field; a tuple for composite keys | `foreign_key:` |
| `primary_key = field` | all | the referenced field when it is not the primary key | `primary_key:` |
| `through = relation` | `has_one`, `has_many` | go through another relation of this model | `through:` |
| `source = relation` | with `through` | the relation on the join model | `source:` |
| `source_type = Model` | with `through` | pick one target of a polymorphic `source` | `source_type:` |
| `as = field` | `has_one`, `has_many` | the target's `#[morph_to]` field | `as:` |
| `dependent = delete \| delete_all \| nullify \| restrict` | `has_one`, `has_many` | what `delete` does to the children: each destroyed, one `DELETE`, one `UPDATE .. SET NULL`, or refuse | `dependent:` (`:destroy`, `:delete_all`, `:nullify`, `:restrict_with_error`) |
| `counter_cache = field` | `belongs_to` | keep a count on the parent | `counter_cache:` |
| `touch` | `belongs_to` | bump the parent's `updated_at` on write | `touch:` |
| `order_by = expr` | `has_many` | default order of the related rows | scope lambda |

Of these, `primary_key` and `order_by` are not built yet (deferred: relation-options).
Already covered by the type system, so there is no option: `class_name` (the type is
written in the attribute), `optional` (`Option<Id<_>>`) and `polymorphic` (the
`#[morph_to]` field).

Not yet implemented — planned: `autosave` and `validate` (deferred: autosave),
`strict_loading` (deferred: strict-loading), `readonly` (deferred:
readonly-records), `extend` (deferred: relation-extending) and association callbacks
such as `before_add` (deferred: association-collection-writes). Today's workaround
for all of them: write the logic in the function that performs the write, inside one
`db.transaction(..)`.

Every option is checked by the compiler: it expands to a reference to the named
field or relation, so a typo is an "no associated item" error at the attribute.

### 8.2 Counter caches, `touch`, `dependent` — and transactions

These options are built (D95; `tests/a1_features.rs`).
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
every save in a transaction to keep them together; so does Loco, but only where the
write has more than one statement (D87): `Reply::new()…create(db)` on the pool opens
one, and on a transaction it joins yours. Deleting a `Topic` destroys each reply
first, inside the same transaction. A `Connection`, which cannot begin one, is
refused at compile time. Bulk operations (`insert_many`,
`update_all`, `delete_all`) do not maintain counters, as in Rails.

### 8.3 Loaded relations

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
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
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, first: book::With<(book::author,)>) -> Result<()> {
let (book, related) = first.into_parts();     // the Book, and a tuple of what was loaded
# Ok(()) }
```

| Relation | Accessor returns |
|---|---|
| `belongs_to` with a non-null key | `&Author` |
| `belongs_to` with an `Option` key, `has_one` | `Option<&Account>` |
| `has_many` | `&[Review]` |
| nested (`Book::reviews.with(Review::customer)`) | `&[review::With<(review::customer,)>]` |
| `with_count(Book::reviews)` (planned, deferred: eager-load-options) | `reviews_count() -> i64` |
| `#[morph_to]` | `&ImageableRecord` |

### 8.4 Relation methods

| Method | Result |
|---|---|
| `record.related(R)` | `Query<Target>` scoped to the record |
| `query.with(R)` / `.with_count(R)` (planned, deferred: eager-load-options) | load / count for every row |
| `R.with(nested)` | nested load |
| `R.filter(c)`, `R.order_by(o)`, `R.limit_per_parent(n)` (planned, deferred: eager-load-options), `R.with_deleted()` (planned, deferred: soft-delete) | refine what `with` loads |
| `R.any(c)`, `R.exists()`, `R.missing()` | a condition on the source model: some related row matches, some exists, none exists (over a `through` chain Rails' `where.missing`, a left join along the chain) |
| `query.join(R)`, `.left_join(R)`, `.join_as::<Alias, _, _>(condition)` | join |
| `R.load_for(&rows, db)`, `R.count_for(&rows, db)` (planned, deferred: preload-helpers) | load for rows already in hand |
| `Model::preload(rows, R, db)` (planned, deferred: preload-helpers) | wrap rows already in hand as loaded values |
| `record.assoc(R).push(&target, db)`, `.delete(&target, db)`, `.replace(&targets, db)`, `.set_ids(ids, db)` | write a habtm or a `through` over a pure join model |
| `R.ancestors(key)`, `R.descendants(key)` (planned, deferred: recursive-relations) | recursive queries on a self-relation |
