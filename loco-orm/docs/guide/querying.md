# Querying

Maps to the Rails guide *Active Record Query Interface*, section by section.
Contract: `../../SPEC.md` §3–§5. Examples use the bookstore models of
`basics.md` §3; hidden lines are explained there.

## 1. What the query interface is

A query is a value of type `Query<Book>`. It is built by chaining methods, costs
nothing until a terminal method (`all`, `first`, `one`, `count`, …) is awaited with
an executor, and can be cloned, stored, passed to functions, or used as a subquery.

| Rails | Loco |
|---|---|
| `where` | `filter` |
| `where.not`, `or`, `and` | `!`, `\|`, `&` on conditions |
| `order`, `reorder` | `order_by`, `reorder` |
| `reverse_order` | `reverse_order` |
| `limit`, `offset` | `limit`, `offset` |
| `select`, `pluck`, `pick` | `select(..)` + `all` / `first` |
| `group`, `having` | `group_by`, `having` |
| `joins`, `left_outer_joins` | `join`, `left_join`, `join_on`, `left_join_on` |
| `includes`, `preload`, `eager_load` | `with` |
| `distinct` | `distinct` |
| `lock` | `for_update`, `for_no_key_update`, `for_share`, `for_key_share`, then `skip_locked` / `nowait` (§12.2) |
| `where(id: Model.select(..))`, `where.exists` | `in_query`, `not_in_query`, `exists`, `not_exists` (§3.6) |
| `Arel` `union`, `intersect`, `except`; `with` (CTE) | `union`, `union_all`, `intersect`, `except`, `cte`, `recursive_cte`, `with_cte` (§24) |
| `to_sql` | `to_sql(dialect)` (§18) |
| `none` | `Book::none()` |
| `find_each`, `find_in_batches`, `in_batches` | `find_each`, `find_in_batches`, `in_batches` (§2.2) |
| `unscope` | `unscope(Clause::Where)`, `unscope(Note::archived)` (§117); `only([Clause::Where, ..])`, `rewhere(cond)`, `regroup(keys)` (§9, §117) |
| `readonly` | `Query::readonly()`, rows come back as `Readonly<M>` (§11, §119) |
| `extending` | an extension trait the application implements for `Query<M>` (§117); no framework API |
| dynamic finders (`find_by_name`) | not provided (see §16) |

## 2. Retrieving records

### 2.1 A single record

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// find: by primary key; Err(Error::NotFound) when there is no such row.
let customer: Customer = Customer::find(10, db).await?;

// find_many: every key must exist; rows come back in the order of the keys.
let some: Vec<Customer> = Customer::find_many([4, 1, 10], db).await?;

// first / last: Option. Ordered by primary key unless the query has an order.
let first: Option<Customer> = Customer::first(db).await?;
let newest: Option<Customer> = Customer::query().order_by(Customer::created_at).last(db).await?;

// find_by: any one row matching a condition (Rails `where(..).take`: LIMIT 1, no ORDER BY).
let lifo: Option<Customer> = Customer::find_by(Customer::first_name.eq("Lifo"), db).await?;

// one: exactly one row, or Err(NotFound) / Err(MultipleRows). Rails `sole`.
let by_email: Customer = Customer::filter(Customer::email.eq("lifo@example.com")).one(db).await?;

// required: the bang. Option becomes Err(Error::NotFound) naming the model.
let ryan: Customer = Customer::find_by(Customer::first_name.eq("Ryan"), db).await.required()?;
# let _ = (customer, some, first, newest, lifo, by_email, ryan);
# Ok(()) }
```

`find` returns `Err(NotFound)` because asking for a key that does not exist is
nearly always a bug or a 404; `find_by`, `first` and `last` return `Option` because
not finding is an ordinary outcome. `.required()` is the one spelling of Rails'
`!` variants: it works on every `Result<Option<_>>` the ORM returns, including
loaded rows, so `find_by!` is `find_by(..).await.required()?` and `first!` is
`first(db).await.required()?`.

Every terminal exists both on a query and on the model, with the same name and
result: `all`, `first`, `last`, `one`, `find_by`, `count`, `exists`, `paginate` on
both, and for a model with a primary key `find`, `find_many` and `ids`.
`Customer::first(db)` is `Customer::query().first(db)`, and
`Customer::filter(..).find_by(cond, db)` is `find_by` narrowed by a query.
`find_many` takes any iterator of keys: an array, a `Vec`, or `ids.iter().copied()`.

Rails `take` (any row, no order) is `.limit(1).all(db)`; Loco has no verb that
returns an arbitrary row because the answer would differ between dialects.

Composite keys are tuples: `Tagging::find((book, tag), db)` is `WHERE book_id = .. AND
tag_id = ..` and returns `Err(NotFound)` for a missing pair, as a single key does (§89 and
`basics.md` §20 declare a composite-key model and run `find`, `find_many` and `filter_keys`).

### 2.2 Many records in batches

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// find_each: one row at a time, in primary-key order, `size` rows per statement.
Customer::filter(Customer::orders_count.gt(0))
    .find_each(1000, db, async |customer| {
        println!("{}", customer.email);
        Ok(())
    })
    .await?;
// find_in_batches: the same walk, the block gets the whole batch.
Customer::query()
    .find_in_batches(500, db, async |customers| {
        println!("{} customers", customers.len());
        Ok(())
    })
    .await?;
# Ok(()) }
```

`find_each` and `find_in_batches` walk the table by primary key, one statement of `size`
rows at a time (Rails' methods of the same names). Between batches the connection is free,
so the block can write. They answer how many batches ran. `stream(db)` is the other tool — one statement, read row
by row, for exports that must not hold rows in memory:

Not built: `stream(db)`, one statement read row by row. The driver returns a statement's
rows whole, and a cursor-backed stream is a driver feature. The block below is the planned
shape and is not compiled; `find_each` bounds memory today:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let book: Book = any();
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let mut rows = Book::query().order_by(Book::id).stream(db).await?;
while let Some(book) = rows.next().await? {
    println!("{},{}", book.isbn, book.title);
}
# Ok(()) }
# Ok(()) }
```

See §330 for what the cursor holds while it is open.

## 3. Conditions

A condition is a typed value, `Cond<Book>`, produced by calling a comparison on a
column constant.

### 3.1 Comparisons

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, since: Timestamp) -> Result<()> {
let q = Book::filter(Book::title.eq("Introduction to Algorithms"));
let q = Book::filter(Book::year_published.ge(1990));
let q = Book::filter(Book::created_at.gt(since));
let q = Book::filter(Book::year_published.between(1990, 1999));          // BETWEEN ? AND ?, inclusive
let q = Book::filter(Book::year_published.ge(1990) & Book::year_published.lt(2000));   // half-open
let q = Book::filter(Book::author_id.in_list([Id::new(1), Id::new(2)]));
# let _ = q.all(db).await?;
# Ok(()) }
```

`eq ne lt le gt ge between in_list not_in_list is_null is_not_null` exist on every
column and expression; `like not_like ilike starts_with ends_with contains` on text
ones. `in_query` and `not_in_query` take a one-column subquery (§3.6). `val(x)` turns a plain value into an expression, `lower(..)`, `upper(..)`
and `length(..)` wrap a text expression, and `coalesce(expr, fallback)` replaces
NULL: `Book::filter(lower(Book::title).eq("dune"))`. An expression has the type
`Expr<Scope, T, NotNull>` or `Expr<Scope, T, Nullable>`; you rarely write it, since
helpers return `Cond<Book>` or take `impl` arguments. The value must have the column's type:
`Book::year_published.ge("1990")` is a compile error whose first line reads
*column `book::year_published` is `i32`; it cannot be compared with `&str`*.

Values are always bound parameters. There is no string-interpolated condition to
get wrong, so the Rails guide's warning about SQL injection in `where("… #{x}")`
has no counterpart.

### 3.2 NULL

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let untitled = Author::filter(Author::title.is_null()).all(db).await?;
let titled = Author::filter(Author::title.is_not_null()).all(db).await?;
let doctors = Author::filter(Author::title.eq("Dr.")).all(db).await?;
# let _ = (untitled, titled, doctors);
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, wanted: Option<String>) -> Result<()> {
// A value that may be absent: `is` renders `= ?` or `IS NULL`.
let either = Author::filter(Author::title.is(wanted.as_deref())).all(db).await?;
# let _ = either;
# Ok(()) }
```

`is_distinct_from` and `is_not_distinct_from` compare NULL-safely: NULL is not
distinct from NULL and is distinct from every value, so the condition is never NULL
itself. They take a value, an expression, or an `Option` of a value. PostgreSQL
renders `IS [NOT] DISTINCT FROM`; SQLite renders `IS NOT` / `IS`, which mean the
same there.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn guide_distinct(db: &Db, note: Option<&str>) -> Result<()> {
// `note` may be `None`: the rows whose note is NULL, or the rows with that note.
let same = Item::filter(Item::note.is_not_distinct_from(note)).all(db).await?;
// Everything else, the rows with a NULL note included (`ne` would drop them).
let different = Item::filter(Item::note.is_distinct_from(note)).all(db).await?;
# assert_eq!(same.len() + different.len(), 5);
# Ok(()) }
```

`Author::title.eq(None)` does not compile. In Rails `where(title: nil)` quietly
becomes `IS NULL`; in Rust `String` and `Option<String>` are different types, and the
choice between `= ?` and `IS NULL` is written down.

### 3.3 AND, OR, NOT

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let q = Book::filter(
    (Book::out_of_print.eq(true) | Book::year_published.lt(1950)) & !Book::title.starts_with("The "),
);
// Several filter calls are ANDed.
let q = q.filter(Book::price.le(Decimal::new(5000, 2)));
# let _ = q.all(db).await?;
# Ok(()) }
```

`&`, `|` and `!` are Rust's operators, so precedence is Rust's and parentheses mean
what they say.

### 3.4 Optional and dynamic filters

`filter` accepts `Option<Cond<_>>`; `None` adds nothing. Two conditions are combined
with the operators of §3.3 and nothing else. A list is folded with
`Cond::all_of(list)` (AND; an empty list is `Cond::always()`) or
`Cond::any_of(list)` (OR; an empty list is `Cond::never()`, so the query matches
nothing and sends no statement).

Conditions on the same model keep its type through `&` and `|`, so a named
condition is an ordinary function returning `Cond<Book>`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
fn bargain() -> Cond<Book> {
    Book::price.lt(Decimal::new(500, 2)) & !Book::out_of_print.eq(true)
}
fn any_title(words: &[&str]) -> Cond<Book> {
    Cond::any_of(words.iter().map(|w| Book::title.contains(*w)))
}
fn every_year(years: &[i32]) -> Cond<Book> {
    Cond::all_of(years.iter().map(|y| Book::year_published.ne(*y)))
}
```

Conditions on two models combine into a condition on both, `Cond<(Book, Author)>`,
usable once the query joins both.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
pub struct BookSearch {
    pub title: Option<String>,
    pub min_year: Option<i32>,
    pub authors: Vec<Id<Author>>,
}

pub fn search(params: &BookSearch) -> Query<Book> {
    Book::query()
        .filter(params.title.as_deref().map(|t| Book::title.contains(t)))
        .filter(params.min_year.map(|y| Book::year_published.ge(y)))
        .filter((!params.authors.is_empty()).then(|| Book::author_id.in_list(params.authors.iter().copied())))
}
```

### 3.5 LIKE

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, typed_by_user: &str) -> Result<()> {
// The literal is escaped: a user typing "100%" searches for those four characters.
let found = Book::filter(Book::title.contains(typed_by_user)).all(db).await?;
// A pattern you write yourself keeps its wildcards.
let found = Book::filter(Book::isbn.like("978-1-%")).all(db).await?;
# let _ = found;
# Ok(()) }
```

The Rails guide tells the reader to call `sanitize_sql_like`; `starts_with`,
`ends_with` and `contains` do it always.

`like` and `not_like` are case-sensitive on both dialects. `ilike` and `not_ilike`
ignore case: `ILIKE` on PostgreSQL, `lower(x) LIKE lower(pattern)` on SQLite, which
folds ASCII letters only (`É` and `é` stay different there). To match a wildcard
character literally inside a pattern you write yourself, name an escape character
with `LikePattern`; it renders `ESCAPE`.

The examples from here to the end of this section, and those of §25–§27, use the
models `Shop` and `Item` of `tests/q_features.rs`, where each one is compiled and
run on both dialects (`guide_*` functions).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, LikePattern};
# async fn guide_like(db: &Db) -> Result<()> {
// Any case: "Tea 100%", "tea_pot", "TEA cup".
let teas = Item::filter(Item::name.ilike("tea%")).all(db).await?;
let others = Item::filter(Item::name.not_ilike("tea%")).all(db).await?;
// `!%` is a percent sign, the first `%` is a wildcard: names ending in "100%".
let full = Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!')))
    .all(db)
    .await?;
# assert_eq!((teas.len(), others.len(), full.len()), (3, 2, 1));
# Ok(()) }
```

### 3.6 Lists and subqueries

The SQL function helpers (`count()`, `sum(col)`, `avg`, `min`, `max`, …) live in `loco_orm::sql`;
import them with `use loco_orm::sql::*;` (the examples below hide that line).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, ids: Vec<Id<Customer>>) -> Result<()> {
// An empty list is valid: it matches nothing, and no statement is sent.
let customers = Customer::filter(Customer::id.in_list(ids)).all(db).await?;
# let _ = customers;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// IN (SELECT …)
let prolific = Book::query()
    .group_by(Book::author_id)
    .having(count().gt(10))
    .select(Book::author_id);
let authors = Author::filter(Author::id.in_query(prolific)).all(db).await?;
// NOT IN (SELECT …)
let unpublished = Author::filter(Author::id.not_in_query(Book::query().select(Book::author_id)))
    .all(db)
    .await?;
# let _ = (authors, unpublished);
# Ok(()) }
```

`in_query` and `not_in_query` come from the `InQuery` trait (in the prelude) and
take a `Select` of exactly one column of the left side's type; `Option<T>` columns
are accepted. Selecting two columns, or a column of another type, is a compile
error: *`Select<…>` is not a one-column select of `Id<Author>`*. A subquery that is
known to be empty (`Book::none()`, `limit(0)`) is folded away and sends nothing.

`exists(query)` and `not_exists(query)` take a `Query` or a `Select`. A subquery
that reads a column of the outer query is a *correlated* one and says so with
`correlate::<Outer>()`, which returns a `Correlated` value: it has `filter` and no
terminals, and its filter may name both tables.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// Authors with at least one out-of-print book: WHERE EXISTS (SELECT 1 FROM books WHERE …)
let has_old = Book::query()
    .correlate::<Author>()
    .filter(Book::author_id.eq(Author::id) & Book::out_of_print.eq(true));
let authors = Author::filter(exists(has_old)).all(db).await?;
// An uncorrelated subquery is a `Cond<()>`, which fits any query: every author,
// but only while the books table is empty.
let before_any_books = Author::filter(not_exists(Book::query())).all(db).await?;
# let _ = (authors, before_any_books);
# Ok(()) }
```

A correlated subquery over `Author` used inside a query over `Customer` is a compile
error (*`Author` is not part of this query*), as for any other column.

A list longer than the database's parameter limit is sent as a single array
parameter; the call does not change.

## 4. Ordering

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let q = Book::query().order_by(Book::created_at);                              // ascending
let q = Book::query().order_by(Book::created_at.desc());
let q = Book::query().order_by((Book::title.asc(), Book::created_at.desc()));
let q = Author::query().order_by(Author::title.asc().nulls_last());            // or .nulls_first()
let q = q.order_by(Author::last_name);                                         // appended
let q = q.reorder(Author::id);                                                 // replaces
# let _ = q.all(db).await?;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// ORDER BY id DESC. With no order at all it reverses the primary key; a `Select`
// with neither an order nor a key returns `Error::Unsupported` when run.
let q = Author::query().order_by(Author::id).reverse_order();
# let _ = q.all(db).await?;
# Ok(()) }
```

A fixed order of values (Rails `in_order_of`) is `Query::in_order_of(column, values)`: only
the rows whose column is one of the values, in that order (§98).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let orders = Order::query()
    .in_order_of(Order::status, [OrderStatus::BeingPackaged, OrderStatus::Shipped, OrderStatus::Complete])
    .all(db).await?;
# let _ = orders;
# Ok(()) }
```

## 5. Selecting specific fields

`select` changes the result type to exactly what was selected.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let isbns: Vec<String> = Book::query().select(Book::isbn).all(db).await?;
let pairs: Vec<(Id<Book>, String)> = Book::query().select((Book::id, Book::title)).all(db).await?;
let surnames: Vec<String> = Customer::query().select(Customer::last_name).distinct().all(db).await?;
let one: Option<String> = Book::filter(Book::views.gt(1000)).select(Book::title).first(db).await?;
# let _ = (isbns, pairs, surnames, one);
# Ok(()) }
```

This is `select`, `pluck` and `pick` in one. Rails `select(:isbn)` returns `Book`
objects whose other attributes raise `MissingAttributeError` when read; Loco returns
`Vec<String>`. For wide rows, name the shape:

A named projection struct, `#[projection(Book)]` with `select_as`, is §354.
> Not yet implemented — planned (deferred: projection-structs).
Not built: a named projection struct (`#[projection(Book)]` with `select_as`). The shape
below is planned and not compiled; today select a tuple (`select((Book::id, Book::title))`)
or a `Partial`:

```rust,ignore
use loco_orm::prelude::*;
use loco_orm::guide::bookstore::*;

#[projection(Book)]
pub struct BookLine {
    pub id: Id<Book>,
    pub title: String,
    pub price: Decimal,
}

pub async fn lines(db: &Db) -> Result<Vec<BookLine>> {
    Book::query().order_by(Book::title).select_as::<BookLine>().all(db).await
}
```

`#[projection(Book)]` checks at compile time that `Book` has columns `id`, `title`
and `price` of exactly those types.

A select-list entry can be given a name with `as_`, and `order_by` can then sort by
that name with `aliased`. The name is a column of a model, never a string; usually
that model is a shape written for the rows of the query (nothing needs to be stored
in its table), and the expression must have that column's type.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# fn main() {}
#[model(table = "q_shop_totals")]
pub struct ShopTotal {
    #[key]
    pub shop_id: Id<Shop>,
    pub items: i64,
    pub worth: i64,
}

# async fn guide_alias(db: &Db) -> Result<()> {
// `ShopTotal` is a shape model: nothing is stored in it, its columns are names.
let by_worth: Vec<(Id<Shop>, i64, Option<i64>)> = Item::query()
    .group_by(Item::shop_id)
    .select((
        Item::shop_id,
        count().as_(ShopTotal::items),
        sum(Item::price).as_(ShopTotal::worth),
    ))
    .order_by(aliased(ShopTotal::worth).desc())
    .all(db)
    .await?;
# assert_eq!(by_worth.len(), 2);
# Ok(()) }
```

This renders `COUNT(*) AS "items", … ORDER BY "worth" DESC`. `as_` comes from the
`Alias` trait, which every expression has. Outside a select list an aliased
expression is just the expression; `aliased` is for `order_by` only, since neither
database lets `WHERE` or `HAVING` see a select-list name.

## 6. Limit and offset

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let five = Customer::query().order_by(Customer::id).limit(5).offset(30).all(db).await?;

// Page numbers, with a total.
let page: Page<Book> = Book::query().order_by(Book::title).paginate(2, 25, db).await?;
println!("{} of {} pages, {} books", page.page, page.total_pages, page.total_items);

// A page of DTOs: `map` keeps the page numbers and the total.
let titles: Page<String> = page.map(|book| book.title);
# let _ = (five, titles);
# Ok(()) }
```

Page 0 is page 1 and a page size of 0 is 1 (as kaminari, and as a `?page=0` from a
browser expects): `paginate` never answers an error for the numbers it is given. The
fields are `items`, `page`, `page_size`, `total_items` and `total_pages`.

Keyset pagination seeks past the last row of the previous page instead of counting
rows to skip, so it is stable under concurrent inserts and as fast at page 4000 as at
page 1:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let newest = Keyset::by((Book::created_at.desc(), Book::id.desc()));
let first = Book::query()
    .keyset(&newest)
    .limit(25)
    .page(db, |book| (book.created_at, book.id))
    .await?;
let second = Book::query()
    .keyset(&newest)
    .after(first.next) // `None` on the last page
    .limit(25)
    .page(db, |book| (book.created_at, book.id))
    .await?;
# let _ = second;
# Ok(()) }
```

`Query::keyset(&keyset)` orders the query by the keyset (any other `order_by` is replaced; the
filter stays). `after(cursor)` adds "strictly after this row in this order"; the cursor is the
tuple of the terms' values, typed, so `(Timestamp, Id<Book>)` here, and `.after(first.next)`
takes the `Option` as it is. `page(db, cursor_of)` returns a `KeysetPage { items, next }`: it
reads one row more than the limit to know whether a next page exists, so `next` is `None` on
the last page and a page that ends exactly at the end of the data is not followed by an empty
one. `cursor_of` reads the cursor from a row, and its type is the keyset's, so a column of the
wrong type does not compile. `all(db)` returns the rows alone. Encode a cursor for a URL with
serde.

Four rules, the same on SQLite and Postgres:

- **The order is total.** The terms must include every column of the primary key
  (`Book::id` here, last). Two rows then never tie, so the seek neither skips nor repeats a
  row. A keyset without the key fails when the query runs (`Error::Configuration`). For a
  unique column that is not the key (a unique index), `Keyset::by_unique((.., Book::isbn.asc()))`
  takes the caller's word for it.
- **Directions mix freely**: `(Book::year_published.asc(), Book::id.desc())`. One to four terms.
- **NULLs sort last in either direction**, unless the term says `.nulls_first()`; the placement
  is written into the `ORDER BY` as `NULLS LAST` / `NULLS FIRST`, so the dialects do not
  disagree (Postgres' default is "NULL is the largest", SQLite's "NULL is the smallest"). The
  cursor component of a nullable column is an `Option`: `None` stands in the group of NULL rows
  and the next term orders inside it.
- **The condition is the expanded form**, `a < $1 OR (a = $2 AND id < $3)`, and never the row
  value `(a, id) < ($1, $2)`: row values cannot mix directions or place NULLs, and the
  expanded form uses an index on `(a, id)` where the dialect can.

`tests/ar_keyset.rs` snapshots the SQL for both dialects and walks pages of several sizes over
ties and NULLs against the same list sorted in memory, on SQLite and Postgres.

## 7. Grouping

Aggregates need `use loco_orm::sql::*;` (not in the prelude).

`order_by` and `limit` work on a grouped query, before or after `select`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let busiest: Vec<(OrderStatus, i64)> = Order::query()
    .group_by(Order::status)
    .order_by(count().desc())
    .limit(5)
    .select((Order::status, count()))
    .all(db).await?;
# let _ = busiest;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let per_status: Vec<(OrderStatus, i64)> = Order::query()
    .group_by(Order::status)
    .select((Order::status, count()))
    .all(db).await?;
# let _ = per_status;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let per_day: Vec<(Date, i64, Option<Decimal>)> = Order::query()
    .group_by(date(Order::created_at))
    .select((date(Order::created_at), count(), sum(Order::total)))
    .order_by(date(Order::created_at))
    .all(db).await?;
# let _ = per_day;
# Ok(()) }
```

Rails returns a hash from `group(:status).count`; Loco returns the rows, and
`.into_iter().collect::<HashMap<_, _>>()` makes the map when one is wanted.
`sum` is `Option` because the sum of no rows is `NULL`.

## 8. Having

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let big_spenders: Vec<(Id<Customer>, Option<Decimal>)> = Order::query()
    .group_by(Order::customer_id)
    .having(sum(Order::total).gt(Decimal::new(200, 0)))   // `having` comes before `select`
    .select((Order::customer_id, sum(Order::total)))
    .all(db).await?;
# let _ = big_spenders;
# Ok(()) }
```

`date(expr)` groups by the calendar day, as above:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let big_days: Vec<(Date, Option<Decimal>)> = Order::query()
    .group_by(date(Order::created_at))
    .having(sum(Order::total).gt(Decimal::new(200, 0)))
    .select((date(Order::created_at), sum(Order::total)))
    .all(db).await?;
# let _ = big_days;
# Ok(()) }
```

## 9. Overriding conditions

Rails offers `unscope`, `only`, `reselect`, `reorder`, `reverse_order`, `rewhere`
and `regroup` to take a relation apart after it was built. Loco has all of them.

All of them exist: `unscope(Clause::Where)` and `unscope(Book::out_of_print)` (§117),
`only([Clause::Where, Clause::Order])` keeps the named clauses and drops the rest,
`rewhere(cond)` replaces the conditions on the columns of `cond` (§117) and
`regroup(keys)` replaces the grouping. A query is also a value built by functions, so
the other way is to build it without the part, passing a flag or an `Option` to the
function that builds it.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
fn catalogue(include_out_of_print: bool) -> Query<Book> {
    Book::query()
        .filter((!include_out_of_print).then(|| Book::out_of_print.eq(false)))
        .order_by(Book::title)
}
```

```rust
# use loco_orm::{prelude::*, Clause, guide::bookstore::*};
# fn run() {
let q = Book::filter(Book::out_of_print.eq(true)).order_by(Book::title);
let all = q.clone().unscope(Clause::Where);                       // no conditions
let ordered = q.clone().only([Clause::Order]);                    // keeps the order
let swapped = q.rewhere(Book::out_of_print.eq(false));            // replaces that condition
# let _ = (all, ordered, swapped);
# }
```

## 10. Null relation

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
fn visible_reviews(book: &Book, may_see: bool) -> Query<Review> {
    if may_see {
        book.related(Book::reviews)
    } else {
        Review::none()          // chainable; returns nothing and sends no SQL
    }
}
```

## 11. Read-only records

`Query::readonly()` (Rails `readonly`) returns `Readonly<M>` rows: they can be read and
have no `change()`, `delete()` or association writer, so writing one is a compile error
(§119). A Loco model is also plain data; changing a field of your copy changes nothing
in the database, and a write is always an explicit `change()…update(db)`. To make
writes impossible for a whole piece of code, hand it a replica: `db.replica()` is an
executor on which `create`, `update` and `delete` do not compile.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let rows = Book::query().order_by(Book::id).readonly().all(db).await?;   // Vec<Readonly<Book>>
let title = rows.first().map(|b| b.attribute(Book::title));
# let _ = title;
# Ok(()) }
```

## 12. Locking records for update

### 12.1 Optimistic locking

A model with a `#[lock_version]` field (here `Customer`) checks the version on every
update and delete:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let c1 = Customer::find(1, db).await?;
let c2 = Customer::find(1, db).await?;

c1.change().first_name("Sandra").update(db).await?;
let second = c2.change().first_name("Michael").update(db).await;
assert!(matches!(second, Err(Error::Stale { .. })));
# Ok(()) }
```

### 12.2 Pessimistic locking

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, id: Id<Book>) -> Result<()> {
db.transaction(async |tx| {
    let book = Book::filter(Book::id.eq(id)).for_update().one(tx).await?;
    book.change().views(Book::views + 1).update(tx).await?;
    Ok(())
}).await?;

// Queue-style claim: take one row nobody else holds.
let claimed = db.transaction(async |tx| {
    Order::filter(Order::status.eq(OrderStatus::BeingPackaged))
        .order_by(Order::id)
        .limit(1)
        .for_update()
        .skip_locked()
        .first(tx)
        .await
}).await?;
# let _ = claimed;
# Ok(()) }
```

`for_update`, `for_no_key_update`, `for_share` and `for_key_share` turn the query
into a `Locked` query, which has `skip_locked`, `nowait`, `to_sql` and the
row-returning terminals `all`, `first`, `one` and `find` (no `count`, no writes).
With a join the clause is `FOR UPDATE OF books`, locking only the queried table.
They are methods, not SQL fragments. A lock runs on the primary only: passing a
`Replica` is a compile error, *`Replica` cannot take row locks*. SQLite has no
row locks: the clause is left out of the SQL there (a write transaction locks the whole
database), so the same code runs on both; to take the write lock up front, start the
transaction with `TxOptions::immediate()`. `transaction_with`
takes the options first and the same block as `transaction`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, id: Id<Book>) -> Result<()> {
db.transaction_with(TxOptions::new().immediate(), async |tx| {
    let book = Book::find(id, tx).await?;
    book.change().views(Book::views + 1).update(tx).await?;
    Ok(())
}).await?;
# Ok(()) }
```

## 13. Joining tables

### 13.1 Through a relation

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// Books that have at least one published review, each book once.
let books: Vec<Book> = Book::query()
    .join(Book::reviews)
    .filter(Review::state.eq(ReviewState::Published))
    .distinct()
    .all(db).await?;

// Chained: the second relation starts from a model already in the query.
let books: Vec<Book> = Book::query()
    .join(Book::reviews)
    .join(Review::customer)
    .filter(Customer::last_name.eq("Smith"))
    .distinct()
    .all(db).await?;
# let _ = books;
# Ok(()) }
```

After `join(Book::reviews)` the columns of `Review` may be used in `filter`,
`order_by`, `group_by` and `select`. Using a column of a table that was not joined
is a compile error: *`Customer` is not part of this query (scope `Book`)*.

### 13.2 Left joins

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// Every customer with their review count, zero included.
let counts: Vec<(Id<Customer>, String, i64)> = Customer::query()
    .left_join(Customer::reviews)
    .group_by((Customer::id, Customer::email))
    .select((Customer::id, Customer::email, count_of(Review::id)))
    .all(db).await?;

// A column of a left-joined table is an Option in the result.
let latest: Vec<(String, Option<i32>)> = Book::query()
    .left_join(Book::reviews)
    .select((Book::title, Review::rating))
    .all(db).await?;
# let _ = (counts, latest);
# Ok(()) }
```

### 13.3 Joins without a relation, and self-joins

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// Any condition can be an ON clause.
let same_year: Vec<(String, String)> = Book::query()
    .join_on::<Author, _, _>(Author::id.eq(Book::author_id) & Book::year_published.ge(2000))
    .select((Book::title, Author::last_name))
    .all(db).await?;
# let _ = same_year;
# Ok(()) }
```

A table joined to itself needs an alias: `alias!(pub Manager = Employee as "managers");`
and `join_as::<Manager, _, _>(Employee::manager_id.eq(Manager::col(Employee::id)))`.
Section 31 has the runnable form.

### 13.4 Conditions on related rows without joining

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// EXISTS: no duplicates, no DISTINCT needed.
let reviewed = Book::filter(Book::reviews.any(Review::rating.ge(4))).all(db).await?;
// Rails `where.missing(:reviews)`.
let unreviewed = Book::filter(Book::reviews.missing()).all(db).await?;
// Rails `where.associated(:reviews)`.
let any_review = Book::filter(Book::reviews.exists()).all(db).await?;
# let _ = (reviewed, unreviewed, any_review);
# Ok(()) }
```

`exists()` is `EXISTS`. `missing()` follows Rails' `where.missing`: over one link it is `NOT EXISTS`; over a
`has_many … through` chain it is a `LEFT OUTER JOIN` along the whole chain with the last table's key `IS NULL`, so an
owner with one dead-end path (a track with no talks) is missing even if its other paths lead to a row. It is written as
nested `EXISTS`, so the owner appears once (Rails repeats it unless you add `distinct`). For "no related row at all"
over a chain write `!Conference::talks.exists()`. (Corpus app `conference`, step C07; `tests/missing_through.rs`.)
`missing()` and `exists()` are `NOT EXISTS` / `EXISTS`. Rails' `where.missing` is a `LEFT JOIN .. IS NULL`, which
agrees with it on a direct relation but not on a nested `has_many … through`: the join multiplies rows, so
`Conference.where.missing(:talks)` also reports a conference that has one talk-less track next to tracks with talks.
For that answer write the join: `Conference::query().left_join(Conference::talks).filter(Talk::id.is_null()).distinct()`.
(Corpus app `conference`, step C07.)

## 14. Eager loading

The N+1 problem in Rails:

```ruby
books = Book.limit(10)
books.each { |book| puts book.author.last_name }   # 11 queries
```

The same loop cannot be written in Loco: a `Book` has no `author` method. Ask for
the relation and the type gains it:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let books = Book::query().with(Book::author).limit(10).all(db).await?;    // 2 statements
for book in &books {
    println!("{} — {}", book.title, book.author().last_name);
}
# Ok(()) }
```

Several relations, nested relations, and refinements of what is loaded:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let books = Book::query()
    .with(Book::author)
    .with(Book::reviews
        .filter(Review::state.eq(ReviewState::Published))
        .order_by(Review::created_at.desc())
        .with(Review::customer))
    .all(db).await?;

for book in &books {
    for review in book.reviews() {
        println!("  {} by {}", review.rating, review.customer().email);
    }
}
# Ok(()) }
```

Not built: Rails' `limit_per_parent` on an eager load (`with(R.limit_per(..))`) and a child
count loaded with the parent (`with_count`). For the newest `n` rows of each parent in one
statement use `Query::limit_per(partition, order, n)` on the child query; for counts use a
counter cache (`counter_cache`).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let books = Book::query()
    .with(Book::author)
    .with(Book::reviews
        .filter(Review::state.eq(ReviewState::Published))
        .order_by(Review::created_at.desc())
        .with(Review::customer))
    .all(db).await?;

for book in &books {
    println!("{}", book.title);
    for review in book.reviews() {
        println!("  {} by {}", review.rating, review.customer().email);
    }
}
# Ok(()) }
```

Rails has three methods — `includes`, `preload`, `eager_load` — because it can load
either with separate queries or with one big `LEFT OUTER JOIN`, and `includes`
picks. Loco always uses one extra statement per relation; `join` is for filtering,
`with` is for loading, and combining them is the answer to "filter by one thing,
load another":

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let authors = Author::query()
    .filter(Author::books.any(Book::out_of_print.eq(true)))
    .with(Author::books)          // all of each author's books, not only the matching ones
    .all(db).await?;
# let _ = authors;
# Ok(()) }
```

Rows you already hold can be loaded after the fact:

> Not yet implemented — planned (deferred: preload-helpers).
```rust,ignore
`Query::preload(rows, db)` is Rails' `ActiveRecord::Associations::Preloader`: it loads what the
query names onto rows already in hand (`count_for`, §357, answers the per-parent count; a `load_for` that answers a map is not built).
`Query::preload(rows, db)` is Rails' `ActiveRecord::Associations::Preloader`: it loads what the
query names onto rows already in hand (a `load_for` that answers a map is not built).
query names onto rows already in hand (`count_for`, §357, answers the per-parent count; `count_for_keyed` answers it as a map; a `load_for` that answers a map is not built).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, books: Vec<Book>) -> Result<()> {
let loaded = Book::query().with(Book::author).preload(books, db).await?;   // loaded books
# let _ = loaded;
# Ok(()) }
```

Implicit lazy loading is not provided, so the N+1 that `strict_loading` guards
against cannot be written by accident. For code that still calls `related(..)` on a loaded
row, the strict mark (§353) turns that call into an `Error::StrictLoading`. The loaded type
(below) in a function's signature makes the caller load.
against cannot be written: a relation that was not named in `with` has no accessor.
`strict_loading` itself — refusing an explicit `related(..)` query on rows marked
strict — is not built: it needs a ruling on where the strict mark lives (row or query). Today's
workaround: take the loaded type (below) in the function's signature, so the caller
has to load.

The loaded row has a name, for function signatures: `book::With<(book::author,)>`
is what `Book::query().with(Book::author)` yields, and
`book::With<(book::author, book::reviews)>` what two `with` calls yield. A nested
or filtered load is spelled with `Include`, the same value `Book::reviews.with(..)`
builds: `book::With<(Include<book::reviews, (Include<review::customer>, ())>,)>`.

## 15. Scopes

A scope is a function.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model]
# pub struct Book {
#     pub id: Id<Book>,
#     pub year_published: i32,
#     #[column(decimal(10, 2))]
#     pub price: Decimal,
#     #[column(default)]
#     pub out_of_print: bool,
#     pub created_at: Timestamp,
# }
impl Book {
    pub fn in_print() -> Cond<Book> {
        Book::out_of_print.eq(false)
    }
    pub fn old() -> Cond<Book> {
        Book::year_published.lt(1975)
    }
    pub fn costs_more_than(amount: Decimal) -> Cond<Book> {
        Book::price.gt(amount)
    }
    pub fn recent(q: Query<Book>) -> Query<Book> {
        q.order_by(Book::created_at.desc()).limit(20)
    }
}

# async fn run(db: &Db) -> Result<()> {
let books = Book::recent(Book::filter(Book::in_print() & Book::costs_more_than(Decimal::new(20, 0))))
    .all(db).await?;
let classics = Book::filter(Book::in_print() | Book::old()).count(db).await?;
# let _ = (books, classics);
# Ok(()) }
```

A scope cannot share a name with a column: `Article::published` is already the column, so the
scope for `published = true` is `Article::only_published()` (a scope named `published` is E0592
"duplicate definitions").

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model]
# pub struct Article { pub id: Id<Self>, pub published: bool }
impl Article {
    pub fn only_published() -> Cond<Article> { Article::published.eq(true) }
}
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }
# fn recent(q: Query<Book>) -> Query<Book> { q.order_by(Book::created_at.desc()).limit(20) }
# async fn run(db: &Db) -> Result<()> {
let books = Book::filter(in_print()).scope(recent).all(db).await?;
# let _ = books;
# Ok(()) }
```

Condition scopes compose with `&` and `|` (Rails `merge` and `or`), take arguments
like any function, and work inside relation conditions:
`Author::books.any(Book::in_print())`.

`default_scope` and `unscoped`: see §48.

## 16. Dynamic finders

Not provided. `find_by_first_name("Ryan")` is `Customer::find_by(Customer::first_name.eq("Ryan"), db)`:
the same length, checked by the compiler, and found by "go to definition".

## 17. Enums

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let shipped = Order::filter(Order::status.eq(OrderStatus::Shipped)).all(db).await?;
let open = Order::filter(Order::status.ne(OrderStatus::Complete) & Order::status.ne(OrderStatus::Cancelled)).all(db).await?;

if let Some(order) = shipped.into_iter().next() {
    let order = order.change().status(OrderStatus::Complete).update(db).await?;
    assert!(matches!(order.status, OrderStatus::Complete));
}
# let _ = open;
# Ok(()) }
```

A Rails `enum` generates `shipped?`, `shipped!`, `Order.shipped` and
`Order.not_shipped`. A Rust enum already has `match`, and the four generated methods
are one comparison each, so `#[db_enum]` generates only the mapping to the stored
value (`text`, `int`, or a native PostgreSQL enum type). A stored value that is not a
variant is `Error::Decode`, never a silent default. The mapping is the `DbEnum`
trait, should you need it outside a query: `status.as_db()` is the stored text and
`OrderStatus::from_db("shipped")` the way back.

## 18. Method chaining

Each method returns a new query value; nothing runs until a terminal method is
awaited. Chains can therefore be split across functions and reused:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, since: Timestamp) -> Result<()> {
let base = Customer::query()
    .join(Customer::orders)
    .filter(Order::created_at.gt(since));

let how_many = base.clone().distinct().count(db).await?;
let emails: Vec<String> = base.select(Customer::email).distinct().order_by(Customer::email).all(db).await?;
# let _ = (how_many, emails);
# Ok(()) }
```

A query that selects columns is a `Select<Scope, T>` and a grouped one a
`Grouped<Scope>`; both chain the same way.

`to_sql(dialect)` returns the SQL a query, `Select` or `Locked` query would send,
with placeholders, for logs and tests; it is `Err(Error::Unsupported)` exactly when
running it would be:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, Dialect};
# fn run() -> Result<()> {
let sql = Book::filter(Book::views.gt(100)).limit(5).to_sql(Dialect::Postgres)?;
// SELECT "books"."id", … FROM "books" WHERE "books"."views" > $1 LIMIT $2
println!("{sql}");
# Ok(()) }
```

`to_sql_with_binds(dialect)` returns the same text and the values bound to its
placeholders, in order: the pair a statement hook sees when the query runs (basics
§11, "Watching statements").

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, Dialect, Value};
# fn run() -> Result<()> {
let (sql, binds) = Book::filter(Book::views.gt(100)).limit(5).to_sql_with_binds(Dialect::Sqlite)?;
// SELECT … WHERE "books"."views" > ? LIMIT ?
assert_eq!(binds[1], Value::I64(5));
# let _ = sql;
# Ok(()) }
```

## 19. Find or create

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// SELECT, then INSERT if nothing matched. Fine when no one else inserts.
let (tag, created): (Tag, bool) = Tag::query()
    .find_or_create_by(Tag::name.eq("rust"), Tag::new().name("rust"), db)
    .await?;

// INSERT, and SELECT if a unique index refused it. Safe under concurrency;
// needs a unique index on `name`. Inside a transaction the insert runs in a
// savepoint, so the refused insert leaves the transaction usable.
let (tag, created): (Tag, bool) = Tag::query()
    .create_or_find_by(Tag::name.eq("rust"), Tag::new().name("rust"), db)
    .await?;
# let _ = (tag, created);
# Ok(()) }
```

Both return `(Tag, bool)`; the bool says whether the row is new.

Rails `find_or_initialize_by` has no counterpart: Loco has no unsaved record. Keep
the create shape (`Tag::new().name("rust")`) in a variable instead.

## 20. Finding by SQL

Two verbs, named for what comes back: `raw::query` returns rows, `raw::execute`
returns the number of rows affected. Both bind parameters and end in a terminal
that takes the executor, like every other call. `bind` takes any column type and also a
`&str` (bound as text). `raw` comes with the prelude, so `raw::query(..)` needs no extra import (it is also
reachable as `loco_orm::raw`).

```rust
# use loco_orm::{prelude::*, raw, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// Rows decode by position into a model or a tuple of column types.
let old: Vec<Book> = raw::query::<Book>("SELECT * FROM books WHERE year_published < ?")
    .bind(1950_i32)
    .all(db).await?;
let top: Option<(String, i64)> = raw::query(
    "SELECT b.title, SUM(li.quantity) AS sold
       FROM books b JOIN line_items li ON li.book_id = b.id
      GROUP BY b.title ORDER BY sold DESC")
    .first(db).await?;
let (total,): (i64,) = raw::query("SELECT COUNT(*) FROM books").one(db).await?;

let touched: u64 = raw::execute("UPDATE books SET views = 0 WHERE year_published < ?")
    .bind(1950_i32)
    .run(db).await?;
# let _ = (old, top, total, touched);
# Ok(()) }
```

`raw::query(text)` is a `RawQuery` with `bind`, `bind_null` and the terminals `all`,
`first` and `one`; `raw::execute(text)` is a `RawExecute` with `bind`, `bind_null`
and `run`. The text is sent as written, with the dialect's own placeholders (`?` on
SQLite, `$1` on PostgreSQL). `run` needs the primary, so it does not compile on a
replica; `raw::query` runs on any executor.

**Portable placeholders.** Call `.portable()` on either builder and write `?` for every
bind: on PostgreSQL each `?` is numbered `$1`, `$2`, ... when the statement runs, so one
text serves both dialects. A `?` inside a quoted string, a quoted identifier or a `--`
comment is left alone, and `??` is a literal `?` (PostgreSQL's JSON operators).

```rust
# use loco_orm::{prelude::*, raw, guide::bookstore::*};
# async fn guide_raw_portable(db: &Db) -> Result<()> {
let n = raw::execute("UPDATE books SET year_published = ? WHERE title = ?")
    .portable()
    .bind(1999_i32)
    .bind("Dune".to_owned())
    .run(db)
    .await?;
# let _ = n;
# Ok(()) }
```

A typed row for a raw query, `#[derive(Row)]` with `raw::query::<T>(..)`, is §354. The block
below reads the same query into a struct and is not compiled (it shows a raw fragment as well):

> Not yet implemented — planned (deferred: raw-typed).
Not built: a typed row for a raw query, `#[derive(Row)]` with `raw::query::<T>(..)`
(the driver reads columns by position and a derive needs its own decode path; the guide's
`raw::query(..).all(db)` answers `ResultRow`s). The block below is the planned shape and is not
compiled:

```rust,ignore
# use loco_orm::{prelude::*, guide::bookstore::*};
#[derive(Row)]
pub struct Bestseller {
    pub title: String,
    pub sold: i64,
}

# async fn run(db: &Db) -> Result<()> {
let rows: Vec<Bestseller> = raw::query::<Bestseller>(
    "SELECT b.title, SUM(li.quantity) AS sold
       FROM books b JOIN line_items li ON li.book_id = b.id
      GROUP BY b.title ORDER BY sold DESC LIMIT ?")
    .bind(10_i64)
    .all(db).await?;

// A raw fragment inside a typed query.
let odd = Book::filter(Cond::raw("books.id % 2 = ?", (1_i64,))).count(db).await?;
# let _ = (rows, odd);
# Ok(()) }
```

Raw SQL runs on the same executors, binds parameters, decodes by position and
returns the same errors. Every escape hatch has `raw` in its name so that a project
can count them.

## 21. Existence of records

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let any = Customer::exists(db).await?;
let has_one = Customer::filter(Customer::id.eq(Id::new(1))).exists(db).await?;
let named = Customer::filter(Customer::first_name.eq("Ryan")).exists(db).await?;
# let _ = (any, has_one, named);
# Ok(()) }
```

`exists` is `SELECT 1 … LIMIT 1`. Rails also offers `any?`, `many?`, `none?`,
`empty?`; they are `exists`, `count > 1`, and `!exists`.

## 22. Calculations

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let customers: i64 = Customer::count(db).await?;
let with_title: i64 = Author::query().select(count_of(Author::title)).one(db).await?;
let surnames: i64 = Customer::query().select(count_distinct(Customer::last_name)).one(db).await?;

let (average, lowest, highest, revenue): (Option<f64>, Option<Decimal>, Option<Decimal>, Option<Decimal>) =
    Order::query()
        .select((avg(Order::total), min(Order::total), max(Order::total), sum(Order::total)))
        .one(db).await?;
# let _ = (customers, with_title, surnames, average, lowest, highest, revenue);
# Ok(()) }
```

When one number is all you want, the query has Rails' own names. Each answers `None`
over no rows, and an `order_by` on the query is ignored:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let revenue: Option<Decimal> = Order::query().sum(Order::total, db).await?;
let cheapest: Option<Decimal> = Order::query().minimum(Order::total, db).await?;
let priciest: Option<Decimal> = Order::query().maximum(Order::total, db).await?;
let mean: Option<f64> = Order::query().average(Order::total, db).await?;
# let _ = (revenue, cheapest, priciest, mean);
# Ok(()) }
```

`average` returns an `f64` (Rails returns a `BigDecimal` for a decimal column); for the exact
value use `avg_decimal` (§37).

`count` is a terminal because it is so common; every other aggregate is an
expression in `select`, so several can share one round trip. An aggregate takes
`.filter(cond)` to count or sum only some of the rows (`FILTER (WHERE …)`), and
`.over(window)` to become a window function: one value per row, computed over the
rows around it, instead of one per group. `row_number()`, `rank()`, `dense_rank()`,
`lag(e)` and `lead(e)` exist only as window functions and are not expressions
until they are given `.over(..)`; their type until then is `WindowFn`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_window(db: &Db) -> Result<()> {
// Conditional aggregates: several counts in one statement.
let (all, unnoted): (i64, i64) = Item::query()
    .select((count(), count().filter(Item::note.is_null())))
    .one(db)
    .await?;

// Each item with its price rank inside its shop.
let ranked: Vec<(Id<Shop>, String, i64)> = Item::query()
    .select((
        Item::shop_id,
        Item::name,
        rank().over(
            Window::new()
                .partition_by(Item::shop_id)
                .order_by(Item::price.desc()),
        ),
    ))
    .all(db)
    .await?;

// A running total, and the price of the item before.
let by_id = Window::new().order_by(Item::id);
let running: Vec<(String, Option<i64>, Option<i32>)> = Item::query()
    .select((
        Item::name,
        sum(Item::price).over(by_id.clone()),
        lag(Item::price).over(by_id),
    ))
    .all(db)
    .await?;

// A moving sum over this row and the one before it.
let moving: Vec<Option<i64>> = Item::query()
    .select(
        sum(Item::price).over(
            Window::new()
                .order_by(Item::id)
                .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
        ),
    )
    .all(db)
    .await?;
# assert_eq!((all, unnoted, ranked.len(), running.len(), moving.len()), (5, 2, 5, 5, 5));
# Ok(()) }
```

A `Window` belongs to the query it is used in: `partition_by` and `order_by` take
what `group_by` and `order_by` take, and a column of a table the query does not read
is a compile error. `Window::new()` alone is `OVER ()`, the whole result. A frame is
`Frame::rows`, `Frame::range` or `Frame::groups` between two `Bound`s —
`UnboundedPreceding`, `Preceding(n)`, `CurrentRow`, `Following(n)`,
`UnboundedFollowing`; with an `order_by` and no frame the databases run from the
start of the partition through the current row. `.filter(..)` comes before
`.over(..)` when both are used. Both dialects render the same SQL. A window function
can be selected and sorted by, but not filtered on: SQL evaluates `WHERE` first, so
filter on it from a CTE or derived table.

## 23. Running EXPLAIN

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let plan: String = Customer::filter(Customer::id.eq(Id::new(1)))
    .join(Customer::orders)
    .explain(db).await?;
println!("{plan}");
# Ok(()) }
```

The text is the database's own and differs between PostgreSQL and SQLite.

## 24. Set operations and common table expressions

Rails reaches these through Arel or SQL strings; here they are typed.

`union`, `union_all`, `intersect` and `except` combine two queries over the same
model; each side keeps its own joins and filters, and the result is an ordinary
`Query<Book>` that can be filtered, ordered, counted and paged. On a `Select` they
combine two selects with the same row type. Combining queries of two models, or
selects of two row types, is a compile error (mismatched types).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let classics = Book::filter(Book::year_published.lt(1950));
let popular = Book::filter(Book::views.gt(10_000));
let either = classics.clone().union(popular.clone()).order_by(Book::title).all(db).await?;
let both = classics.clone().intersect(popular.clone()).count(db).await?;
let only_old = classics.except(popular).all(db).await?;
// On selects: the ids of two kinds of author, duplicates kept.
let ids: Vec<Id<Author>> = Book::query()
    .select(Book::author_id)
    .union_all(Review::query().join(Review::book).select(Book::author_id))
    .all(db)
    .await?;
# let _ = (either, both, only_old, ids);
# Ok(()) }
```

A combination used as it stands is the compound statement itself
(`SELECT … UNION SELECT …`); once the result is filtered, ordered or limited it
becomes a derived table (`SELECT … FROM (… UNION …) AS "books" ORDER BY …`).
A side that has its own `order_by` or `limit` is kept intact (`SELECT * FROM (…)`),
and `a.union(b).intersect(c)` reads left to right on both databases. A set
operation cannot take a row lock or a bulk `delete_all`/`update_all`; those return
`Error::Unsupported`.

A CTE is a model whose rows come from a query. Declare it like any model (its table
need not exist) and build it with `cte`, which takes a `Select` of exactly the
model's field types; `recursive_cte` adds a step that joins the CTE itself
(`WITH RECURSIVE … UNION ALL …`). `with_cte` attaches a CTE to another query so the
query can `join_on` it.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# fn main() {}
#[model(table = "author_totals")]
pub struct AuthorTotal {
    #[key]
    pub author_id: Id<Author>,
    pub books: i64,
}

# async fn run(db: &Db) -> Result<()> {
let totals = Query::<AuthorTotal>::cte(
    Book::query().group_by(Book::author_id).select((Book::author_id, count())),
);
let busy = totals.clone().filter(AuthorTotal::books.ge(3)).all(db).await?;
let authors = Author::query()
    .with_cte(&totals)
    .join_on::<AuthorTotal, _, _>(AuthorTotal::author_id.eq(Author::id))
    .filter(AuthorTotal::books.ge(3))
    .all(db)
    .await?;
# let _ = (busy, authors);
# Ok(()) }
```

`recursive_cte_distinct` is the same with `UNION` in place of `UNION ALL`: a row
the table already holds is not added again, which is what ends a walk over data
that loops back on itself.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String }
#[model(table = "lineage")]
pub struct Lineage {
    #[key]
    pub id: Id<Item>,
    pub parent_id: Option<Id<Item>>,
}

# async fn run(db: &Db) -> Result<()> {
// An item and everything above it.
let line = Query::<Lineage>::recursive_cte_distinct(
    Item::filter(Item::name.eq("Sencha")).select((Item::id, Item::parent_id)),
    |line| {
        line.join_on::<Item, _, _>(Lineage::parent_id.eq(Item::id))
            .select((Item::id, Item::parent_id))
    },
);
// Read the common table by name in a subquery; `with_cte` defines it once.
let above = Item::query()
    .with_cte(&line)
    .filter(Item::id.in_query(Lineage::query().select(Lineage::id)))
    .all(db)
    .await?;
# let _ = above;
# Ok(()) }
```

The `WITH` clause lists the column names only when it has to: a select of plain
columns (or `as_` aliases) that already carry the model's field names renders
`WITH "lineage" AS (…)`, anything else `WITH "author_totals" ("author_id", "books")
AS (…)`.

A CTE model of the wrong shape (`cte` given a select of other types) is a compile
error. The `#[cte]` attribute of the specification, which would also forbid writes
to such a model, is not built (a CTE model that refuses writes needs a marker trait the derive would
emit); today do not call `create` or `delete_all` on a CTE model.

## 25. CASE and concatenation

`case()` builds a `CASE WHEN … THEN … ELSE … END`. Each `when` takes a condition
and a value; the first value fixes the type, and every later one — and the
`otherwise` — must have it. A value is an expression or a plain value.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_case(db: &Db) -> Result<()> {
let bands: Vec<(String, String)> = Item::query()
    .select((
        Item::name,
        case()
            .when(Item::price.lt(50), "cheap")
            .when(Item::price.lt(100), "fair")
            .otherwise("dear"),
    ))
    .all(db)
    .await?;
// Without `otherwise` the value is NULL when no arm matches.
let noted_prices: Vec<Option<i32>> = Item::query()
    .select(case().when(Item::note.is_not_null(), Item::price).end())
    .all(db)
    .await?;
// `concat` joins text expressions and literals with `||`.
let labels: Vec<String> = Item::query()
    .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
    .all(db)
    .await?;
# assert_eq!((bands.len(), noted_prices.len(), labels.len()), (5, 5, 5));
# Ok(()) }
```

A `case()` (a `CaseStart`, then a `Case` once it has a `when`) is finished by
`otherwise(value)` or by `end()`; until then it is not an
expression and cannot be selected. With `otherwise` the result is nullable only if
one of the values is; with `end()` it always is. The finished `CASE` is an ordinary
expression: it can be compared, sorted by, summed (`sum(case().when(c, x).otherwise(0))`)
and aliased. A value of the wrong type (`.when(c, "cheap").otherwise(1)`) does not
compile.

`case_of(operand)` is the form that compares one expression with a list of
candidates (`CASE x WHEN a THEN … WHEN b THEN …`). A candidate is a value or an
expression of the operand's type:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_case_of(db: &Db) -> Result<()> {
let codes: Vec<(String, i32)> = Item::query()
    .select((
        Item::name,
        case_of(Item::name).when("Tea", 1).when("Mug", 2).otherwise(0),
    ))
    .all(db)
    .await?;
// Without `otherwise` the value is NULL when no candidate matches.
let labels: Vec<Option<String>> = Item::query()
    .select(case_of(Item::price).when(40, "forty").end())
    .all(db)
    .await?;
# assert_eq!((codes.len(), labels.len()), (5, 5));
# Ok(()) }
```

The comparison is `=`, so a NULL operand matches no candidate; test for NULL with
`case().when(x.is_null(), ..)`. A candidate of another type
(`case_of(Item::name).when(1, ..)`) does not compile.

`concat` takes a tuple of two to six pieces, each a text expression, a `&str` or a
`String`. As in SQL, the result is NULL when any piece is NULL, and its type says
so: `concat((Item::name, Item::note))` is an `Option<String>`. Wrap a nullable
piece in `coalesce` to keep the text.

## 26. Bitwise operators

Integer expressions (`i16`, `i32`, `i64`) have the bitwise operators as methods of
the `Bits` trait: `bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left` and
`shift_right`. They are methods because `&` and `|` already combine conditions.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_bits(db: &Db) -> Result<()> {
const FRAGILE: i32 = 0b0100;
// The items whose FRAGILE bit is set.
let fragile = Item::filter(Item::flags.bit_and(FRAGILE).eq(FRAGILE))
    .all(db)
    .await?;
// Every bitwise operator is a method on an integer expression.
let bits: Vec<(i32, i32, i32, i32, i32)> = Item::query()
    .select((
        Item::flags.bit_or(FRAGILE),
        Item::flags.bit_xor(FRAGILE),
        Item::flags.bit_not(),
        Item::flags.shift_left(1),
        Item::flags.shift_right(1),
    ))
    .all(db)
    .await?;
# assert_eq!((fragile.len(), bits.len()), (2, 5));
# Ok(()) }
```

The right-hand side is a value or an expression of the same integer type; a shift
count is always an `i32`. The result has the type of the left-hand side, so it
chains (`Item::flags.bit_or(8).bit_and(14)`) and works as a value in a bulk update:
`.change().flags(Item::flags.bit_or(FRAGILE)).update_all(db)` sets the bit in every
matching row. PostgreSQL renders `&`, `|`, `#`, `~`, `<<`, `>>`; SQLite has no XOR
operator and gets `(a | b) - (a & b)`, which is the same number.

## 27. Keys as integers

A key column is an `Id<Model>`, not a number: `Item::id + 1` and `sum(Item::id)` do
not compile, and an `Id<Shop>` cannot be compared with an `Id<Item>`. When the
number itself is wanted, `raw()` (the `RawKey` trait) gives the same column as its
stored type — `i64` unless the model says otherwise. The SQL does not change.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_raw_key(db: &Db) -> Result<()> {
// `Item::id` is an `Id<Item>`; `Item::id.raw()` is the same column as an `i64`.
let (highest, total): (Option<i64>, Option<i64>) = Item::query()
    .select((max(Item::id.raw()), sum(Item::id.raw())))
    .one(db)
    .await?;
// The rows with an even key.
let even = Item::filter(Item::id.raw().bit_and(1).eq(0)).all(db).await?;
# assert!(highest.is_some() && total.is_some() && !even.is_empty());
# Ok(()) }
```

`raw()` works on any expression whose type is an `Id`, foreign keys included, and
keeps its nullability. Going the other way needs no helper: compare a key with
`Id::new(n)`.

## 28. Inserting without reading back

`create` sends `INSERT … RETURNING` and gives the stored record. When the record is
not needed there are two cheaper forms, and both return the number of rows inserted.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_insert_many(db: &Db, shop: &Shop) -> Result<()> {
// One row, without reading it back.
let one = Item::new()
    .shop_id(shop.id)
    .name("Saucer")
    .price(30)
    .flags(0)
    .insert(db)
    .await?;
// Many rows: one statement (on the pool; a long list is chunked inside its own transaction).
let many = db
    .transaction(async |tx| {
        let rows = ["Spoon", "Fork", "Knife"].map(|name| {
            Item::new()
                .shop_id(shop.id)
                .name(name)
                .price(15)
                .flags(0)
        });
        Item::insert_many(rows).run(tx).await
    })
    .await?;
# assert_eq!((one, many), (1, 3));
# Item::filter(Item::price.le(30)).delete_all(db).await?;
# Ok(()) }
```

`insert` exists on a create shape exactly when `create` does: once every required
column is set. `Item::insert_many(rows)` takes any iterator of such shapes — each is
a `NewRow` — and gives an `InsertMany`:

| Method | Result |
|---|---|
| `.run(tx)` | `u64`, the rows inserted |
| `.returning(tx)` | `Vec<Item>`, the stored rows in input order |
| `.on_conflict_ignore()` | rows that would break a unique constraint are skipped (`ON CONFLICT DO NOTHING`) instead of failing the statement; they are not counted and not returned |

Columns a row does not set are left to the database default, and `created_at` and
`updated_at` are filled in as `create` does. Hooks do not run. No rows means no
statement and `Ok(0)`.

The rows go out as `INSERT INTO … VALUES (…), (…), …`. One statement can carry
32,766 binds on SQLite and 65,535 on PostgreSQL, so a long list is split, and so is
a list whose rows set different optional columns (neighbouring rows with the same
columns share a statement). Because that can be several statements, `run` and
`returning` take a transaction or savepoint, not a `Db`: either every row is
inserted or none is.

## 29. Updating and deleting a limited set

`update_all` and `delete_all` work on a query with `order_by`, `limit` and `offset`:
"the three items with the least stock", "the oldest matching row".

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_limited_write(db: &Db) -> Result<()> {
// Restock the three items with the least stock.
let restocked = Item::query()
    .order_by((Item::stock, Item::id))
    .limit(3)
    .change()
    .stock(Item::stock + 10)
    .update_all(db)
    .await?;
// Delete the oldest sold-out item, if there is one.
let removed = Item::filter(Item::stock.eq(0) & Item::price.gt(1000))
    .order_by(Item::id)
    .limit(1)
    .delete_all(db)
    .await?;
# assert_eq!((restocked, removed), (3, 0));
# Item::filter(Item::stock.gt(0)).change().stock(0).update_all(db).await?;
# Ok(()) }
```

Neither PostgreSQL nor a stock SQLite accepts `UPDATE … ORDER BY … LIMIT`, so the
rows are named by key, in one statement on both:

```sql
UPDATE "items" SET "stock" = "items"."stock" + $1
WHERE "items"."id" IN (SELECT "items"."id" FROM "items"
                       ORDER BY "items"."stock" ASC, "items"."id" ASC LIMIT $2)
```

A limit says how many rows are meant, so a limited query needs no filter and no
`.all_rows()`; without a limit the rule of [basics §5.4](basics.md) still holds.
Order by something unique (add the key, as above) or which rows are hit is the
database's choice. The model needs a single-column primary key; a query that is
grouped, `distinct`, a set operation or built on a CTE is refused with
`Error::Unsupported`, because its rows are not rows of the table.

## 30. Array columns (PostgreSQL)

A field of type `Vec<T>` is a PostgreSQL array column. `T` is `bool`, `i16`, `i32`,
`i64`, `f64`, `String` or `Uuid` (`Vec<u8>` is not an array: it is bytes), and
`Option<Vec<T>>` is a nullable one. In a migration the column is
`t.array("tags", |e| { e.text(); })`.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table = "q_tagged")]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub name: String,
    pub tags: Vec<String>,          // text[]
    pub scores: Vec<i32>,           // integer[]
    pub marks: Option<Vec<i64>>,    // bigint[], nullable
}
```

The `Array` trait gives an array expression three operators:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "q_tagged")]
# pub struct Tagged {
#     pub id: Id<Tagged>,
#     pub name: String,
#     pub tags: Vec<String>,
#     pub scores: Vec<i32>,
#     pub marks: Option<Vec<i64>>,
# }
# async fn guide_arrays(db: &Db) -> Result<()> {
let mug = Tagged::new()
    .name("mug")
    .tags(["kitchen", "gift"])
    .scores([4, 5])
    .create(db)
    .await?;
// Every one of these tags.
let gifts = Tagged::filter(Tagged::tags.contains(["gift", "kitchen"]))
    .all(db)
    .await?;
// At least one of these tags.
let either = Tagged::filter(Tagged::tags.overlaps(["garden", "gift"]))
    .count(db)
    .await?;
// One value among the elements.
let fives = Tagged::filter(Tagged::scores.any(5)).count(db).await?;
// The whole array is one value: it is compared and replaced as such.
let mug = mug.change().scores(vec![5, 5, 5]).update(db).await?;
let same = Tagged::filter(Tagged::scores.eq([5, 5, 5])).count(db).await?;
# assert_eq!((gifts.len(), either, fives, same), (1, 1, 1, 1));
# mug.delete(db).await?;
# Ok(()) }
```

| Method | SQL | True when |
|---|---|---|
| `tags.contains(values)` | `tags @> $1` | the array holds every one of the values |
| `tags.overlaps(values)` | `tags && $1` | the array holds at least one of them |
| `tags.any(value)` | `$1 = ANY(tags)` | the value is an element |

An array value is a `Vec<T>`, a slice `&[T]` or an array `[T; N]`; for a text array
also the same of `&str`. The other side of `contains` and `overlaps` may be another
array column. `eq`, `ne`, `is_null` and the setters of `new()` and `change()` work as
for any column. On a `String` column `contains` is still the substring match of §3;
which one is meant follows from the column's type. Elements are never NULL: a
`text[]` holding a NULL element fails to load.

The value travels as one bind in PostgreSQL's text form under a cast,
`CAST($1 AS text[])`, so a text array column should be `text[]` rather than
`varchar(n)[]`.

**SQLite has no arrays.** A model with an array column compiles for both dialects,
and on SQLite every use fails with `Error::Unsupported { feature: "array columns", .. }`
(or `"array operators"`): `db.check_schema::<Tagged>()` at startup, any statement
that binds an array or uses one of the three operators — refused before it is
sent — and reading such a column back. A migration that creates one fails the same
way. An application that must run on both stores the list as `Json<Vec<T>>`
instead.

## 31. Table aliases and self-joins

Rails reaches a second copy of a table through `Arel::Table#alias` or a hand-written
`joins("INNER JOIN items parents ON …")`. Here the alias is a type, declared once:
`alias!(pub Above = Item as "above");` names the table of `Item` a second time.
`join_as` / `left_join_as` join it on a condition, and `Above::col(Item::name)` is
the model's column read through the alias. The alias sits in the query's scope
like a joined model: its columns are nullable after `left_join_as`, and reading it
in a query that has not joined it is a compile error.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String, pub price: i32 }
# async fn guide_alias(db: &Db) -> Result<()> {
alias!(pub Above = Item as "above");

// Every item with the name of the item above it, if there is one.
let rows: Vec<(String, Option<String>)> = Item::query()
    .left_join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
    .order_by(Item::name)
    .select((Item::name, Above::col(Item::name)))
    .all(db)
    .await?;
// Items that cost more than the item above them.
let dearer = Item::query()
    .join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
    .filter(Item::price.gt(Above::col(Item::price)))
    .count(db)
    .await?;
# let _ = (rows, dearer);
# Ok(()) }
```

The first statement is
`SELECT "items"."name", "above"."name" FROM "items" LEFT JOIN "items" AS "above" ON "items"."parent_id" = "above"."id" ORDER BY "items"."name" ASC`.
Two aliases of one table (`Parent`, `Grand`) walk two levels. An alias is joined on
an explicit condition; a relation is not joined under an alias.

## 32. A select as one value, and a select with no table

Rails writes `where("price > (SELECT price FROM items WHERE name = 'Mug')")` as a
string, or builds it in Arel. Here a select of exactly one expression becomes a value
with `.scalar()`: it renders as `(SELECT …)` and is used wherever an expression of
its type is — compared, selected, or assigned in `update_all().set(..)`. The value
is NULL when the select returns no row, so it is nullable; it reads nothing from
the query around it.

`select(..)`, the free function, is a statement with no `FROM`: Arel's
`SelectManager.new.project(..)`. Its values are expressions that read no table of
their own, most often `exists(..)`. A condition read as a value is `Option<bool>`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String, pub price: i32 }
# async fn guide_scalar(db: &Db) -> Result<()> {
// Is there anything over 80? One statement, no table of its own.
let any: Option<bool> = select(exists(Item::filter(Item::price.gt(80))))
    .one(db)
    .await?;
// Items that cost more than the Mug does.
let mug = Item::filter(Item::name.eq("Mug")).select(Item::price);
let dearer = Item::filter(Item::price.gt(mug.scalar())).count(db).await?;
# let _ = (any, dearer);
# Ok(()) }
```

The statements are `SELECT EXISTS(SELECT 1 FROM "items" WHERE "items"."price" > ?) LIMIT 2`
and `SELECT COUNT(*) FROM "items" WHERE "items"."price" > (SELECT "items"."price" FROM "items" WHERE "items"."name" = ?)`.
A select of two expressions has no `scalar`, and `select(Item::name)` does not
compile: a column needs a table. A `f64` *value* is still a type error against an
integer column, as it is between two columns; §33 covers the one case that widens.

## 33. Comparing an integer with a double

`avg(..)` is a `f64`, and Rails compares it with an integer column without a thought:
`where("karma > (SELECT AVG(karma) FROM users)")`. Here the ordering comparisons
(`gt`, `ge`, `lt`, `le`) accept a `f64` *expression*, such as `avg(..)` or a scalar
subquery of one, against an integer column. The database compares them as doubles, so
the statement is the one Rails writes.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub price: i32 }
# async fn guide_widening(db: &Db) -> Result<()> {
// Items dearer than the average price: an integer column against a `f64` subquery.
let average = Item::query().select(avg(Item::price));
let above = Item::filter(Item::price.gt(average.scalar()))
    .count(db)
    .await?;
# let _ = above;
# Ok(()) }
```

The statement is `SELECT COUNT(*) FROM "items" WHERE "items"."price" > (SELECT CAST(AVG("items"."price") AS DOUBLE PRECISION) FROM "items")`.
The widening is for comparisons only. `eq` and `ne` do not take it, a `f64` *value*
(`price.gt(1.5)`) is still a type error, and `update_all().set(..)` and `change()` never
accept a double for an integer column: a double is compared, never stored.

## 34. Insert from a select

Laravel's `insertUsing` and Rails' `insert_all` from a relation copy rows from one query
into a table without bringing them into the program. Here it is
`Model::insert_select(columns, select)`: `columns` is one column of the target model or a
tuple of up to eight, and `select` is a query projected onto one expression per column.
The statement is a single `INSERT INTO … (…) SELECT …`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "drafts")]
# pub struct Draft { pub id: Id<Draft>, pub name: String, pub qty: i32 }
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub qty: i32, pub created_at: Timestamp, pub updated_at: Timestamp }
# async fn guide_insert_select(db: &Db) -> Result<()> {
// Copy every draft with stock into `items`, in one statement.
let copied = Item::insert_select(
    (Item::name, Item::qty),
    Draft::filter(Draft::qty.gt(0)).select((Draft::name, Draft::qty)),
)
.run(db)
.await?;
# let _ = copied;
# Ok(()) }
```

The selected types must be the columns' types exactly, `Option` for a nullable column; a
select that does not fit does not compile. An expression is fine when its type fits
(`upper(Draft::name)`, `Draft::qty + 100`). The managed timestamps the columns do not
name (`created_at`, `updated_at`) are set to the clock's now, as `create` does; columns the
statement does not name keep their database defaults. `run` returns the number of rows
inserted, and a select that can return nothing sends nothing. Hooks and validations do
not run, as with `insert_many`. There is no `on_conflict_ignore`: SQLite would read
`ON CONFLICT` after the `SELECT` as part of a join.

## 35. JSON containment (PostgreSQL)

A `Json<T>` column (`jsonb`) answers "does the stored document contain this fragment":
`contains(Json(doc))` is `@>`. Every key and value of the fragment must be in the
document, recursively, and an array contains the elements of an array.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# use serde_json::json;
# #[model(table = "products")]
# pub struct Product { pub id: Id<Product>, pub name: String, pub metadata: Json<serde_json::Value> }
# async fn guide_json_contains(db: &Db) -> Result<()> {
// Products whose metadata says they are organic and carry the "fair" tag.
let fair = Product::filter(
    Product::metadata.contains(Json(json!({"organic": true, "tags": ["fair"]}))),
)
.select(Product::name)
.all(db)
.await?;
# let _ = fair;
# Ok(()) }
```

The fragment is bound as `jsonb`: `"products"."metadata" @> $1`. It is a `Json<T>` of the
column's own `T`; use `Json<serde_json::Value>` for a column you search by fragments. On
SQLite the use fails with `Error::Unsupported { feature: "jsonb containment", .. }`.

## 36. Distinct aggregates

`sum_distinct(col)` and `avg_distinct(col)` are `sum` and `avg` over the distinct values of
the column (`SUM(DISTINCT ..)`, `AVG(DISTINCT ..)`). Like the other aggregates they are read
with `.select(..).one(&db)`; a select of aggregates only is one row, so it is sent without a
`LIMIT`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_distinct(db: &Db) -> Result<()> {
// Add up each quantity once, however often it was ordered.
let once: Option<i64> = Line::query()
    .select(sum_distinct(Line::qty))
    .one(db)
    .await?;
# let _ = once;
# Ok(()) }
```

Rails' `limit(4).count(:firm_id)` counts the non-NULL values of the first four rows. Select the
column and call `count_values`: the window (`order_by`, `limit`, `offset`) is applied first and
`COUNT(column)` runs over the result. `count` counts the rows of the window, NULLs included.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "lines")]
# pub struct Line { pub id: Id<Line>, pub note: Option<String> }
# async fn guide_count_values(db: &Db) -> Result<()> {
// How many of the first four lines carry a note?
let noted = Line::query()
    .order_by(Line::id)
    .limit(4)
    .select(Line::note)
    .count_values(db)
    .await?;
# let _ = noted;
# Ok(()) }
```

## 37. Exact averages

`avg(col)` is a `f64`. `avg_decimal(col)` is Rails' `average` of an integer or decimal
column: a `Decimal`, `AVG(col)` sent as written, `None` over no rows. PostgreSQL averages in
`NUMERIC`; SQLite averages in floating point, so there the decimal is the float's shortest
text (`3.5`).

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_avg_decimal(db: &Db) -> Result<()> {
let mean: Option<Decimal> = Line::query().select(avg_decimal(Line::qty)).one(db).await?;
# let _ = mean;
# Ok(()) }
```

## 38. The nth row

`first(db)` and `last(db)` read one end of the table. `nth(i, db)` is the row `i` places from
the start (`nth(0)` is `first`), and `nth_last(i, db)` the row `i` places from the end
(`nth_last(0)` is `last`). They are Rails' `second` to `fifth` and `second_to_last`,
`third_to_last`; the order is the query's, or the primary key when it has none. `first_n(n, db)`
and `last_n(n, db)` read the first or last `n` rows, in the order the query returns them.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_nth(db: &Db) -> Result<()> {
let second: Option<Line> = Line::query().nth(1, db).await?;
let second_to_last: Option<Line> = Line::query().nth_last(1, db).await?;
let newest_three: Vec<Line> = Line::query().last_n(3, db).await?;
# let _ = (second, second_to_last, newest_three);
# Ok(()) }
```

## 39. Is there a row past the offset?

`exists(db)` asks whether the query returns a row at all, offset included. With `distinct()` and
an `offset`, it counts whole distinct rows (Rails' `exists?` over `left_joins(..).distinct`),
so a join that repeats a record does not make a second one appear.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop> }
# async fn guide_exists_page(db: &Db) -> Result<()> {
let shops = || Shop::query().left_join(Shop::items).distinct();
let has_second: bool = shops().offset(1).exists(db).await?;
# let _ = has_second;
# Ok(()) }
```

## 40. Through, nested joins, grouping over a join

A `through` relation reaches across a join model; `join` follows every link, and
`join(A::b).join(B::c)` chains. `group_by` takes a column of any joined table, and a
grouped select can ask `exists` whether a group survives its `HAVING`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table = "g40_shops")]
# #[has_many(items: Item, dependent = delete_all)]
# #[has_many(sales: Sale, through = items, source = sales)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "g40_items")]
# #[belongs_to(shop: Shop)]
# #[has_many(sales: Sale)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# #[model(table = "g40_sales")]
# #[belongs_to(item: Item)]
# pub struct Sale { pub id: Id<Sale>, pub item_id: Id<Item>, pub amount: i64 }
# async fn guide_through(db: &Db) -> Result<()> {
// Every sale of a shop, without naming the items.
let sales_of_north = Shop::query()
    .join(Shop::sales)
    .filter(Shop::name.eq("North"))
    .select(Sale::amount)
    .all(db)
    .await?;
// The same chain written link by link, and grouped by a joined column.
let per_item: Vec<(String, i64)> = Shop::query()
    .join(Shop::items)
    .join(Item::sales)
    .group_by(Item::name)
    .select((Item::name, count()))
    .all(db)
    .await?;
// Is any item sold more than twice?
let busy = Item::query()
    .join(Item::sales)
    .group_by(Item::name)
    .having(count().gt(2))
    .select((Item::name, count()))
    .exists(db)
    .await?;
# let _ = (sales_of_north, per_item, busy);
# Ok(()) }
```

## 41. Checking a record before it is written

`#[validate(..)]` on a field adds a rule that runs before the statement. A failed create or
update answers `Error::Validation` and sends nothing; `validate()` checks without writing, and
`skip_validation()` is Rails' `save(validate: false)`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "posts")]
# pub struct Post {
#     pub id: Id<Post>,
#     #[validate(presence, length(min = 3, max = 10))]
#     pub title: String,
# }
# async fn guide_validate(db: &Db) -> Result<()> {
assert!(Post::new().title("ab").validate().is_err());
assert!(Post::new().title("hello").validate().is_ok());
Post::new().title("ab").skip_validation().create(db).await?;
# Ok(()) }
```

## 42. A has_one through a polymorphic join

`has_one … through` takes `source_type` like `has_many` does: the join model's
polymorphic reference is read as one declared target, and `related`, `join`, `exists`
and `.with` all follow it.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g41_members")]
# pub struct Member { pub id: Id<Member>, pub name: String }
# #[model(table = "g41_banners")]
# pub struct Banner { pub id: Id<Banner>, pub label: String }
# #[model(table = "g41_clubs")]
# #[has_one(sponsor: Sponsor)]
# #[has_one(sponsored_member: Member, through = sponsor, source = sponsorable, source_type = Member)]
# #[has_one(sponsored_banner: Banner, through = sponsor, source = sponsorable, source_type = Banner)]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table = "g41_sponsors")]
# #[belongs_to(club: Club)]
# pub struct Sponsor {
#     pub id: Id<Sponsor>,
#     pub club_id: Id<Club>,
#     #[morph_to(Member, Banner)]
#     pub sponsorable: Sponsorable,
# }
# async fn guide_has_one_through_source_type(db: &Db, club: &Club) -> Result<()> {
// The member behind the club's sponsor, never a banner.
let member = club.related(Club::sponsored_member).first(db).await?;
// Clubs sponsored by a banner, and the preload of the member.
let banner_clubs = Club::filter(Club::sponsored_banner.exists()).all(db).await?;
let clubs = Club::query().with(Club::sponsored_member).all(db).await?;
# let _ = (member, banner_clubs, clubs);
# Ok(()) }
```

## 43. Association scopes, many-to-many, dependent through, nested through

A relation can carry a typed scope. It is a closure or a named function over the target's query,
and it applies wherever the relation is read: `related`, `.with`, `join` (in the `ON`),
`exists` and `dependent`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g43_authors")]
# #[has_many(posts: Post)]
# #[has_many(live_posts: Post, scope = Post::only_live)]
# #[has_many(recent_posts: Post, scope = |q| q.order_by(Post::id.desc()))]
# #[has_many(taggings: Tagging, through = posts, source = taggings)]
# #[has_many(tags: Tag, through = posts, source = tags)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "g43_posts")]
# #[belongs_to(author: Author)]
# #[has_many(taggings: Tagging, as = taggable)]
# #[has_many(tags: Tag, through = taggings, source = tag)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub live: bool }
# impl Post { pub fn only_live(q: Query<Self>) -> Query<Self> { q.filter(Post::live.eq(true)) } }
# #[model(table = "g43_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table = "g43_taggings")]
# #[belongs_to(tag: Tag)]
# pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Id<Tag>,
#     #[morph_to(Post)]
#     pub taggable: Taggable,
# }
# async fn guide_scopes(db: &Db, ann: &Author) -> Result<()> {
let live = ann.related(Author::live_posts).all(db).await?;
let authors = Author::query().with(Author::recent_posts).all(db).await?;
// A left join keeps authors with no live post: the scope is in the `ON`.
let any_live: Vec<String> = Author::query().left_join(Author::live_posts).select(Author::name).all(db).await?;
// A `through` over a `through` over a polymorphic `as`: one statement.
let tags = ann.related(Author::tags).all(db).await?;
let cooking = Author::query().join(Author::tags).filter(Tag::name.eq("cooking")).all(db).await?;
# let _ = (live, authors, any_live, tags, cooking);
# Ok(()) }
```

`has_and_belongs_to_many` names its join table by a string and has no join model. `attach` and
`detach` write the join rows, and deleting a record deletes its own join rows.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g43_students")]
# #[has_and_belongs_to_many(courses: Course, join_table = "g43_courses_students")]
# pub struct Student { pub id: Id<Student>, pub name: String }
# #[model(table = "g43_courses")]
# #[has_and_belongs_to_many(students: Student, join_table = "g43_courses_students")]
# pub struct Course { pub id: Id<Course>, pub title: String }
# async fn guide_habtm(db: &Db, ann: &Student, math: &Course) -> Result<()> {
ann.assoc(Student::courses).push(math, db).await?;
let courses = ann.related(Student::courses).all(db).await?;
let taking: Vec<String> = Student::query().join(Student::courses).select(Course::title).all(db).await?;
ann.assoc(Student::courses).delete(math, db).await?;
# let _ = (courses, taking);
# Ok(()) }
```

`dependent` on a `has_many … through` removes the join rows that reach the targets (never the
targets): `has_many(patients: Patient, through = appointments, source = patient, dependent = delete_all)`.

## 44. Dependents and counter caches across a relation

`Query::delete_all` is one DELETE: no hooks and no counter caches. A record's `delete` runs its `before_delete` hook, its `dependent` children and its counter caches. A foreign key update moves the counter cache from the old parent to the new one.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "topics")]
# #[has_many(replies: Reply, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Topic { pub id: Id<Topic>, #[column(default)] pub replies_count: i32 }
# #[model(table = "replies")]
# #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Reply { pub id: Id<Reply>, pub parent_id: Id<Topic> }
# #[model(table = "cars")]
# #[has_many(funky_bulbs: FunkyBulb, foreign_key = car_id)]
# pub struct Car { pub id: Id<Car> }
# #[model(table = "funky_bulbs")]
# pub struct FunkyBulb { pub id: Id<FunkyBulb>, pub car_id: Option<Id<Car>> }
# async fn run(db: &Db) -> Result<()> {
# let car: Car = any();
# let reply: Reply = any();
# let other: Topic = any();
# let tx = db.begin().await?;
// One DELETE, the FunkyBulb hook never runs.
let n = car.related(Car::funky_bulbs).delete_all(&tx).await?;
// Moving a reply moves `replies_count` from the old topic to the new one.
reply.change().parent_id(other.id).update(&tx).await?;
// A belongs_to without `counter_cache` leaves the parent's `*_count` column alone.
# Ok(()) }
```

## 45. Unique values and validation contexts

`#[validate(unique)]` asks the database whether another row holds the value. The query runs
on the write's own executor, so inside its transaction, and an update leaves the record itself
out. `unique(scope = org)` or `unique(scope = (org, kind))` narrows it to rows that agree on
the scope columns, `unique(case_insensitive)` compares `LOWER(..)` on both sides, and
`unique(allow_null)` skips a `None`. A taken value is `ErrorKind::Taken`
("has already been taken"). `validate()` stays synchronous and skips `unique`;
`validate_with(&db)` is the same check with the queries.

`on = create`, `on = update` or `on = import` limits a rule to a context. A write runs the
rules without `on`, plus the ones of its context: `create` for an insert, `update` for an
update. `.context(UserContext::Import)` adds a named one (Rails `valid?(:import)`).

```rust
# fn main() {}
# use loco_orm::error::ErrorKind;
# use loco_orm::prelude::*;
# #[model(table = "v1_users")]
# pub struct User {
#     pub id: Id<User>,
#     #[validate(unique)]
#     pub email: String,
#     pub org: i64,
#     #[validate(unique(scope = org))]
#     pub handle: String,
#     #[validate(unique(case_insensitive))]
#     pub nick: String,
#     #[validate(unique(allow_null))]
#     pub code: Option<String>,
#     #[validate(presence, on = create)]
#     pub password: Option<String>,
#     #[validate(presence, on = update)]
#     pub note: Option<String>,
#     #[validate(presence, on = import)]
#     pub source: Option<String>,
#     #[validate(unique(scope = (org, handle), message = "is taken here"))]
#     pub badge: Option<String>,
# }
# fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
#     match error {
#         Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
#         other => panic!("expected a validation error, got {other}"),
#     }
# }
# macro_rules! user {
#     ($email:expr) => {
#         User::new().email($email).org(1).handle($email).nick($email).password("secret")
#     };
# }
# async fn guide_unique_and_contexts(db: &Db) -> Result<()> {
let ann = user!("ann@example.com").create(db).await?;
// A second row with the same email is `taken`, and nothing is inserted.
let dup = user!("ann@example.com").create(db).await.unwrap_err();
assert_eq!(kinds(&dup, User::email), vec![ErrorKind::Taken]);
// Updating the record itself does not count its own row.
ann.clone().change().email("ann@example.com").update(db).await?;
// `on = update` runs only on an update.
let no_note = ann.clone().change().note(" ").update(db).await;
assert_eq!(kinds(&no_note.unwrap_err(), User::note), vec![ErrorKind::Blank]);
# Ok(()) }
```

An update checks the columns it sets, so a rule on an unchanged column does not run; the one
exception is `unique`, which looks again when a scope column changed or the value is `NULL`.

## 46. Preloading through a has_one, and a missing owner

`includes(author: :posts)` over a `has_one` is a nested `.with(..)`: one statement per level, and the loaded accessors read without a query.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g46_addressed_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct AddressedAuthor { pub id: Id<AddressedAuthor>, pub name: String }
# #[model(table = "g46_posts")]
# #[belongs_to(author: AddressedAuthor)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<AddressedAuthor>, pub title: String }
# #[model(table = "g46_author_addresses")]
# #[belongs_to(author: AddressedAuthor)]
# pub struct AuthorAddress { pub id: Id<AuthorAddress>, pub author_id: Id<AddressedAuthor>, pub city: String }
# async fn run(tx: &Transaction<'_>) -> Result<()> {
let address = AuthorAddress::query()
    .with(AuthorAddress::author.with(AddressedAuthor::posts))
    .find(1, tx)
    .await?;
let posts = address.author().posts().len();
# let _ = posts;
# Ok(()) }
```

A `belongs_to` whose key points at no row preloads to `None`, and `through` over it preloads to an empty slice; neither runs a further statement.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g46_firms")]
# #[has_many(accounts: Account)]
# pub struct Firm { pub id: Id<Firm>, pub name: String }
# #[model(table = "g46_accounts")]
# #[belongs_to(firm: Firm)]
# pub struct Account { pub id: Id<Account>, pub firm_id: Id<Firm> }
# #[model(table = "g46_clients")]
# #[belongs_to(firm: Firm)]
# #[has_many(accounts: Account, through = firm, source = accounts)]
# pub struct Client { pub id: Id<Client>, pub firm_id: Id<Firm> }
# async fn run(tx: &Transaction<'_>, id: Id<Client>) -> Result<()> {
let client = Client::query().with(Client::accounts).find(id, tx).await?;
assert!(client.accounts().is_empty());
# Ok(()) }
```

## 47. Stamps, quiet writes, returned keys and schema tables

A model may carry several managed stamps (`updated_at` and `updated_on`, a `Date` is fine);
an upsert moves them only when a written value changed. `.no_touch()` is Rails'
`save(touch: false)`, `returning_keys` answers the keys an `insert_many` stored, and a
table named `schema.t` is quoted one part at a time.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g43_gadgets")]
# pub struct Gadget {
#     pub id: Id<Gadget, i32>,
#     pub name: String,
#     #[timestamp(created)]
#     pub created_at: Option<NaiveDateTime>,
#     #[timestamp(updated)]
#     pub updated_at: Option<NaiveDateTime>,
#     #[timestamp(updated)]
#     pub updated_on: Option<Date>,
# }
# #[model(table = "public.g43_ledgers")]
# pub struct Ledger { pub id: Id<Ledger, i32>, pub name: String }
# async fn guide_stamps(gadget: Gadget, tx: &Transaction<'_>) -> Result<()> {
// Both `updated` stamps are left as they are.
let quiet = gadget.change().name("fan").no_touch().update(tx).await?;
// The keys, and nothing else, come back: `INSERT … RETURNING "id"`.
let keys = Gadget::insert_many([Gadget::new().name("a"), Gadget::new().name("b")])
    .returning_keys(tx)
    .await?;
// `FROM "public"."g43_ledgers"`.
let ledgers = Ledger::query().all(tx).await?;
# let _ = (quiet, keys, ledgers);
# Ok(()) }
```

## 48. Reading the other side without a query: inverse_of

`inverse_of = relation` names the relation on the other model that points back. Rows loaded
through the relation then carry the row they came from, and `comment.post()` reads it from
memory: no statement is sent for it.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g48_posts")]
# #[has_many(comments: Comment, inverse_of = post)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table = "g48_comments")]
# #[belongs_to(post: Post, inverse_of = comments)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn guide_inverse_of(db: &Db) -> Result<()> {
let posts = Post::query().with(Post::comments).all(db).await?;
for post in &posts {
    for comment in post.comments() {
        // The same title, and no third statement.
        assert_eq!(comment.post().title, post.title);
    }
}
# Ok(()) }
```

Only an inverse that reaches one row is filled: a `belongs_to` or `has_one` read back from a
`has_many` or `has_one`. The other way round (`comment.post()` then `post.comments()`) is
declared and introspectable (`has_inverse(Comment::post)`) but not filled, as in Rails
without `has_many_inversing`. The slot and a `.with(..)` of the same relation on one query
are ambiguous; ask for one of them.

## 49. Association writers

`record.assoc(Rel)` answers the writer proxy of a relation (Rails `post.comments.create`,
`author.profile = ..`). It is explicit in the connection and never loads anything: each call
is its own statement, in one transaction when it is more than one. The connection is the
last argument of every writer, as everywhere in loco-orm.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "w1g_authors")]
# #[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "w1g_books")]
# #[belongs_to(author: Author)]
# #[has_many(taggings: Tagging, foreign_key = book_id)]
# #[has_many(tags: Tag, through = taggings)]
# pub struct Book { pub id: Id<Book>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table = "w1g_taggings")]
# #[belongs_to(book: Book)]
# #[belongs_to(tag: Tag)]
# pub struct Tagging { pub id: Id<Tagging>, pub book_id: Id<Book>, pub tag_id: Id<Tag> }
# #[model(table = "w1g_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# async fn guide_assoc(db: &Db) -> Result<()> {
let author = Author::new().name("Dee").create(db).await?;
// `author.books.create(title: ..)`: the key of the owner is filled in.
let book = author.assoc(Author::books).create(Book::new().title("Typed"), db).await?;
// `book.tags.create(..)` through the join model: the tag, then its join row.
let tag = book.assoc(Book::tags).create(Tag::new().name("new"), db).await?;
// `author.books.clear`: `dependent: :nullify` sets the key to NULL.
author.assoc(Author::books).clear(db).await?;
# let _ = tag; Ok(()) }
```

- `has_many`: `build` (no statement), `create`, `push` (`<<`), `delete`, `clear`,
  `delete_all(how, db)`, `replace` (`=`), `set_ids` (`_ids=`). `replace` and `set_ids` answer how
  many children were added; read the collection with `related` afterwards. To destroy a child
  with its callbacks write `child.delete(db)` (unlike the old proxy `destroy`, it does not check that
  the child is this owner's, and it runs outside the proxy's transaction). `delete` follows `dependent`
  (nothing: the key is nulled; `delete`: row by row; `delete_all`: one statement);
  `destroy` always runs each row's own delete with its hooks. `clear` is `delete_all`:
  a `delete` or `delete_all` relation deletes, any other nulls the key.
- `has_one`: `create` (insert, then the old row goes by `dependent`), `set` (the old row goes,
  then the new one takes the key), `clear`.
- `belongs_to`: `set`, `create` and, for an optional key, `clear`; each answers the updated owner.
- `has_many … through`: `create`, `push`, `delete`, `destroy`, `clear`, `replace`, `set_ids`
  over the join model (keyed or keyless); `delete` removes the join rows. `has_one … through`:
  `set` updates the join row, `create`, `clear`.
- A new child need not carry the key: the key is injected and any other required column it
  lacks is the database's `NotNullViolation`. Counter caches and touches of the child's own
  `belongs_to` run as for a plain write.

## 50. Default scope, `unscoped` and `unscope`

A model names its default scope, a plain function from query to query, in `#[model(..)]`.
Every select, `count`, `update_all`, `delete_all`, association load and preload starts from
it; several `default_scope = f` apply in the order written. `default_scope_all_queries = f`
(Rails `all_queries: true`) also scopes a record's own update, delete and `reload`. The
equality conditions of a scope are the default values of a new row, as in Rails.

`Model::unscoped()` is a query without the scope. `.unscope(..)` removes part of what the
query holds, the scope's included: a `Clause` (`Where`, `Order`, `Limit`, `Offset`,
`Distinct`, `Lock`, `Having`), a column (every condition on it), or a tuple of up to four
of these. `unscope_joins()` and `unscope_loads()` drop the joins and the preloads.
`Query::raw()` is the query the scope never touches.

```rust,ignore
#[model(table = "notes", default_scope = live, default_scope = by_title)]
pub struct Note { /* .. */ }

fn live(q: Query<Note>) -> Query<Note> { q.filter(Note::archived.eq(false)) }
fn by_title(q: Query<Note>) -> Query<Note> { q.order_by(Note::title.asc()) }

let shown = Note::query().all(db).await?;                          // live, by title
let every = Note::unscoped().count(db).await?;                     // all rows
let old = Note::query().unscope(Note::archived).all(db).await?;    // by title, no `archived`
let free = Note::query().unscope(Clause::Order).all(db).await?;    // live, unordered
```

## 51. Autosave: saving a record with what it owns

Rails' `post.comments.build(..); post.save` has no counterpart that hides state in the
parent. Here the caller attaches what is to be saved to a `Graph`: `has_one`, `has_many` and
`belongs_to` are checked against the relation's kind. A save runs in one transaction (a pool
opens it): the `belongs_to` targets first, their key going into the record's write, then the
record, then the children with its key. Only what was attached is touched; nothing is loaded.

A relation's `autosave` says how much of an attachment is saved: written without it, only new
records (a create shape or a nested `Graph`); `autosave`, also the changes of a stored record
(`Graph::update(..)`) and a `Destroy(record)`; `autosave = false`, nothing. `validate` /
`validate = false` decide whether the attached records' rules count (default: a `has_many`, or
any relation with `autosave`).

`graph.validate()` (and the start of `save`) checks the rules before any statement. A failure
is filed on the record: `errors.on_assoc(Captain::ship, Ship::name)` with `autosave`
(`on_assoc_at(rel, i, col)` after `.index_errors()`), `errors.on_relation(rel)` (`is invalid`)
without it. A record queued with `Destroy` is not validated. `.skip_validation()` is
`save(validate: false)`.

```rust,ignore
let hook = Graph::create(Captain::new().name("Hook"))
    .has_one(Captain::ship, Ship::new().name("Jolly Roger"))
    .has_many(Captain::birds, Bird::new().name("Polly").color("green"))
    .save(db)
    .await?;
Graph::of(&hook)
    .has_one(Captain::ship, Graph::update(ship.change().name("Black Pearl")))
    .has_many(Captain::birds, Destroy(polly))
    .save(db)
    .await?;
```

## 52. Collection operations: reading, batching, a loaded collection

`record.assoc(Rel)` keeps the reads that need the owner's key (`load`, `contains`, `ids`,
`collection`) and the writes `first_or_create`, `find_or_create_by`, `delete_all`. Every other
read of a collection (`count`, `exists`, `first`, `last`, `find_each`, ..) is a query:
`post.related(Post::comments).count(&db)`. Everything takes the connection last and runs one
statement; **nothing is loaded, cached or counted behind your back**. When you want the rows in
memory, say so: `load(&db)` answers a `Collection<R>` value.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "c1g_authors")]
# #[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "c1g_books")]
# #[belongs_to(author: Author)]
# pub struct Book { pub id: Id<Book>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn guide_collection(db: &Db) -> Result<()> {
let author = Author::new().name("Guide").create(db).await?;
let books = author.assoc(Author::books);
books.create(Book::new().title("One"), db).await?;

let n = author.related(Author::books).count(db).await?;   // `size` of an unloaded collection: a COUNT
let any = author.related(Author::books).exists(db).await?; // `any?` / `exists?`
let ids = books.ids(db).await?;                // `book_ids`
let (first, _created) = books.first_or_create(Book::new().title("Fallback"), db).await?;
let (made, _created) = books.find_or_create_by(Book::title.eq("Two"), Book::new().title("Two"), db).await?;
let inside = books.contains(&made, db).await?; // `include?`: one SELECT by key within the owner

// A loaded collection is a value, a snapshot: it never refreshes itself.
let mut loaded = books.load(db).await?;        // `load_target`
loaded.append(books.create(Book::new().title("Three"), db).await?);
let size = loaded.size(db).await?;             // from memory: no statement
loaded.reset();                                // `reset`: forget the rows
let again = loaded.reload(db).await?.len();    // `reload`: read them again

// Batches walk the primary key, `batch_size` rows per statement.
author.related(Author::books).find_each(100, db, async |book: Book| { let _ = book.title; Ok(()) }).await?;
author.related(Author::books).find_in_batches(100, db, async |rows: Vec<Book>| { let _ = rows.len(); Ok(()) }).await?;

// `delete_all(:destroy)`: the strategy is an argument, whatever `dependent` says.
books.delete_all(Dependent::Delete, db).await?;
# let _ = (n, any, ids, first, inside, size, again); Ok(()) }
```

- **Reads** on `has_many`, `has_many … through` and habtm proxies: `load`, `collection`,
  `contains`, `ids`; the rest is `record.related(Rel)` (`count`, `exists`, `first`, `last`,
  `first_n`, `last_n`, `find_each`, `find_in_batches`). `Query::find_each` / `find_in_batches`
  exist on every keyed query: key
  order, `WHERE key > last LIMIT n` per batch, the query's own order ignored (Rails does the same).
- **`Collection<R>`**: `is_loaded`, `len`, `is_empty`, `iter`, `first`, `last`, `contains`, `ids`,
  `size(db)` (memory when loaded, a `COUNT` otherwise), `load(db)`, `reload(db)`, `reset`,
  `append` and `remove` (keep the snapshot in step with a write you just made), `into_vec`.
  `proxy.collection()` is a `Collection` with nothing read, which is what Rails' `loaded?` asks about.
- **Writes added**: `first_or_create(new, db)`, `find_or_create_by(condition, new, db)` (the
  condition is a typed filter, the shape is separate; both answer `(row, created)`),
  `delete_all(Dependent::.., db)`. The through and habtm proxies have `first_or_create` and
  `find_or_create_by`; the through proxy `delete_all` over the join rows.
- **Not provided**: Rails' unsaved-record state (`build` on an unsaved owner, a "dirty target",
  `new_record?` owners, `assert_same` on a cached target) and per-proxy caches (`ids` memoised, a
  `has_one` that remembers `nil`). A typed draft is not an unsaved record (D93).

## 53. Single-table inheritance

Several models can share one table. The class names Rails stores in `type` are a closed
`#[db_enum]`; the base model keeps the column as an `Option` of it, and each subtype is a model
over the same table that names its own kind and its descendants'. A subtype's every query,
`unscoped()` and association load included, adds `WHERE kind IN (..)`; its create writes its own
kind. `becomes` reads a row as a sibling, and a `#[sti_enum]` family says what a base row is.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[db_enum]
pub enum Kind { #[stored("Dog")] Dog, #[stored("Puppy")] Puppy, #[stored("Cat")] Cat }

#[model(table = "animals", sti(column = kind))]
pub struct Animal { pub id: Id<Animal>, pub kind: Option<Kind>, pub name: String }

#[model(table = "animals", sti(column = kind, kinds = [Kind::Dog, Kind::Puppy]))]
pub struct Dog { pub id: Id<Dog>, pub kind: Kind, pub name: String }

#[model(table = "animals", sti(column = kind, kinds = [Kind::Puppy]))]
pub struct Puppy { pub id: Id<Puppy>, pub kind: Kind, pub name: String }

#[model(table = "animals", sti(column = kind, kinds = [Kind::Cat]))]
pub struct Cat { pub id: Id<Cat>, pub kind: Kind, pub name: String }

#[sti_enum(base = Animal, kind = Kind, column = kind)]
pub enum AnyAnimal { #[base] Animal(Animal), Dog(Dog), Puppy(Puppy), Cat(Cat) }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let rex = Dog::new().name("Rex").create(db).await?;          // kind = 'Dog'
let dogs = Dog::query().count(db).await?;                    // WHERE kind IN ('Dog', 'Puppy')
let all = AnyAnimal::all(Animal::query(), db).await?;        // each row as its subtype
let cat: Cat = rex.becomes()?;                               // keeps kind = 'Dog' (Rails becomes)
let cat: Cat = rex.becomes_as()?;                            // kind = 'Cat' (becomes!)
# Ok(()) }
```

`rex.becomes_as_changes::<Cat>()?` is `becomes!` with its change tracking (D445): the `Cat` still holds
`kind = 'Dog'` as the stored value and `kind = 'Cat'` is pending, so `attribute_change(Cat::kind)` reads
`(Dog, Cat)` (Rails `cat.kind_change`).

A base with `sti(column = kind, default = Kind::Dog)` starts a create that names no kind as a `Dog`
(Rails' `inheritance_column` default, D455); an explicit kind, `kind(None)` included, wins.

A discriminator the family does not know is `Error::Decode`, not a panic; `Dog::query()` never
selects it. The tested version is `guide_sti` in `loco-orm/tests/t2_features.rs`.

## 54. Merging queries

`merge` combines two queries over the same model the way Rails does. Conditions are
`AND`ed, except that a condition of the other query replaces the earlier conditions on the
same column: `where(score: 1).merge(where(score: 2))` reads `score = 2` (Rails 7+). A
condition that mixes columns, such as an `OR` over two of them, never replaces anything.
Orders add up (a `reorder` in the other query replaces them), `limit` and `offset` of the
other query win, and joins, groups, `distinct`, row locks and loaded relations add up. A
`Query` always reads its model's columns, so a select list is not merged.

```rust,ignore
// later equality wins; the order of the left query stays
let merged = Note::filter(Note::score.in_list([1, 2]))
    .order_by(Note::id.asc())
    .merge(Note::filter(Note::score.eq(2)));

// the same replacement, written on one query
let again = Note::filter(Note::score.eq(1)).rewhere(Note::score.eq(9));

// a scope of a joined model
let bobs = Note::query()
    .join(Note::writer)
    .merge_joined(Writer::filter(Writer::name.eq("Bob")))
    .all(db)
    .await?;
```

`merge_joined` takes a query of a model that is already in this query's scope (a join); its
conditions, order and joins come along, its loaded relations do not. `merge_none(&other)`
carries only emptiness over: a `none` of any model empties this query. The scope type stays
that of the left query: tables the merged query joins are in the statement, not in the type.

`only([Clause::Where, Clause::Order])` keeps those clauses and drops the rest. `and(other)`
and `or(other)` take another query over the model; they must differ only in their
conditions (an empty order or group on the right is fine), else the query returns
`Error::Configuration("Relation passed to #or must be structurally compatible. Incompatible
values: [:order]")` when it runs. The terms both sides share stay outside the `OR`.

Not provided: hash and proc arguments (`merge(where: ..)`), `merge(nil)` (does not compile),
merging a `from` clause, annotations or raw-SQL order terms, and aliasing a table that both
queries join (a table is joined once).

## 55. The query cache

`db.cached(async |db| { .. })` runs a block with a cache over the executor (Rails'
`Model.cache { }`). A read repeated inside the block is answered from memory and sends no
statement; any write through the same handle empties the cache first; a transaction block
that fails empties it too. The cache is the handle the block receives, not a thread or task:
a statement sent on `db` itself, or on another connection, is invisible to it.

```rust,ignore
db.cached(async |db| {
    let first = Note::query().filter(Note::title.eq("a")).all(db).await?;
    let again = Note::query().filter(Note::title.eq("a")).all(db).await?; // no statement
    assert_eq!(db.stats(), CacheStats { hits: 1, misses: 1, clears: 0, size: 1 });
    Note::new().title("b").create(db).await?;                             // empties it
    Ok::<_, Error>(())
}).await?;
```

For a cache that outlives one block (a request, a test) make it with `Cached::new(&db)` (or
`Cached::with_capacity(&db, n)`; the default keeps 100 statements and drops the least recently
used) and end it with `cache.finish()`. `cache.uncached(..)` reads past the cache while writes
still empty it; `cache.uncached_clean(..)` leaves it alone; `cache.cached(..)` inside turns it
back on. `Query::skip_query_cache()` bypasses the cache for one query and what it preloads. A
`FOR UPDATE` read is never cached. `cache.stats()` counts hits, misses and clears, and
`cache.on_hit(|hit| ..)` sees each read that was answered from memory. A multi-statement write
needs a transaction: `cache.transaction(async |tx| ..)` hands the block a cached view of it.

## 56. Looking at the schema: `db.schema()`

`db.schema()` (any executor: a pool, a transaction, a connection; the `Reflect` trait is in
the prelude) reads what the database says about a table: Rails' `connection.columns`,
`indexes`, `foreign_keys`, `table_exists?` and friends, returned as typed values. It is for
migrations, tests and tooling that look at a table the program did not declare; a model's
structure still comes from its `#[model]` struct, and table and column names are plain
strings in the `&str` forms because such a table is, by definition, not in the program; for a
table you declared, `columns_of::<Post>()`, `indexes_of::<Post>()`, `column_exists_of(Post::title)`
and the other `*_of` forms take the model and typed columns.

```rust,ignore
let schema = db.schema();
if schema.table_exists("authors").await? {
    let name = schema.column("authors", "name").await?.unwrap();
    assert_eq!(name.ty, DbColumnType::String);      // varchar / character varying
    assert_eq!(name.limit, Some(40));
    assert!(!name.null);
    assert_eq!(name.default_text(), Some("anon"));  // the literal, no quotes or cast
    assert_eq!(schema.primary_key("authors").await?, ["id"]);
}
let books = schema.indexes("books").await?;        // name, columns, unique, where_clause
let keys = schema.foreign_keys("books").await?;    // columns, primary_keys, on_delete, deferrable
let checks = schema.check_constraints("books").await?;
```

`columns` returns `DbColumn { name, sql_type, ty, null, default, limit, precision, scale,
primary_key, auto_increment, comment, .. }` in table order. A default is a
`DbDefault::Literal` (`'hello'`, `7`, `true`) or a `DbDefault::Expression` (`now()`,
`nextval(..)`). `tables`, `views`, `view_exists`, `data_source_exists`, `column_exists`,
`index_exists(table, &[cols])`, `index_named`, `foreign_key_exists`,
`foreign_key_exists_on(table, column)`, `foreign_key_name_exists`, `check_constraint_name_exists` and
`unique_constraints` (PostgreSQL) answer the `..exists?` questions. SQLite has no catalog for
unique constraints (they are indexes) and reports a foreign key's name only when the table was
created with one. `unique_constraints` also reports `nulls_not_distinct` (PostgreSQL 15+) and a
check's `validated`; a check added with `add_check_not_valid` is validated later by
`validate_check` (PostgreSQL). A binary column's default reads back as the bytes' text.

`table(name)` reads everything about one table in one value, a `DbTable { name, comment,
columns, indexes, foreign_keys, checks, uniques, exclusions }`, and `all_tables()` reads every
table with one statement per kind of object. The schema dump (§64) is made of the same
`DbTable`s, so what `db.schema().table("books")` returns is what the dump writes for `books`.
`enums()` and `extensions()` list the PostgreSQL enum types and extensions.

```rust,ignore
let books: DbTable = db.schema().table("books").await?.expect("books exists");
assert_eq!(books.primary_key(), ["id"]);
assert!(books.indexes.iter().any(|i| i.columns == ["author_id", "title"] && i.desc == ["title"]));
let dump = db.dump_schema(&DumpOptions::new()).await?;
assert_eq!(dump.tables.iter().find(|t| t.name == "books"), Some(&books));
```

## 57. Association scopes: limits, joins and the owner

A relation's `scope = |q| ..` (Rails `has_many :x, -> { .. }`) is a typed function from the
target's query to a query. `filter`, `order_by` and `distinct` apply wherever the relation is
read: `related`, `join`, `with`, `exists` and `dependent`. A scope may also `limit`, `offset`
and `join` / `left_join`; those shape the rows **one owner** reaches, so they apply to
`record.related(..)` and are refused (`Unsupported`) by `join`, `with` and `exists`, which
read every owner at once.

`scope_with = |q, owner| ..` is Rails' `->(owner) { .. }`: the function also receives the
owner record. It is read through `record.related(..)` only.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "shops")]
# #[has_many(items: Item, foreign_key = shop_id)]
# #[has_many(top_item: Item, foreign_key = shop_id, scope = |q| q.order_by(Item::name).limit(1))]
# #[has_many(own_items: Item, foreign_key = shop_id,
#     scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn guide_scopes(db: &Db, shop: &Shop) -> Result<()> {
let first: Vec<Item> = shop.related(Shop::top_item).all(db).await?;      // LIMIT 1
let mine: i64 = shop.related(Shop::own_items).count(db).await?;           // name LIKE '<shop>%'
# let _ = (first, mine);
# Ok(()) }
```

## 58. Singular writers: reload, build and habtm assignment

The writers of §49 are the way to change a `has_one`, a `belongs_to` or a
`has_one … through`. Two reads and one build complete them: `reload` answers the
current target from the database (`firm.reload_account`), and `build` on a `belongs_to`
is a create shape for the target that writes nothing.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "teams")]
# #[has_one(captain: Player, foreign_key = team_id, dependent = nullify)]
# pub struct Team { pub id: Id<Team>, pub name: String }
# #[model(table = "players")]
# #[belongs_to(team: Team)]
# pub struct Player { pub id: Id<Player>, pub team_id: Option<Id<Team>>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let team: Team = any();
# let player: Player = any();
let captain = team.assoc(Team::captain).create(Player::new().name("Cy"), db).await?;
let fresh = team.assoc(Team::captain).reload(db).await?;          // Option<Player>
let green = player.assoc(Player::team).build(Team::new().name("Greens")).create(db).await?;
let player = player.assoc(Player::team).set(&green, db).await?;   // store the key
# Ok(()) }
```

`developer.projects = [..]` and `developer.project_ids = [..]` over a
`has_and_belongs_to_many` are `reattach` and `reattach_ids` on the record: afterwards
exactly those targets are linked. The join rows of the targets that left go in one
`DELETE`, one `INSERT` per new target, and the target rows are not touched. A key with no
row is `NotFound` and nothing changes.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "teams")]
# #[has_and_belongs_to_many(tags: Tag, join_table = "tags_teams")]
# pub struct Team { pub id: Id<Team>, pub name: String }
# #[model(table = "tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let team: Team = any();
# let a: Tag = any();
# let b: Tag = any();
team.assoc(Team::tags).replace(&[a.clone(), b.clone()], db).await?;
team.assoc(Team::tags).set_ids([a.id], db).await?;
# Ok(()) }
```

## 59. Dirty tracking and `create_with`

A record never changes in place, so "dirty" lives on the changeset that would change it.
`record.change().title("x")` knows what differs from the stored row; nothing is sent until
`update`. Columns are the typed constants; a setter that gives a column the value it
already has is not a change.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let bird: Bird = any();
let change = bird.clone().change().name("cock").legs(2);   // legs already 2
change.is_changed();                          // true
change.changed();                             // [name] (typed ColumnRef, `.is(Bird::name)`)
change.will_save_change_to(Bird::name);       // true
change.attribute_was(Bird::name);             // Some("hen")
change.attribute_change(Bird::name);          // Some((Some("hen"), Some("cock")))
let change = change.restore(Bird::name);      // take it back: nothing left to write

let saved = bird.change().name("cock").color("grey").update_saved(db).await?;
saved.has_saved_changes();                    // true
saved.saved_change_to(Bird::color);           // Some((None, Some("grey")))
saved.attribute_before_last_save(Bird::name); // Some("hen")
saved.name.clone();                                   // the record, as stored
# Ok(()) }
```

`update_saved` and a create shape's `create_saved` answer a `Saved<M>`, which dereferences
to the record. After a create the saved changes are the columns the row was given, its key
and its managed timestamps.

A query is also where a new row starts. Its equality conditions are the row's first values,
`create_with` goes over them (a later call replaces earlier ones per column), and what
`create` is given goes over both:

```rust,ignore
let green = Bird::query().filter(Bird::color.eq("green"));
let parrot = green.clone().create(Bird::new().name("parrot"), db).await?;   // color green
let scope = green.create_with(Bird::new().color("red"));
scope.scope_for_create().get(Bird::color);                // Some("red")
let (bird, created) = Bird::query()
    .filter(Bird::name.eq("bob"))
    .create_with(Bird::new().color("teal"))
    .first_or_create(Bird::new(), db)                     // find bob, else create him teal
    .await?;
```

`record.related(Post::comments).filter(Comment::body.eq("hi")).create(..)` creates a child
with the owner's key and the condition's values. Run examples: `loco-orm/tests/y1_features.rs`.

## 60. Nested attributes: saving what a form sends

`accepts_nested_attributes_for` is a relation option plus a serde shape. Declare it where the
relation is declared, and put `params` on the target so `#[model]` writes `<Model>Params`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "ships", params)]
# #[belongs_to(captain: Captain)]
# pub struct Ship { pub id: Id<Ship>, pub name: Option<String>, pub captain_id: Option<Id<Captain>> }
#[model(table = "captains", params)]
#[has_many(birds: Bird, foreign_key = captain_id,
           nested(allow_destroy, limit = 10, reject_all_blank, index_errors))]
#[has_one(ship: Ship, foreign_key = captain_id, nested(update_only))]
pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }

#[model(table = "birds", params)]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: Option<String>,
    pub color: String,
#   pub captain_id: Option<Id<Captain>>,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

`BirdParams` is one nested record as a form or JSON body sends it: `id` (an existing record of
this owner; `""` counts as none), `_destroy` (`1`, `"1"`, `true`, `"true"` are true, as in
Rails), and one optional field per column. Unknown keys do not deserialize (Rails'
`UnknownAttributeError`). A collection arrives as a list, as Rails' `{"0": {..}, "1": {..}}` hash
(read in the order written), or as one record's attributes. Apply them to a `Graph`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "captains", params)]
# #[has_many(birds: Bird, foreign_key = captain_id, nested(allow_destroy, limit = 10, index_errors))]
# pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }
# #[model(table = "birds", params)]
# pub struct Bird { pub id: Id<Bird>, pub name: Option<String>, pub color: String, pub captain_id: Option<Id<Captain>> }
# async fn run(db: &Db) -> Result<()> {
# let captain: Captain = any();
# let bird: Bird = any();
# let body: &str = "";
#[derive(serde::Deserialize)]
struct Form { birds: NestedMany<BirdParams> }          // what a Loco controller extracts
let form: Form = serde_json::from_str(body).expect("params");
Graph::of(&captain)                                     // or Graph::update(captain.change()..)
    .nested(Captain::birds, form.birds)
    .save(db)                                          // one transaction
    .await?;
BirdParams::new().name("Polly").color("green");         // the same shape built in Rust
BirdParams::new().id(bird.id).destroy();                // an existing record, marked for destruction
# Ok(()) }
```

The rules are Rails' (`assign_nested_attributes_for_*`):

- no `id`: a new record, unless `_destroy` (with `allow_destroy`) or `reject_if` refuses it;
- an `id`: only the named records are read (`WHERE id IN (..)` within the owner) and updated;
  an id the owner does not have is `Error::NestedNotFound` ("Couldn't find Bird with ID=7 for
  Captain with ID=1"); `reject_if` skips an update but not a `_destroy`;
- `update_only` (`has_one`, `belongs_to`): the current record is updated whatever the `id` says;
  a new `has_one` replaces the current one (set free, or deleted by `dependent`);
- `limit = n`: more records is `Error::TooManyRecords`, before anything is written;
- `reject_if = path` takes a `fn(&BirdParams) -> bool`; `reject_all_blank` and `reject_empty` are
  Rails' `:all_blank` and `proc(&:empty?)`;
- `nested` turns `autosave` on; the records are validated first and the failures are filed on the
  owner as `birds.name` (`birds[1].name` with `index_errors`, the position in the params).
  Nothing is written when any of them fails, also inside your own transaction (D147);
  `Graph::validate()` reports the owner and the new records together, an update by id is read
  at `save`;

Not provided: nested attributes on `has_and_belongs_to_many` (H1), nested attributes of nested
attributes (`parts_attributes: [{trinkets_attributes: ..}]`), a `limit` that is a method or a
proc, and `reject_if` that reads the owner (its parameter is the record's params).

## 61. Single-table inheritance, second pass: associations, `widen`, bulk writes

A subtype's `type IN (..)` is part of every link that reaches it: `Keeper::hounds` as a join, a
preload or a through hop reads only hounds, not just `keeper.related(Keeper::hounds)`. A query of
a subtype can be read as a query of its base (`widen`), which is Rails' `Post.where(..).or(SpecialPost.all)`,
and `Query::create`, `insert_many` and `upsert` write the subtype's own discriminator.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[db_enum]
# pub enum Kind { #[stored("Hound")] Hound, #[stored("Mutt")] Mutt }
# #[model(table = "beasts", sti(column = kind))]
# pub struct Beast { pub id: Id<Beast>, pub kind: Option<Kind>, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table = "beasts", sti(column = kind, kinds = [Kind::Hound], within = [Beast, Loud]))]
# #[belongs_to(keeper: Keeper)]
# pub struct Hound { pub id: Id<Hound>, pub kind: Kind, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table = "beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Beast]))]
# pub struct Mutt { pub id: Id<Mutt>, pub kind: Kind, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table = "beasts", sti(column = kind))]
# pub struct Loud { pub id: Id<Loud>, pub kind: Option<Kind>, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table = "keepers")]
# #[has_many(hounds: Hound, foreign_key = keeper_id)]
# pub struct Keeper { pub id: Id<Keeper>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let tx = db.begin().await?;
let keepers = Keeper::query().with(Keeper::hounds).all(db).await?;      // hounds only
let joined = Keeper::query().join(Keeper::hounds).count(db).await?;     // ON .. AND kind = 'Hound'
let rows = Beast::query()
    .filter(Beast::id.eq(Id::<Beast>::new(1)))
    .or(Hound::query().widen::<Beast>())                                // id = 1 OR kind = 'Hound'
    .all(db)
    .await?;
Hound::query().create(Hound::new().name("Rex"), db).await?;            // kind = 'Hound'
Mutt::insert_many([Mutt::new().name("Bulk")]).run(&tx).await?;          // kind = 'Mutt'
# Ok(()) }
```

`widen` to a model over another table is `Error::Configuration` when the query runs. The tested
version is `guide_sti_associations` in `loco-orm/tests/t3_features.rs`.

## 62. Callback chains

`#[model(callbacks)]` plus `impl Callbacks for Note` is where the application joins a write. Besides
the five single-purpose functions, `Callbacks::callbacks` registers any number of callbacks per
point, in Rails' order: `before_validation`, the rules and `validate`, `after_validation`,
`before_save`, `around_save`, `before_create` / `before_update`, the statement, the after
halves, `after_create` / `after_update`, `after_save`, and once the transaction commits
`after_commit` (last registered first; `commit_in_definition_order()` turns that off). A
callback halts the write by returning `Err` (`Error::aborted::<Note>(Op::Create)` is Rails'
`throw :abort`). An `around_*` callback is the `yield` split in two: it runs its before half and
returns the closure that is the after half. `Graph::save` is atomic (a savepoint inside an open
transaction), so a child that halts takes the parent back out.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use std::time::Instant;
# #[model(table = "notes", callbacks)]
# pub struct Note { pub id: Id<Note>, pub title: Option<String> }
# fn audit(_: &str) {}
# fn audit_took(_: Id<Note>, _: Instant) {}
# fn publish(_: Id<Note>) {}
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|draft| { audit("validating"); Ok(()) })
            .before_save(|draft| match draft.get(Self::title).as_deref() {
                Some("halt") => Err(Error::aborted::<Self>(Op::Create)),
                _ => Ok(()),
            })
            .around_create(|_| {
                let started = Instant::now();
                Ok(Box::new(move |note| { audit_took(note.id, started); Ok(()) }))
            })
            .after_commit_on(&[Op::Create], |note, _| publish(note.id));
    }
}
# Ok(()) }
```

The tested version is `guide_example` in `loco-orm/tests/callbacks_chain.rs`.

## 63. Collection writes and many-to-many

`has_and_belongs_to_many` has no join model, so its writer proxy writes the join table by column.
`dev.assoc(Dev::projects)` is the same proxy shape as `has_many … through`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "devs")]
# #[has_and_belongs_to_many(projects: Project, join_table = "devs_projects")]
# pub struct Dev { pub id: Id<Dev>, pub name: String }
# #[model(table = "projects")]
# pub struct Project { pub id: Id<Project>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let dev: Dev = any();
# let a: Project = any();
# let b: Project = any();
let projects = dev.assoc(Dev::projects);
projects.push(&a, db).await?;                         // dev.projects << a
projects.create(Project::new().name("c"), db).await?; // the target, then its join row
projects.replace(&[b.clone()], db).await?;            // dev.projects = [b]
projects.set_ids([a.id, b.id], db).await?;            // dev.project_ids = [..]
projects.clear(db).await?;                            // join rows go, the projects stay
# Ok(()) }
```

A through link's scope is written on the join row (`club.assoc(Club::favorites).push(&m, db)`
inserts `favorite = true` when `favorites` goes through `-> { where(favorite: true) }`), and
`create_with` / `push_with` take the join row's other attributes explicitly:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "clubs")]
# #[has_many(memberships: Membership, foreign_key = club_id)]
# #[has_many(members: Member, through = memberships, source = member)]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table = "members")]
# #[has_one(membership: Membership, foreign_key = member_id)]
# pub struct Member { pub id: Id<Member>, pub name: String }
# #[model(table = "memberships")]
# #[belongs_to(club: Club)]
# #[belongs_to(member: Member)]
# pub struct Membership {
#     pub id: Id<Membership>, pub club_id: Id<Club>, pub member_id: Id<Member>,
#     #[column(default)] pub note: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
# let club: Club = any();
club.assoc(Club::members)
    .create_with(Member::new().name("Cy"), Membership::new().note("founder"), db)
    .await?;
# Ok(()) }
```

On a `has_many … through`, `replace` links a target listed twice twice (Rails does) and adds only the missing links; on a habtm it links it once. `clear` and
`delete_all` on a `has_many` whose child keeps a counter cache move the owner's counter. The
tested version is `guide_example` in `loco-orm/tests/c2_features.rs`.

## 64. Schema dump and database tasks

`Db::dump_schema` reads the database back as migration source. The same call works on SQLite
and PostgreSQL, and the text is the same for the same schema, so it can be committed and diffed:

```rust
# use loco_orm::{prelude::*, migrate::*};
# async fn run(db: &Db) -> Result<()> {
let dump = db.dump_schema(&DumpOptions::new().ignore("audit_log")).await?;
std::fs::write("db/schema.rs", dump.render()).expect("write schema");    // pub fn schema(s: &mut Schema) { s.create_table(..) .. }

let one = db.dump_schema(&DumpOptions::new().only(&["authors"])).await?;   // Rails' dump_table_schema
let no_fk = DumpOptions::new().without_foreign_keys();
let versions = db.dump_schema_versions().await?;    // INSERT INTO "schema_migrations" (version) VALUES ..
# let _ = (one, no_fk, versions);
# Ok(()) }
```

`DatabaseTasks` is Rails' `db:*` without the environment: what a task would read from `ENV` is an
argument, and what it would print is returned.

```rust
# use loco_orm::{prelude::*, migrate::*};
# async fn run(db: &Db, migrations: &Migrations) -> Result<()> {
let tasks = DatabaseTasks::new("db");
DatabaseTasks::check_target_version(Some("20240101_01"))?;           // Err for "1__1"
let outcome = tasks
    .migrate(db, migrations, &MigrateOptions { version: Some("2".into()), verbose: true, ..Default::default() })
    .await?;                                            // goes down when 2 is below the current version
print!("{}", outcome.output);                           // == 2 AddIndex: migrating ====
print!("{}", DatabaseTasks::migrate_status(db, migrations).await?);
DatabaseTasks::create(&DbConfig::primary("sqlite://db/dev.sqlite3?mode=rwc")).await?;
# Ok(()) }
```

The tested version is `guide_dump` and `tasks` in `loco-orm/tests/x1_features.rs`.

## 65. Batches as relations, and queries that load in the background

`in_batches(of)` walks a query in key order and hands each batch over as a *relation*, so a
bulk write runs once per batch without loading the rows. `load_async` starts a query and
returns a handle that is read later. Neither has an ambient connection: the executor is always
an argument.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let rows: Vec<Post> = any();
// One DELETE per batch; an unconstrained query batches by range (`id > 2 AND id <= 4`),
// a constrained one by `id IN (..)`.
let deleted = Post::filter(Post::id.gt(Id::new(2))).in_batches(1000).delete_all(db).await?;
let written = Post::query().in_batches(1000).update_all(db, |c| c.title("archived")).await?;

// Each batch is a `Batch`: its relation is a query, `load(true)` carries the rows too.
Post::query().in_batches(2).order(BatchOrder::Desc).start(4).finish(2).load(true)
    .each(db, async |batch| { let rows = batch.rows(); Ok(()) }).await?;

// Rows already in memory are sliced with no statement (Rails: a loaded relation).
let slices = loco_orm::loaded_batches(rows, 2, None, None, BatchOrder::Desc);

// Two queries in flight together, read together; `scheduled?` is `is_scheduled()`.
let mut posts = Post::filter(Post::author_id.eq(Id::new(1))).load_async(db);
let mut count = Post::query().count_async(db)?;
let (rows, count) = tokio::join!(posts.get(), count.get());
# Ok(()) }
```

On a pool that can run statements concurrently `load_async` spawns the query at once. A
transaction holds its one connection, so there the query runs when the handle is first read;
`load_now(db)` loads at the call, which is Rails' null executor. Strict loading needs no
option: an association can only be read through `with(..)`, and reading one that was not asked
for does not compile. The tested versions are `guide_in_batches` and `guide_load_async` in
`loco-orm/tests/l1_features.rs`.

## 66. Deprecated associations, scoping blocks and events

`deprecated` on a relation reports every use, in one of three modes per `Db`; `scoping` is a value, not
a block; transactions and explainable statements are events you subscribe to. The tested version is
`guide_section_66` in `loco-orm/tests/z1_features.rs`.

The hook's first argument is an `AssociationUse`: the `model` the association is declared on, its
`association` name and the `context` (`UseContext`) that reached it. `used.message()` is Rails' report
text, `The association Shop#old_items is deprecated, ...`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use std::sync::Arc;
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
#[model(table = "shops")]
#[has_many(items: Item)]
#[has_many(old_items: Item, foreign_key = shop_id, deprecated)]
pub struct Shop { pub id: Id<Shop>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let shop: Shop = any();
# let id: Id<Shop> = any();
// What a use does: `Warn` (hooks, else stderr), `Notify` (hooks only), `Raise` (an error).
db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
db.on_deprecated_association(|used, message| eprintln!("{message} ({:?})", used.context));
shop.related(Shop::old_items).all(db).await?;          // Method("old_items")
Shop::query().join(Shop::old_items).count(db).await?;   // Join
Shop::query().with(Shop::old_items).all(db).await?;     // Preload

// `Shop.where(name: "North").scoping { .. }`: the scope is a value you pass on.
let scope = Shop::filter(Shop::name.eq("North")).scoping();
let north = scope.all().first(db).await?;                // Shop.first inside the block
let nested = scope.scoping(Shop::query().limit(1));      // inner scope wins
let everyone = scope.unscoped().count(db).await?;        // Shop.unscoped { Shop.count }

// Transactions report once a statement ran in them, and how they ended.
db.on_transaction(|e| match e {
    TransactionEvent::Started { id, .. } => println!("tx {id} started"),
    TransactionEvent::Finished { id, outcome, .. } => println!("tx {id}: {outcome:?}"),
});

// Explainable statements, collected from `start()` on.
let registry = Arc::new(ExplainRegistry::new());
db.collect_explainable(&registry);
registry.set_collect(true);
Shop::find(id, db).await?;
for (sql, binds) in registry.queries() { /* EXPLAIN it */ }
// Or send `EXPLAIN` for every collected statement (Rails `Shop.all.explain.count`):
registry.set_collect(false);
let plan = loco_orm::explain_collected(&registry, db).await?;
# Ok(()) }
```

## 67. Bulk writes on the pool, records as rows, one upsert `set`

`insert_many`, `returning`, `returning_keys` and a bulk `upsert_many` take the pool. One
statement is atomic by itself; a list that needs several (more rows than the bind limit
allows, or rows that set different optional columns) opens a transaction of its own on a
pool and joins yours inside one, so it is all or nothing either way. A `Connection` does not
compile. The examples use this model; `guide_67` in `loco-orm/tests/b7w_features.rs` is the
tested version, verbatim.

```rust,ignore
#[model(table = "b7w_parts")]
pub struct Part {
    pub id: Id<Part, i32>,
    pub code: String,        // unique
    pub note: Option<String>,
    pub hits: i32,
    #[timestamp(created)] pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)] pub updated_at: Option<NaiveDateTime>,
}
```

```rust,ignore
// No `db.transaction(..)` needed: any chunking is wrapped for you.
Part::insert_many([Part::new().code("g1").hits(0), Part::new().code("g2").hits(0)])
    .run(db)
    .await?;
```

A whole record is a row to insert: every column as the record holds it, key and timestamps
included, with no `generate` fill, no STI default and no validation. That is what fixtures,
seeds and copies need:

```rust,ignore
let snapshot: Vec<Part> = Part::filter(Part::code.like("g_")).all(db).await?;
Part::filter(Part::code.like("g_")).delete_all(db).await?;
Part::insert_many(snapshot).run(db).await?;   // the same ids and timestamps
```

An upsert's `update_all_columns()` writes every column the row sets (except the target, the
key and `created_at`). `set(column, value)` is one method for every column: a value, or an
expression over the stored and proposed row; a nullable column also takes `Some(v)` and
`None` (NULL). `None` on a NOT NULL column does not compile.

```rust,ignore
use loco_orm::excluded;
Part::upsert(Part::new().code("g1").hits(5))
    .on_conflict(Part::code)
    .set(Part::hits, Part::hits + excluded(Part::hits))
    .set(Part::note, None::<String>)
    .run(db)
    .await?;
```

## 68. `composed_of`, `implicit_order_column` and `alias_attribute`

Three Rails class macros that need no hidden state. `q3_features.rs` (`loco-orm/tests/q3_features.rs`)
is the tested version of the first two.

**`composed_of` is a trait.** A value object that lives in several columns says which, once, in
`impl Composed<Model> for Value`; `filter` takes its conditions, which are the ones Rails builds for
`where(address: addr)`, `where(address: [a, b])` and `where(address: nil)`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::AggregateInfo;
# async fn run(db: &Db) -> Result<()> {
# let home: Address = any();
# let elm: Address = any();
# let row: Note = any();
struct Address { street: String, city: String }

impl Composed<Note> for Address {
    fn matches(&self) -> Cond<Note> {
        Cond::all_of([Note::street.eq(self.street.clone()), Note::city.eq(self.city.clone())])
    }
    fn blank() -> Cond<Note> { Cond::all_of([Note::street.is_null(), Note::city.is_null()]) }
    fn compose(row: &Note) -> Option<Self> {            // `allow_nil: true`
        Some(Self { street: row.street.clone()?, city: row.city.clone()? })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Note, Self>("address")
            .map(Note::street, "street").map(Note::city, "city").allow_nil()
    }
}

Note::query().filter(home.matches()).all(db).await?;            // street = ? AND city = ?
Note::query().filter(Cond::any_of([&home, &elm].map(Composed::matches))).all(db).await?; // (.. AND ..) OR (.. AND ..); [] matches nothing
Note::query().filter(Address::blank()).all(db).await?; // both columns IS NULL
let home = Address::compose(&row);                             // `note.address`
# Ok(()) }
```

**`implicit_order_column` is a model option.** `first`, `last`, `nth`, `nth_last` and `paginate`
order a query that has no order by these columns, then by the key, as Rails does. A trailing `none`
leaves the key out (Rails' `["author_name", nil]`), which is also how a composite
`query_constraints` list orders: name its columns. The same order is what `find_by`, `reverse_order`,
`nth` and `paginate` use when the query has none. A keyless table (`key = none`) can order by one.

```rust,ignore
#[model(table = "notes", implicit_order = [title, author])]   // ORDER BY title, author, id
pub struct Note { /* .. */ }
#[model(table = "plain", implicit_order = [title, none])]     // ORDER BY title
pub struct Plain { /* .. */ }
```

**`alias_attribute` is a second const.** A column is a typed const, so a second name for it is one
more const of the same type; the SQL names the real column.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table = "topics")]
pub struct Topic { pub id: Id<Topic>, pub title: String }

impl Topic {
    pub const heading: topic::title = topic::title;   // alias_attribute :heading, :title
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
Topic::query().order_by(Topic::heading.asc());
# Ok(()) }
```

Also in this unit: `unscope(column)` now removes an `OR` group whose every branch tests that column
(`where(title: ["a", nil])`), as Rails does.

## 69. Forcing, clearing and locking a changed column

`attribute_will_change!`, `clear_attribute_change` and `attr_readonly` are three small
methods on the changeset (D163). Every `update` here goes through `change()`; nothing mutates
the record.

```rust,ignore
// `pirate.catchphrase_will_change!`: the column is a change with the same value on both sides,
// and the update writes it (one statement, only that column).
let pirate = Pirate::new().catchphrase("arr").ship("Pearl").create(db).await?;
let forced = pirate.clone().change().will_change(Pirate::catchphrase);
assert!(forced.will_save_change_to(Pirate::catchphrase));
forced.update(db).await?; // UPDATE "d2_pirates" SET "catchphrase" = ? WHERE ..

// `pirate.clear_catchphrase_change`: keep "Ahoy!" readable, send nothing.
let cleared = pirate
    .clone()
    .change()
    .catchphrase("Ahoy!")
    .clear_change(Pirate::catchphrase);
assert_eq!(cleared.attribute(Pirate::catchphrase).as_deref(), Some("Ahoy!"));
assert!(!cleared.is_changed());

// `attr_readonly :ship`: the create shape sets it; the changeset has no `ship(..)` setter,
// so `pirate.change().ship("Revenge")` is a compile error.
#[model(table = "d2_pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    #[column(readonly)]
    pub ship: Option<String>,
}
```

`Pirate::query_constraints_list()` is `None` (a model has one
key column; `query_constraints` is a gap). A class-level verb inside `scoping { }` is an
explicit query: `Topic::filter(scope).filter(Topic::id.eq(id)).first(db).await.required()`.
Tested in `loco-orm/tests/d2_features.rs`.

## 200. Connection and driver settings

`ConnectOptions` carries the pool and driver settings. The defaults suit most apps; these
are the ones worth knowing.

```rust,ignore
let db = Db::connect_with(
    ConnectOptions::new("sqlite://db/app.sqlite3")
        .synchronous(Synchronous::Full)       // durability of every commit, not just the WAL's
        .pragma("cache_size", "10000")        // any other pragma, run last on every connection
        .test_before_acquire(true)            // see below
        .statement_cache_capacity(200),
).await?;
// ... on shutdown:
db.close().await;                             // waits for borrowed connections, then closes the pool
```

- **`test_before_acquire` (default `false`).** sqlx pings a pooled connection before every
  acquire, one extra round trip per query on a pool (a find by key is about 30% faster
  without it on PostgreSQL and SQLite). loco-orm instead pings only a connection that sat
  idle for more than a second (Rails' `verify!`), so a busy pool pays nothing and a
  connection that died while the app was quiet is replaced before use. What remains: a
  connection that dies within that second of idleness, or mid-use, fails its statement with
  `Error::ConnectionLost` (`BeforeSend`, safe to retry, for a read or a server shutdown;
  `AutocommitWrite` for a write whose outcome is unknown). `idle_timeout` (10 minutes) and
  `max_lifetime` (30 minutes) bound how long a dead connection can sit in the pool. Set
  `test_before_acquire(true)` to ping on every acquire.
- **SQLite file databases** follow Rails 8: `journal_mode = WAL`, `synchronous = NORMAL`
  (with WAL a power loss can lose the last commits but never corrupts the file; a crash of the
  process loses nothing), `busy_timeout = lock_timeout` (5 s), `mmap_size`, `journal_size_limit`
  and `cache_size`. WAL leaves `-wal` and `-shm` files beside the database. In-memory databases
  keep SQLite's own defaults. **WAL is unsafe on a network filesystem** (it needs shared
  memory between processes on one host); and the `-wal` and `-shm` files are part of the
  database: copy or move them with the `.sqlite3` file, or run `PRAGMA wal_checkpoint(TRUNCATE)`
  first. Single-row writes are about 3 to 5 times faster than with
  `synchronous = FULL`.
- **`statement_cache_capacity` (default 100)** is per connection. Every statement is prepared
  once and reused; a query shape that varies (an `IN` list of changing length) takes a slot per
  shape, so raise it if the app has more distinct statements than that.
- **`row_buffer_size`** (SQLite, default 50) is how many rows a connection's worker thread may
  run ahead of the caller. A larger buffer measured no faster, so there is little reason to
  change it.
- **`copy_threshold`** (PostgreSQL, default 1000 rows). `insert_many(..).run(tx)` of that many
  rows, with no `RETURNING` and no `on_conflict_ignore`, is sent with `COPY FROM STDIN`: 1.4 to
  1.7 times faster and the same stored rows, row count and constraint errors. `COPY` is refused
  by tables with row-level security and does not run `INSERT` rules; pass `None` for such tables.
  It is used only when every value's type matches its column's (an `f64` into a `numeric` or
  `integer` column, a `json` value, anything the server would cast, falls back to `INSERT`),
  and it runs to its end even if the calling future is dropped, so the connection is never
  left half way through a `COPY`.
- **Options of the other dialect** (`journal_mode`, `synchronous`, `pragma`, `row_buffer_size`
  on PostgreSQL; `copy_threshold` on SQLite) are `Error::Unsupported` at connect time.

## 70. Autosave graphs: collections, stored children, unsaved parents (A5, D164)

`Graph::habtm` attaches a record to a `has_and_belongs_to_many`. The record is saved as the
relation's `autosave` says (new records always; a stored record's changes with `autosave`; a
`Destroy(record)` removes the join row and keeps the record, as Rails does for a habtm), then
linked through the join table once. A collection validates by default.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "crews")]
# #[has_and_belongs_to_many(tags: Tag, join_table = "crews_tags")]
# pub struct Crew { pub id: Id<Crew>, pub name: Option<String> }
# #[model(table = "tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let crew: Crew = any();
# let tag: Tag = any();
// crew.tags.build(name: "salty"); crew.save
Graph::create(Crew::new().name("Hook"))
    .habtm(Crew::tags, Tag::new().name("salty"))
    .save(db)
    .await?;
// tags autosave: the stored tag's change is written, and it is linked once
Graph::of(&crew).habtm(Crew::tags, Graph::update(tag.change().name("briny"))).save(db).await?;
# Ok(()) }
```

Rails' other rules this unit made typed:

- **A new owner saves the stored records attached to it.** `firm.clients = [stored, Client.new]` on a
  new firm links and saves the stored client even without `autosave`; under a stored owner a
  stored child is left alone unless the relation says `autosave`.
- **An invalid new record the relation does not validate is left unsaved**, not an error: a
  `belongs_to` parent without `autosave`, a `has_many` with `validate = false`.
- **`full_messages` humanizes a nested key**: `ship.name` reads `Ship name can't be blank`.
- **Several levels** are one graph per level: `Graph::of(&pirate).has_one(Pirate::ship,
  Graph::of(&ship).has_many(Ship::parts, Graph::of(&part).nested(ShipPart::trinkets, params)))`.

## 71. Counter updates: `update_counters`, `increment_counter`, `reset_counters`

Rails' class-level counter methods are one builder on the keys of the rows, `Model::counters(keys)`
(D165). A delta is `col = COALESCE(col, 0) + n`, never a read-modify-write, and a
`#[lock_version]` moves with it. `updated_at` does not move unless `touch` says so.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let topic: Topic = any();
# let t: chrono::DateTime<chrono::Utc> = any();
// Topic.update_counters(id, replies_count: 2)       Topic.increment_counter(:replies_count, id)
Topic::counters([topic.id]).add(Topic::replies_count, 2).update(db).await?;
// Topic.decrement_counter(:replies_count, id, by: 2, touch: true)
Topic::counters([topic.id]).add(Topic::replies_count, -2).touch().update(db).await?;
// touch: :written_on  (updated_at too)       touch: { time: t }
Topic::counters([topic.id]).add(Topic::replies_count, 1).touch_columns(Topic::written_on).update(db).await?;
Topic::counters([topic.id]).add(Topic::replies_count, 1).touch_at(t).update(db).await?;
# Ok(()) }
```

Several keys are one `IN`; a key with no row is not an error.

**`reset_counters` takes the relation.** A `has_many` names its owner's count column with
`counter_cache = col` (Rails reads it from the child's `belongs_to`, so the column is named on both
sides here); `reset` counts the related rows through the relation (a `through` relation too) and
writes the count. One relation or a tuple of them.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "replies")]
# #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Reply { pub id: Id<Reply>, pub parent_id: Id<Topic> }
#[model(table = "topics")]
#[has_many(replies: Reply, foreign_key = parent_id, counter_cache = replies_count)]
pub struct Topic { /* .. */
#   pub id: Id<Topic>,
#   #[column(default)] pub replies_count: i32,
#   #[column(default)] pub unique_replies_count: i32,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let id: Id<Topic> = any();
// Topic.reset_counters(id, :replies, touch: true)
Topic::counters([id]).reset(Topic::replies).touch().update(db).await?;

// Topic.counter_cache_column?("replies_count")
Topic::counter_cache_columns().contains(&"replies_count");
# Ok(()) }
```

`reset_counters(id, :undefined_count)` is a compile error (the relation is not an item of the
model); a string name or a string id is not a form here. `increment_counter`/`decrement_counter`
are `add(col, n)` with the sign of `n`. Counter caches over a composite-key relation are not covered: use a single-column key for a counter.

## 72. `annotate` and `create_many`

**`annotate` writes a SQL comment.** `Query::annotate("note")` (and the same on a projected
`Select`) adds `/* note */` after the select's own clauses and before `ORDER BY`, `LIMIT` and a lock,
as Rails does. Repeats are dropped, `merge` appends the other query's notes, and `/*` or `*/`
inside a note are spaced apart (`/ *`, `* /`); a note that is already a comment loses its own
delimiters. Only selects carry the comment.

```rust,ignore
Bird::query().filter(Bird::name.eq("x")).annotate("from the aviary").order_by(Bird::id).limit(2);
// SELECT .. FROM "birds" WHERE "birds"."name" = ? /* from the aviary */ ORDER BY "birds"."id" ASC LIMIT ?
```

A relation scope may annotate. The comment is written on every statement that reads the rows
the relation reaches (`related`, a preload, a `has_many through` read), and not on a `join`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub name: String, pub color: Option<String> }
#[model(table = "nests")]
#[has_many(birds_with_note: Bird, foreign_key = nest_id, scope = |q| q.annotate("that sing"))]
pub struct Nest { pub id: Id<Nest>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
nest.related(Nest::birds_with_note).all(db).await?;
# Ok(()) }
```

**`create_many` is `create` over a list.** `relation.create([{..}, {..}])` in Rails is
`query.create_many(shapes, db)`: one `create` per shape, in order, each starting with the query's
equality conditions and `create_with` values (so a `related(..)` query sets the owner's key). It
answers the rows created; the first error stops the loop, rows already inserted stay.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "nests")]
# #[has_many(birds: Bird, foreign_key = nest_id)]
# pub struct Nest { pub id: Id<Nest>, pub name: String }
# #[model(table = "birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub name: String, pub color: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
nest.related(Nest::birds)
    .filter(Bird::color.eq("blue"))
    .create_many([Bird::new().name("first"), Bird::new().name("second")], db)
    .await?;
# Ok(()) }
```

## 73. Finding several rows by key: `find_many` (Q4, D169)

`Note.find([3, 1, 2])` is `find_many` with typed keys. The rows come back in the order of the
keys; a key with no row is `NotFound`, a repeated key counts once and no keys is no rows (and no
statement). `offset` and `limit` slice the keys first, as Rails does; once the query has an
`order_by`, the database's order wins and the window goes to the statement.

```rust,ignore
let notes = Note::query().find_many([Id::new(3), Id::new(1), Id::new(2)], db).await?;
// "c", "a", "b": the order asked for, not the table's

let page = Note::query().offset(1).limit(2).find_many(keys, db).await?; // keys[1..3]
let sorted = Note::query().order_by(Note::id.asc()).find_many(keys, db).await?;
```

`include?`/`member?` is `Query::contains(key, db)`: `exists` for that key, or, on a query with `limit`/`offset`, a search of the page's keys.

`find(["4", "2"])` (string keys) is the same call with the keys cast to `Id`; there is no
string-key form. `include?`, `member?`, `ids`, `pluck` and `pick` on a loaded relation are the
`Vec` you already hold: `rows.iter().any(..)`, `rows.iter().map(..)` and `rows.first()` send no
statement.

## 74. `belongs_to` with `dependent`, and preloads over many keys (E3, D170)

A `belongs_to` may name `dependent = delete` (Rails `dependent: :destroy`: the target goes
through its own delete, callbacks included) or `dependent = delete_all` (Rails `dependent:
:delete`: one `DELETE`, no callbacks). It runs **after** the owner's own `DELETE`, so a foreign key
from the owner to the target is already gone. `nullify` and `restrict` are not forms here: the
owner is the one that holds the key.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "author_addresses")]
# pub struct AuthorAddress { pub id: Id<AuthorAddress> }
#[model(table = "authors")]
#[belongs_to(author_address: AuthorAddress, dependent = delete)]
#[belongs_to(author_address_extra: AuthorAddress, foreign_key = author_address_extra_id, dependent = delete_all)]
pub struct Author { /* .. */
#   pub id: Id<Author>,
#   pub author_address_id: Option<Id<AuthorAddress>>,
#   pub author_address_extra_id: Option<Id<AuthorAddress>>,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
// david.destroy: the author row, then both addresses
author.delete(db).await?;
# Ok(()) }
```

A preload (`.with(Post::comments)`) binds the parents' keys in an `IN (..)` list. Past 10 000
distinct keys it sends one statement per 10 000 (a statement binds at most 32 766 values on SQLite),
and a parent's rows are the rows of its own key's statement.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "citations")]
# #[belongs_to(reference_of: Book)]
# pub struct Citation { pub id: Id<Citation>, pub reference_of_id: Option<Id<Book>> }
# async fn run(db: &Db) -> Result<()> {
// Citation.preload(:reference_of) over 65 536 rows: seven statements, one result
let citations = Citation::query().with(Citation::reference_of).all(db).await?;
# Ok(()) }
```

`primary_key = field` on a relation names the column the link compares on the other side, as Rails'
`primary_key:`. On a `belongs_to` it is a column of the target (the owner's `foreign_key` field then
holds that column's type); on a `has_one` / `has_many` it is a field of the owner. Preloads, joins,
the writers (`set`, `create`, `clear`), `counter_cache` and `Relation::is` all follow it.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "essays")]
# pub struct Essay { pub id: Id<Essay>, pub name: String }
# #[model(table = "authors")]
# #[belongs_to(owned_essay: Essay, foreign_key = owned_essay_id)]
# pub struct Author { pub id: Id<Author>, pub owned_essay_id: Option<Id<Essay>> }
#[model(table = "accounts")]
#[belongs_to(firm: Company, foreign_key = firm_name, primary_key = name, counter_cache = clients_count)]
pub struct Account { pub id: Id<Account>, pub firm_name: String }

#[model(table = "companies")]
#[has_one(account: Account, foreign_key = firm_name, primary_key = name)]
pub struct Company { /* .. */
#   pub id: Id<Company>,
#   pub name: String,
#   #[column(default)] pub clients_count: i32,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let essay: Essay = any();
// Author.where(owned_essay: essay)
Author::query().filter(Author::owned_essay.is(&essay)?).all(db).await?;
# Ok(()) }
```

A polymorphic preload that tolerates a target that is gone is `.with(Tagging::taggable.optional())`:
the accessor answers `Option<&TaggableRecord>` instead of failing with `Error::NotFound`.

`has_one(.., touch)` / `has_many(.., touch)` (Rails `touch: true` on the owning side) moves the
owned rows' `updated_at` when the owner is updated, deleted or touched; `touch` on a record also
touches the parents of its `belongs_to(.., touch)` relations.

```rust
#[has_one(membership: Membership, foreign_key = club_id, touch)]
```

## 75. Relation state: `size`, `many`, `load` (R2, D171)

A `Query` is a description, not a collection: it holds no rows, so it is never `loaded?` and each
predicate is one statement. `size` is `COUNT(*)` (a `limit` is respected), `is_empty` and `has_none`
are one `SELECT 1 .. LIMIT 1` (and none at all after `limit(0)`), `many` and `exactly_one` count at
most two rows. `take` is `LIMIT 1` without the primary-key order `first` adds.

`load(db)` is Rails' `load`: it returns a `Loaded` handle holding the rows. Its predicates read
them and send nothing; `reset()` forgets them.

```rust,ignore
let posts = || Post::query();
let n = posts().size(db).await?;               // SELECT COUNT(*) FROM posts
let many = posts().limit(1).many(db).await?;   // false: a limit of 1 is never many
let mut loaded = posts().load(db).await?;      // one statement
let (size, any) = (loaded.size(), loaded.any()); // no statement
loaded.reset();                                // loaded.is_loaded() == false
```

`update_all` with no `set` is `Error::Configuration("Empty list of attributes to change")`, as
Rails' `ArgumentError`, whatever the relation holds. `tests/r2_features.rs` runs this page on SQLite
and Postgres (`guide_relation_state`).

## 76. Finder and calculation recipes (Q5, D172)

Rails' `Topic.second!`, `Topic.offset(2).third` and `Topic.where(..).find(1)` are `nth`, `nth_last`, `required()` and `find` on a query; `order(nil)` is no order at all, so the call is the same:

```rust,ignore
let second = Topic::query().offset(2).nth(2, &tx).await?;      // `Topic.offset(2).third`
let last = Topic::query().last(&tx).await.required()?;           // `Topic.last!`: NotFound when empty
let hit = Topic::filter(Topic::approved.eq(false)).find(Id::new(1), &tx).await?;
```

An aggregate over an included table is a left join: `Account::query().left_join(Account::firm).filter(Company::name.ne("Summit")).select(max(Account::credit_limit)).one(&tx)` (`includes` + `references`). A key column is not summable (`Id<_>` has no `sum`); declare a numeric column on the model that sums it.

## 77. Composing relations: `or`, `merge`, `unscope`, `abs` (R3, D173)

`or` takes two queries that differ only in their conditions; over grouped queries it ORs the
`HAVING`s (`Grouped::or`). A query that took a clause off with `unscope` takes it off the query it
is merged into, as Rails' `merge` does with `unscope_values`; `merge` keeps `skip_query_cache` and a
row lock (`Locked::merge`, `is_locked`). `sql::abs(expr)` is Arel's `NamedFunction("abs", [col])`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub delta: i32 }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{abs, count};

let magnitude = Item::filter(abs(Item::delta).eq(5)).all(db).await?;      // ABS("items"."delta") = ?
let everything = Item::filter(Item::name.eq("a")).merge(Item::query().unscope(Clause::Where));
let groups = || Item::query().group_by(Item::name);
let names = groups()
    .having(count().gt(1))
    .or(groups().having(Item::name.starts_with("b")))
    .select((Item::name, count()))
    .all(db)
    .await?;
let locked = Item::query().for_update().merge(Item::query().limit(2));
assert!(locked.is_locked());
# Ok(()) }
```

`tests/r3_features.rs` runs this page on SQLite and Postgres (`guide_composition`).

## 78. `eager_load`: one JOINed statement (E4, D174)

`with(rel)` loads a relation with one extra statement. `eager_load(rel)` is Rails' `eager_load`:
the target is `LEFT JOIN`ed into the parent statement and read from the same rows, so the result
carries the accessor with no further statement. The target's columns are in scope (nullable), so a
condition or an order on them reads the same statement. A parent the join repeats is one record,
and a parent with no match has an empty (or absent) relation.

```rust,ignore
let shops = Shop::query()
    .eager_load(Shop::items)                 // LEFT JOIN items, one statement
    .filter(Item::name.eq("Tea"))            // a condition on the joined table
    .order_by(Shop::id)
    .all(db)
    .await?;
let tea_shops: Vec<usize> = shops.iter().map(|s| s.items().len()).collect();

// `first` (or `limit`/`offset`) over a `has_many` windows the shops, not the joined rows:
// the shops' keys are picked in a `GROUP BY` subquery first.
let first = Shop::query().eager_load(Shop::items).first(db).await?;
```

Limits: `eager_load` does not nest (`.with(..)` on the loaded rows is a preload), a table joined
to itself needs an alias (`eager_load` has none), and an order on a joined column under a
`limit` over a `has_many` is refused by Postgres (use `with`). `tests/e4_features.rs` runs this page
on SQLite and Postgres (`guide_eager_load_page`), with the statement as sent snapshotted.

## 79. `to_sql`, grouped and joined `update_all`, row values (R4, D175)

`to_sql_inline(dialect)` is Rails' `to_sql`: the SQL with each value written in place, for logs and
tests (`to_sql` keeps the placeholders). `update_all` over `group_by`/`having` writes the
groups' key subselect; over joins it writes Rails' `UPDATE .. FROM`, so a SET value can read a
joined table (`joined` says the query joins it). Tuples of columns compare as row values.

```rust,ignore
let sql = Post::filter(Post::author_id.eq(Id::new(1))).to_sql_inline(Dialect::Sqlite)?;
// SELECT "posts".* FROM "posts" WHERE "posts"."author_id" = 1

// `Post.joins(:comments).group("posts.id").having("count(comments.id) >= 2").update_all(title: "ig")`
Post::query().join(Post::comments).group_by(Post::id)
    .having(count_of(Comment::id).ge(2))
    .change().title("ig").update_all(db).await?;

// `Toy.joins(:pet).update_all("name = pets.name")`
Toy::query().join(Toy::pet).all_rows()
    .change().name(joined::<Toy, _>(Pet::name)).update_all(db).await?;

// `Topic.where([:title, :author_name] => [[a, b], [c, d]])`
Topic::filter((Topic::title, Topic::author_name).in_list([(a, b), (c, d)])).all(db).await?;

// `PriceEstimate.where(estimate_of: [treasure, car])`
PriceEstimate::filter(PriceEstimate::estimate_of.any_of([treasure.id.into(), car.id.into()]));
```

`tests/r4_features.rs` runs this page on SQLite and Postgres (`guide_inline_and_grouped`).

## 80. `destroy` on a has_many collection (H4, D176)

Rails' `firm.clients.destroy(client)`, `.destroy([a, b])` and `.destroy_all` are `destroy`, `destroy_many`
and `destroy_all` on the has_many accessor. Each child is deleted through its own `DELETE` and its
callbacks run, whatever the relation's `dependent` says; `delete` keeps following `dependent` (nothing
set clears the key). `destroy`, `destroy_many` and `destroy_all` answer the records they destroyed, by
value (Rails' `frozen?` has no counterpart: the record has no write path left). A record that is not a
member of the collection is skipped, and `destroy_all` reads and destroys inside one transaction.
`replace(&[..], db)` (Rails `collection = [..]`) answers the collection as it now is, in the order given: `let now: Vec<Client> = clients.replace(&[a, b], &tx).await?;`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "firms")]
# #[has_many(clients: Client, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm>, pub name: String }
# #[model(table = "clients")]
# pub struct Client { pub id: Id<Client>, pub firm_id: Option<Id<Firm>>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let firm: Firm = any();
# let client: Client = any();
# let a: Client = any();
# let b: Client = any();
# let tx = db.begin().await?;
let clients = firm.assoc(Firm::clients);
let gone: Vec<Client> = clients.destroy(&client, &tx).await?;   // DELETE FROM clients WHERE id = ?
clients.destroy_many(&[a.clone(), b.clone()], &tx).await?;            // one transaction, one DELETE per row
let all: Vec<Client> = clients.destroy_all(&tx).await?;
clients.delete(&client, &tx).await?;                  // dependent: clear the key (or delete)
# Ok(()) }
```

A `before_delete` that returns `Error::aborted` stops the destroy: the call is an `Err`, the row stays.
`tests/d176_features.rs` runs this page on SQLite and Postgres.

## 81. Persistence recipes (P3, D177)

Rails' `Topic.destroy(1)` is a find and a `delete` of the record (its `dependent = delete` replies go
with it); `Topic.delete(1)` is a delete by key that touches no dependents; `where("1=0").scoping { .. }` is the
explicit query. A timestamp column that is not managed takes the instant you give it, which is Rails'
`update_columns(.., updated_at: t)`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "topics")]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub title: String,
#     #[timestamp(none)]
#     pub updated_at: Timestamp,
# }
# async fn run(db: &Db) -> Result<()> {
# let at: Timestamp = any();
let topic = Topic::find(Id::new(1), db).await?;
topic.clone().delete(db).await?;                                          // `Topic.destroy(1)`
Topic::filter(Topic::id.eq(Id::new(1))).delete_all(db).await?;    // `Topic.delete(1)`
let none = Topic::filter(Topic::id.is_null()).filter(Topic::id.eq(Id::new(1))).first(db).await.required(); // `where("1=0")`
let topic = topic.change().updated_at(at).title("super_title").update(db).await?;
# Ok(()) }
```

## 82. Through collections: the key a join row stores, and a scope over a default scope (T4, D179)

A `has_many … through` whose source is a `belongs_to` with `primary_key = column`
(`belongs_to :named_category, primary_key: :name`) links by that column: `create`, `push`,
`push_with`, `create_with`, `delete`, `destroy` and `replace` write and look up the join row by the
target's `name`, not its id. A relation's own scope replaces a condition of the target's default
scope on the same column (Rails `scope.merge!`), so `-> { where(skimmer: [true, false]) }` reads past
`default_scope { where(skimmer: true) }`; a column the default scope does not test is added as before.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "writers")]
# #[has_many(marks: Mark, foreign_key = writer_id)]
# #[has_many(topics: Topic, through = marks, source = topic)]
# pub struct Writer { pub id: Id<Writer>, pub name: String }
# #[model(table = "topics")]
# pub struct Topic { pub id: Id<Topic>, pub name: String }
# #[model(table = "entries", default_scope = skimmers_only)]
# pub struct Entry { pub id: Id<Entry>, pub board_id: i64, pub skimmer: bool }
# fn skimmers_only(q: Query<Entry>) -> Query<Entry> { q.filter(Entry::skimmer.eq(true)) }
#[model(table = "marks")]
#[belongs_to(topic: Topic, foreign_key = topic_name, primary_key = name)]
pub struct Mark { /* .. */
#   pub id: Id<Mark>,
#   pub writer_id: Id<Writer>,
#   pub topic_name: String,
}

#[model(table = "boards")]
#[has_many(all_entries: Entry, foreign_key = board_id, scope = |q| q.rewhere(Entry::skimmer.in_list([true, false])))]
pub struct Board { /* .. */
#   pub id: Id<Board>,
#   pub name: String,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let writer: Writer = any();
# let topic: Topic = any();
# let board: Board = any();
// writer.topics.create(name: "Primary"): the mark stores topic_name = "Primary"
writer.assoc(Writer::topics).create(Topic::new().name("Primary"), db).await?;
writer.assoc(Writer::topics).delete(&topic, db).await?;

let both = board.related(Board::all_entries).all(db).await?; // default_scope skimmer = true is replaced
# Ok(()) }
```

`set_ids_by(Category::name, [..])` is Rails' `essay_category_ids =` over such a source: the ids are values of that
column, one statement finds them, `NotFound` when one has no row. `related` writes the owner's key first and the links' scopes after it, as Rails does.

`tests/t4_features.rs` runs this page on SQLite and Postgres (`guide_through_keys`).

## 83. Finder recipes: self-joins, raw finders, membership (Q6, D180)

Recipes for `finder_test.rb` rows; no new API.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[db_enum]
# pub enum WhichTopic { #[stored("Topic")] Topic, #[stored("Reply")] Reply }
# #[model(table = "topics", sti(column = type_))]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub type_: Option<WhichTopic>,
#     pub title: String,
#     pub author_name: Option<String>,
#     pub approved: bool,
#     pub parent_id: Option<Id<Topic>>,
# }
# #[model(table = "topics", sti(column = type_, kinds = [WhichTopic::Reply]))]
# pub struct Reply {
#     pub id: Id<Reply>,
#     pub type_: WhichTopic,
#     pub parent_id: Option<Id<Topic>>,
#     pub approved: bool,
# }
# async fn run(db: &Db) -> Result<()> {
# let mary_id: Id<Customer> = any();
// `Topic.joins(:replies).where(replies_topics: { approved: true })`: the replies are the table
// read a second time. A relation with an STI filter cannot `join_alias`, so join the alias on the
// key and filter its `type` in the WHERE.
alias!(pub RepliesTopics = Reply as "replies_topics");
let any = Topic::query()
    .join_as::<RepliesTopics, _, _>(RepliesTopics::col(Reply::parent_id).eq(Topic::id))
    .filter(RepliesTopics::col(Reply::type_).eq(WhichTopic::Reply))
    .filter(RepliesTopics::col(Reply::approved).eq(true))
    .exists(db)
    .await?;

// `find_by_sql` / `count_by_sql` are `raw::query`; the placeholder is the dialect's (`?` or `$1`).
let mary = raw::query::<Topic>("SELECT * FROM topics WHERE author_name = ?")
    .bind("Mary".to_owned())
    .all(db)
    .await?;
let (n,) = raw::query::<(i64,)>("SELECT COUNT(*) FROM entrants WHERE id > ?")
    .bind(2_i64)
    .one(db)
    .await?;

// `Customer.offset(1).order(:name).include?(mary)`: a page's keys are read, then searched.
let there = Customer::query().offset(1).order_by(Customer::last_name.asc()).contains(mary_id, db).await?;
# Ok(()) }
```

A string primary key is `#[key]` on the field (`Subscriber::query().contains("foo".to_owned(), db)`). A
composite key is declared with `#[model(key = (a, b))]` (§89). A value outside `i64` cannot be bound,
so Rails' behaviour for it is guaranteed by the type.

## 84. `relations_test` remainder (R5, D181)

Rails' `size`, `empty?` and `many?` also work on a relation that carries a `select(..)`; a typed
select has the same three predicates (`COUNT(*)` over the select as it is, a distinct included;
`SELECT 1 .. LIMIT 1`; a count capped at two). A subquery condition is `in_query` over a one-column
select, and Rails' `relation.first_or_create { block }` is `first_or_create_with(|| shape, db)`:

```rust,ignore
let names = || Thing::query().select((Thing::name, Thing::kind));
let n = names().size(db).await?;                       // `Thing.select(:name, :kind).size`
let none = names().is_empty(db).await?;                // `.empty?`
let many = names().many(db).await?;                    // `.many?`
let distinct = Thing::query().distinct().select(Thing::kind).size(db).await?;
```

`create_or_find_by` reads the colliding row back with `rewhere(condition)`, so a scope that pins the
same column does not hide it (`Sub::filter(Sub::nick.eq("alice")).create_or_find_by(Sub::nick.eq("bob"), Sub::new(), db)`
finds `bob`).

Rails' `Comment.from(Comment.all.distinct, Comment.quoted_table_name).joins(:post)` is `from_query`: the rows
come from another query of the same model as a derived table aliased as the model's table:

```rust,ignore
let rows = Comment::query()
    .from_query(Comment::query().distinct())
    .join(Comment::post)
    .select(Comment::id)
    .order_by(Comment::id.asc())
    .all(db)
    .await?;
```

`tests/r5_features.rs` runs this page on SQLite and Postgres (`guide_select_state`, `guide_from_query`,
`guide_create_or_find_by_scope`).

## 85. Counting and listing over an eager load (C3, D183)

Rails' `Post.includes(:comments).order("comments.id").count` is one statement that counts posts, not joined rows, and
`Company.eager_load(:contracts).ids` lists each company once. `eager_load` over a `has_many` repeats the parent in the
join, so `count` and `ids` count and list the parent keys once; a distinct `count` (no limit, offset or grouping) is
`COUNT(DISTINCT "t"."id")`, as Rails sends it. `left_join` without `eager_load` keeps the joined rows:

```rust,ignore
let shops = || Shop::query().eager_load(Shop::items);
shops().count(db).await?;                                   // 2 shops, not 3 joined rows
shops().ids(db).await?;                                      // each key once
Shop::query().left_join(Shop::items).count(db).await?;       // 3: the joined rows
Shop::query().left_join(Shop::items).distinct().count(db).await?; // 2
```

`tests/c3_features.rs` runs this page on SQLite and Postgres (`guide_eager_counts`).

## 86. A delete with dependents is all or nothing (B2, D184)

Rails' `destroy` runs the owner's `DELETE` and its `dependent:` children in one transaction: a
parent that halts (`before_destroy { throw :abort }`) takes the book's delete back, and `destroy`
returns false. Here `delete` does the same inside an open transaction: it runs in a savepoint, and
the error (`aborted`) comes back with every row as it was; the transaction itself goes on.

```rust,ignore
// `book.destroy` over `belongs_to :author, dependent: :destroy` whose author halts
db.transaction(async |tx| {
    let halted = book.delete(tx).await.unwrap_err();
    assert_eq!(halted.label(), "aborted");
    assert_eq!(Book::query().count(tx).await?, 1);   // the book's own DELETE was taken back
    Ok::<_, Error>(())
}).await?;
```

`tests/b2_features.rs` runs this page on SQLite and Postgres (`guide_halting_dependent_page`).

## 87. Preloading rows you already hold (A6, D185)

`Query::preload(rows, db)` is Rails' `Preloader.new(records: rows, associations: ..).call`: the
relations named with `with(..)` are loaded for rows already in hand. The query's own conditions
are not run (only its loads are), one statement per relation reads the targets, and the rows come
back wrapped with them, in the order given. A filter on the include is the preload's scope.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, authors: Vec<Author>) -> Result<()> {
let loaded = Author::query()
    .with(Author::books.filter(Book::title.eq("Dune")))   // `scope: Book.where(title: "Dune")`
    .preload(authors, db)
    .await?;
# let _ = loaded;
# Ok(()) }
```

A through relation preloads as one joined statement (Rails reads one statement per hop and shares
a hop between preloads of the same scope), so a statement count over several through relations
differs from Rails' (GAPS `preload-grouped-statements`).

## 88. Bulk writes through a relation, `record_timestamps`, and shared parents (I3, D186)

`author.books.insert_all!(rows)` is `insert_many` on the has_many proxy: every row carries the owner's
key, and it wins over a key a row names. `Book.create_with(format: "X").insert_all!(rows)` is
`insert_many` on the query: the rows start with the query's scope, and a value a row sets wins. Both
have an `upsert_many` twin. A has-many-through proxy has neither method, where Rails raises
`ArgumentError`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "authors")]
# #[has_many(books: Book)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "books")]
# #[belongs_to(author: Author)]
# pub struct Book {
#     pub id: Id<Book>,
#     pub author_id: Option<Id<Author>>,
#     pub name: String,
#     pub format: Option<String>,
#     pub status: i32,
# }
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
author.assoc(Author::books).insert_many([Book::new().name("My little book")]).run(db).await?;
Book::query().create_with(Book::new().format("X")).insert_many([Book::new().name("A")]).run(db).await?;
# Ok(()) }
```

`Model.record_timestamps = false` is `#[model(record_timestamps = false)]` (a create, a bulk write or an
update leaves `created_at` / `updated_at` alone); `record_timestamps: true | false` on one bulk write is
`.record_timestamps(bool)` on `insert_many`, `upsert` and `upsert_many`, and it decides whether an
`upsert`'s conflict moves `updated_at`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let row = Ship::new().name("Pearl");
Ship::upsert(row).record_timestamps(false).on_conflict(Ship::id).update_all_columns().run(db).await?;
# Ok(()) }
```

`on_duplicate: Arel.sql("status = MAX(books.status, 1)")` is a typed `set` with `greatest` (SQLite's
scalar `MAX`, PostgreSQL's `GREATEST`) or `least`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::greatest;
# #[model(table = "books")]
# pub struct Book { pub id: Id<Book>, pub name: String, pub format: Option<String>, pub status: i32 }
# async fn run(db: &Db) -> Result<()> {
# let rows = [Book::new().name("A").status(1)];
Book::upsert_many(rows).on_conflict(Book::id).set(Book::status, greatest(Book::status, 1)).run(db).await?;
# Ok(()) }
```

One new record assigned to two relations (`order.billing = order.shipping = Customer.new`) is
`belongs_to_both`, saved once; a polymorphic parent is `belongs_to_morph(field, parent)`, saved first
with the field's kind and key written:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "customers")]
# pub struct Customer { pub id: Id<Customer>, pub name: Option<String> }
# #[model(table = "orders")]
# #[belongs_to(billing: Customer, foreign_key = billing_id)]
# #[belongs_to(shipping: Customer, foreign_key = shipping_id)]
# pub struct Order { pub id: Id<Order>, pub billing_id: Option<Id<Customer>>, pub shipping_id: Option<Id<Customer>> }
# #[model(table = "drink_designers")]
# pub struct DrinkDesigner { pub id: Id<DrinkDesigner>, pub name: Option<String> }
# #[model(table = "chefs")]
# pub struct Chef {
#     pub id: Id<Chef>,
#     #[morph_to(DrinkDesigner)]
#     pub employable: ChefEmployable,
# }
# async fn run(db: &Db) -> Result<()> {
Graph::create(Order::new()).belongs_to_both(Order::billing, Order::shipping, Customer::new()).save(db).await?;
Graph::create(Chef::new()).belongs_to_morph(Chef::employable, DrinkDesigner::new()).save(db).await?;
# Ok(()) }
```

`tests/i3_features.rs` runs this page on SQLite and Postgres (`guide_88`, `record_timestamps`,
`greatest_and_least`, `graph_parents`).

## 89. Composite primary keys (CK, D187)

A table keyed by two to four columns (`PRIMARY KEY (author_id, id)`) is a model that names them in
the struct's field order. The key of such a model is the tuple of its field types, and every
method that takes a key takes the plain tuple:

```rust,ignore
#[model(table = "books", key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

let book = Book::new().author_id(1).id(2).title("Beta").create(db).await?; // components are required columns
let found = Book::find((1, 2), db).await?;                     // WHERE author_id = 1 AND id = 2
let some = Book::find_many([(1, 2), (2, 1)], db).await?;       // WHERE (author_id = 1 AND id = 2) OR (author_id = 2 AND id = 1)
let has = Book::query().contains((1, 2), db).await?;           // Rails `include?` / `member?`
let keys = Book::query().ids(db).await?;                       // Vec<CompositeKey<(i64, i64)>>
let renamed = found.change().title("Beta 2").update(db).await?; // WHERE author_id = 1 AND id = 2
renamed.reload(db).await?;
renamed.delete(db).await?;
```

`first`, `last` and `find_each` order by every key column. Relations over a composite key
(`has_many`, `has_one`, `belongs_to`, `through`) are built (§108) and so is `query_constraints`;
`reset_pk_sequence` as a call is not (fixtures reset a sequence after loading).
`tests/d187_features.rs` runs this page on SQLite and Postgres (`guide_composite_keys`).

## 90. Dependent cascades that come back, and batches with a bound (G2, D188)

A `has_one` with `dependent = delete` whose child has a `belongs_to` with `dependent = delete` back to
the owner is a cycle (Rails' `User has_one :let_room, dependent: :destroy` / `Room belongs_to :landlord,
dependent: :destroy`). A delete keeps the `(table, key)` pairs it is working on; a cascade that reaches
one of them again leaves it to the delete that started it. So the walk ends (also for a `has_one` that
points at itself both ways), every hook runs once, and a row that is not there is still
`Error::NotFound`. A cascade that fails rolls the whole delete back.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table = "users")]
#[has_one(room: Room, foreign_key = landlord_id, dependent = delete)]
pub struct User { pub id: Id<User>, pub name: String }

#[model(table = "rooms")]
#[belongs_to(landlord: User, foreign_key = landlord_id, dependent = delete)]
pub struct Room { pub id: Id<Room>, pub landlord_id: Id<User> }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let landlord: User = any();
landlord.clone().delete(db).await?;   // the room and the landlord are both gone, hooks once
landlord.delete(db).await;            // Err(NotFound { model: "User" })
# Ok(()) }
```

`tests/g2_features.rs` runs this page on SQLite and Postgres (`guide_cascade_page`).

Rails' `find_in_batches(start:, finish:)` is `in_batches(load: true)` yielding each batch's rows: a bound on
the walk is `in_batches(n).load(true).start(key).finish(key)`, and `batch.rows()` holds the batch.
`find_each` and `find_in_batches` take no bound and answer in key order. Over a composite key (§89) the walk orders by every key column and a batch's relation reads `(a = ? AND b = ?) OR ..`.

## 91. An explicit lock version, `touch` on a polymorphic reference, stamps before hooks (LT, D189)

Rails lets a record say which lock version the row must hold (`car.lock_version = 42; car.save`):
here the changeset of a `#[lock_version]` model takes `expect_lock_version`, and a row holding
another version is `Error::Stale`. A `#[morph_to(A, B, touch)]` field touches its target the way
`belongs_to(.., touch)` does, and a move to another target (or another class) touches both. And
a model with hooks gets `created_at` and `updated_at` set before `before_create` runs, so a hook
can read them (`self.born_at = created_at`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "cars")]
# pub struct Car {
#     pub id: Id<Car>,
#     pub name: String,
#     #[lock_version]
#     pub lock_version: i32,
#     #[timestamp(updated)]
#     pub updated_at: NaiveDateTime,
# }
# #[model(table = "toys")]
# pub struct Toy {
#     pub id: Id<Toy>,
#     #[timestamp(updated)]
#     pub updated_at: NaiveDateTime,
# }
# #[model(table = "people", callbacks)]
# pub struct Person {
#     pub id: Id<Person>,
#     pub born_at: Option<NaiveDateTime>,
#     #[timestamp(created)]
#     pub created_at: NaiveDateTime,
# }
#[model(table = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[morph_to(Car, Toy, touch)]
    pub wheelable: WheelWheelable,
}

impl Callbacks for Person {
    // `before_create { self.born_at = created_at }`
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if let Some(created_at) = new.get(Self::created_at) {
            new.set(Self::born_at, created_at);
        }
        Ok(())
    }
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let tx_owned = db.begin().await?;
# let tx = &tx_owned;
# let car: Car = any();
# let wheel: Wheel = any();
# let toy: Toy = any();
// `car.lock_version = 42; car.save`
let stale = car.change().name("zyke").expect_lock_version(42).update(tx).await.unwrap_err();
assert_eq!(stale.label(), "stale");

// `belongs_to :wheelable, polymorphic: true, touch: true`
wheel.change().wheelable(WheelWheelable::from(toy.id)).update(tx).await?; // old car and new toy touched
# Ok(()) }
```

A `counter_cache` count (up or down) also moves the parent's lock version, and a parent deleted with its `dependent` children checks its own version first. `tests/lt_features.rs` runs this page on SQLite and Postgres (`guide_lt_page`).

## 92. A table the chain reads twice (PK, D190)

Rails reads a table a `through` chain visits twice under an alias (`members` and again
`member_details_members_join`): `Member.has_many :organization_member_details, through: :member_detail`
walks `members -> member_details -> members -> ...`. A relation here does the same: the target keeps
its own name, so a typed filter (`Post::title.eq(..)`) names the target, and an earlier visit of a table
(the source, an earlier join, or a link of the chain) is read as `<table>_<n>`. `related`, `with`, `join`,
`left_join` and `exists` all read the chain this way.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "pk_people")]
# #[has_many(reports: Person, foreign_key = manager_id)]
# #[has_many(posts: Post, foreign_key = person_id)]
# #[has_many(report_posts: Post, through = reports, source = posts)]
# #[has_many(reports_of_reports: Person, through = reports, source = reports)]
# pub struct Person { pub id: Id<Person>, pub name: String, pub manager_id: Option<Id<Person>> }
# #[model(table = "pk_posts")]
# pub struct Post { pub id: Id<Post>, pub person_id: Id<Person>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let boss: Person = any();
// people -> people (reports) -> posts: `pk_people` is the source and a link of the chain
Person::query().join(Person::report_posts).filter(Post::title.eq("mid post")).all(db).await?;
// SELECT "pk_people".* FROM "pk_people" INNER JOIN "pk_people" AS "pk_people_1" ON ... INNER JOIN "pk_posts" ON ...
boss.related(Person::reports_of_reports).all(db).await?;   // the target and a link are both pk_people
# Ok(()) }
```

The statement differs from Rails' only in the alias identifier (`member_details_members_join` there, `member_details_1` here): the conformance suite treats that as an equivalence (`join-alias-name`).

A column of an *intermediate* table has no typed name in the query (Rails' `where("taggings.taggable_type" => ..)`),
a relation scope on an aliased link is refused, and a subquery (`exists`, `any`, `missing`) of a chain that
ends in its own source table is refused: the outer row and the target would share a name.

`tests/pk_features.rs` runs this page on SQLite and Postgres (`guide_repeated_table_page`).

## 93. Integer-backed enums (EN, D191)

Rails' `enum :last_read, { unread: 0, reading: 2, read: 3 }` is `#[db_enum(int)]`: a unit enum
whose explicit discriminants are the stored integers. Every variant names its integer; a
missing, non-literal or repeated discriminant is a compile error.

```rust,ignore
#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}

#[model(table = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub last_read: LastRead,
    pub before: Option<LastRead>,        // Rails' `forgotten: nil` is NULL
}

Book::new().title("A").last_read(LastRead::Reading).create(db).await?;   // INSERT .. last_read = 2
Book::filter(Book::last_read.eq(LastRead::Reading)).count(db).await?;    // WHERE last_read = ?  [2]
Book::filter(Book::last_read.in_list([LastRead::Unread, LastRead::Read])); // IN (?, ?)  [0, 3]
let states: Vec<LastRead> = Book::query()
    .select(Book::last_read)
    .order_by(Book::last_read.desc())                                    // ORDER BY last_read DESC (by integer)
    .all(db)
    .await?;
```

Comparing the column to a string (`Book::last_read.eq("read")`) does not compile, and neither does
a name Rails would have cast: the enum is the only value the column accepts. A stored integer no
variant has is `Error::Decode` naming it (`` `7` is not a value of `LastRead` ``), on `find`, on
`select` and on a join's `pluck`; it is never a panic and never a default. The enum's
`DbIntEnum::VALUES`, `as_int` and `from_int` give the mapping to code that needs it.

An integer enum is also an STI discriminator (`sti(column = kind)` on the base and
`kinds = [Kind::Special]` on a subtype): the subtype's `WHERE kind = ?` binds the integer, its
`create` writes it, and an integer outside the enum is `Error::Decode`.
`tests/d191_features.rs` runs this page on SQLite and Postgres (`guide_int_enum`, `guide_int_sti`).

## 94. Commit and rollback callbacks that fail, `BEGIN IMMEDIATE` (TX, D192)

A Rails `after_commit { raise }` is not swallowed: the exception leaves the `save!` or the
`transaction` block that committed. The chain registers such callbacks with
`try_before_commit`, `try_after_commit` and `try_after_rollback`. A `before_commit` error rolls
the transaction back and is the write's error. An `after_commit` error comes after the commit
(the row is stored) and stops the chain: the callbacks that would run after it do not.
An `after_rollback` error is the error of the block that rolled back (`set_rollback_only`); a
block that returned its own `Err` keeps that error, and every `after_rollback` still runs.
`after_commit` and `after_rollback` stay infallible for a callback that cannot fail.

On SQLite a transaction begins with `BEGIN IMMEDIATE`, as Rails' SQLite adapter does, so the
write lock is taken first and a read-then-write transaction cannot fail on the upgrade. This
holds for **every** SQLite transaction, a read-only one included: transactions are serialised
(a writer on another connection waits for the lock), and there is no way to ask for a deferred
`BEGIN` until `begin_with(TxOptions)` exists. An error of a rolled-back savepoint's
`try_after_rollback` is returned when the transaction that holds it ends.
`db.after_commit(f)` outside a transaction runs `f` at once.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "notes", callbacks)]
# pub struct Note { pub id: Id<Note>, pub title: Option<String> }
# fn check_budget(_: &Note) -> Result<()> { Ok(()) }
# fn notify(_: &Note) -> Result<()> { Ok(()) }
# fn cleanup(_: &Note) -> Result<()> { Ok(()) }
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .try_before_commit(|note, _| check_budget(note)) // Err: rolled back
            .try_after_commit(|note, _| notify(note))       // Err: after the commit
            .try_after_rollback(|note, _| cleanup(note));   // Err: the block's error
    }
}
# Ok(()) }
```

## 95. `unscope` of annotations and grouping, `HAVING` on a plain query (SC, D193)

`unscope(Clause::Annotate)` takes the `annotate` comments off a query (Rails `unscope(:annotate)`),
`Query::having` is a `HAVING` on a query that is not grouped (Rails `Model.having(..)`; a `HAVING` on a plain column is valid on SQLite and error 42803 on PostgreSQL, so send it only over an aggregate such as `count()`; `unscope(Clause::Having)`
takes it off again), and `Grouped::unscope_group` turns a grouped query back into the rows it was built from
(Rails `unscope(:group)`): its conditions, order and `HAVING` stay. A merged query that unscoped its notes takes
the receiver's notes off too.

```rust,ignore
// `Item.annotate("note").unscope(:annotate)`
let rows = Item::query().annotate("note").unscope(Clause::Annotate).all(db).await?;
// `Item.having("name = 'x'").unscope(:having)`
let rows = Item::query().having(Item::name.eq("x")).unscope(Clause::Having).all(db).await?;
// `Item.group(:name).unscope(:group)`
let rows = Item::query().group_by(Item::name).unscope_group().all(db).await?;
```

`tests/sc_default_load_features.rs` runs this page on SQLite and, with `ORM_PG_URL`, on PostgreSQL.

## 96. A through writer reads its link with the link's scope (NA, D194)

`has_one :club, through: :current_membership` where `current_membership` is `has_one
:current_membership, -> { where(type: 1) }` reaches one of a member's several membership
rows. The writers of §49 (`set`, `create`, `clear`) go through the link the same way a read
does: `member.assoc(Member::club).set(&club, &db)` retargets the `kind = 1` row (or inserts one
that carries `kind = 1`), and `clear` removes that row only; a row of another kind is never
read, retargeted or deleted. The same holds for the `has_many … through` writers (`push`,
`delete`, `replace`) over a scoped first link.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "clubs")]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table = "memberships")]
# #[belongs_to(club: Club)]
# #[belongs_to(member: Member)]
# pub struct Membership { pub id: Id<Membership>, pub club_id: Id<Club>, pub member_id: Id<Member>, pub kind: i32 }
#[model(table = "members")]
#[has_one(current: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::kind.eq(1)))]
#[has_one(club: Club, through = current, source = club)]
pub struct Member { pub id: Id<Member>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let member: Member = any();
# let b: Club = any();
// member has a kind-0 row and a kind-1 row
member.assoc(Member::club).set(&b, db).await?;   // the kind-1 row now points at b
member.assoc(Member::club).clear(db).await?;     // the kind-1 row is gone, the kind-0 row stays
# Ok(()) }
```

A nested child of a relation declared with `inverse_of` already has its owner when its rules
run (Rails sets the inverse while building), so `#[validate(presence)]` on the child's
foreign key holds although the owner has no key yet; the same relation without `inverse_of`
fails with `plain_items.owner_id can't be blank` (filed under the relation's name). A key (`Id<M>`) is never blank, only a missing one.

`tests/na_features.rs` runs this page on SQLite and Postgres (`guide_na_page`).

## 97. Scoped relations under an alias, and a relation joined twice (IJ, D195)

Rails aliases the second read of a table itself (`welcome_posts_authors`, `follower_favorite_reference_jobs_friendships`) and
drops a join it already made. Here the alias is a type when you name it, and a relation's own scope follows it:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ij_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(welcome_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Welcome")))]
# #[has_many(draft_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Draft")))]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "ij_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
alias!(pub Drafts = Post as "drafts");
// Author.joins(:welcome_posts, :draft_posts): each relation's condition is in its own ON, over its own name
Author::query().join(Author::welcome_posts).join_alias::<Drafts, _, _>(Author::draft_posts).all(db).await?;
// ... INNER JOIN "posts" AS "drafts" ON "drafts"."author_id" = "authors"."id" AND "drafts"."title" = 'Draft'

// joins(:posts).left_outer_joins(:posts): the same relation twice is the first join
Author::query().join(Author::posts).left_join(Author::posts).all(db).await?;

// joins(:posts, :welcome_posts): a target an earlier join reads is read again as `posts_1`
Author::query().join(Author::posts).join(Author::welcome_posts).all(db).await?;
# Ok(()) }
```

The source table cannot be aliased (typed columns name it), so a join back to it is refused. `eager_load` reuses an earlier
unaliased join of the same relation (an inner join stays inner, as in Rails) and refuses one the chain joined under an alias. A scope condition the alias rewrite does not cover (a function call, a
subquery) is `Unsupported`.

A relation that reaches one row per owner (`has_one`, `belongs_to`, `has_one … through`) keeps the first row read for each
owner, so a nested load reads that row's relations only: `Author::query().with(Author::recent_post.with(Post::comments))`
decodes the newest post's comments, not every post's.

`tests/ij_features.rs` runs this page on SQLite and Postgres (`guide_join_page`), with the statements as sent snapshotted.

## 98. `excluding`, `in_order_of`, and a composite-key bulk delete (RQ, D196)

`excluding` leaves records out (Rails `excluding` / `without`): `id != ?` for one, `id NOT IN (..)`
for several, `NOT (a = ? AND b = ?)` per record of a composite key, and nothing for no records
(`None`, an empty list). `excluding_query` takes another query and reads its keys in a subquery.
A loaded query is its rows: pass them to `excluding`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String, pub format: Option<String> }
# #[model(table = "orders", key = (shop_id, id))]
# pub struct Order { pub shop_id: i64, pub id: i64, pub status: String }
# async fn run(db: &Db) -> Result<()> {
# let first: Book = any();
# let second: Book = any();
# let order: Order = any();
let rest = Book::query().excluding([&first, &second]).all(db).await?;      // id NOT IN (?, ?)
let others = Book::query().excluding_query(Book::filter(Book::format.eq("ebook")));
// WHERE id NOT IN (SELECT id FROM books WHERE format = ?)
let siblings = Order::filter(Order::shop_id.eq(1)).excluding([&order]);   // composite key
# Ok(()) }
```

`in_order_of(column, values)` keeps the rows whose column is one of the values and orders them as
the values are listed (`WHERE c IN (..) ORDER BY CASE WHEN c = v1 THEN 1 WHEN c = v2 THEN 2 END`),
after any order already set. A `None` value is the NULL rows. No values match no row.
`in_order_of_unfiltered` (Rails `filter: false`) has no `WHERE`: an unlisted row stays and sorts last; with no values it too matches no row.
The column may be an expression (`arithmetic(Post::id, Arith::Mul, 2)`) or a column of a common table.
A value outside the column's integer type does not compile, so Rails' out-of-range rows have no
counterpart.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String, pub format: Option<String> }
# async fn run(db: &Db) -> Result<()> {
Book::query().in_order_of(Book::format, [Some("ebook"), None, Some("paperback")]);
Post::query().in_order_of(Post::id, [Id::new(3), Id::new(4), Id::new(1)]);
Post::query().in_order_of_unfiltered(Post::id, [Id::new(3)]);              // the rest follow
# Ok(()) }
```

`delete_all` over a model with a composite key and a join, a group or a limit selects the key row
value: `DELETE FROM t WHERE (a, b) IN (SELECT a, b FROM t JOIN ..)`. A grouped query
(`group_by(..).having(..)`) has `delete_all` too.
`tests/rq_features.rs` runs this page on SQLite and Postgres (`guide_excluding_page`,
`guide_in_order_of_page`, `guide_composite_delete_page`).

## 99. Counters on a polymorphic reference, merged `from` and aliased joins (CD, D197)

A polymorphic `belongs_to` keeps its parents' count column too: `counter_cache = col` on the
`#[morph_to]` field. Every target carries the column (a model without it is a compile error).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "cars")]
# pub struct Car { pub id: Id<Car>, pub wheels_count: Option<i32> }
#[model(table = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[morph_to(Aircraft, Car, counter_cache = wheels_count)]
    pub wheelable: WheelWheelable,
}

#[model(table = "aircraft")]
#[has_many(wheels: Wheel, as = wheelable, counter_cache = wheels_count)]   // names the column for `reset`
pub struct Aircraft { /* .. */
#   pub id: Id<Aircraft>,
    #[column(default)] pub wheels_count: i32,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let aircraft: Aircraft = any();
# let car: Car = any();
# let wheel: Wheel = any();
Wheel::new().wheelable(WheelWheelable::from(aircraft.id)).create(db).await?;  // aircraft.wheels_count + 1
wheel.clone().change().wheelable(WheelWheelable::from(car.id)).update(db).await?;     // aircraft - 1, car + 1
wheel.delete(db).await?;                                                      // car - 1
Aircraft::counters([aircraft.id]).reset(Aircraft::wheels).update(db).await?;  // recount
# Ok(()) }
```

`Query::merge` takes the merged query's `from_query` when the left side has none (Rails
`Post.all.merge(Post.from(..))`); `merge_joined`, which merges another model's query, never does.

A merged join to a table the query already reads is read under an alias, the way Rails names it:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "posts")]
# #[belongs_to(author: Author)]
# #[has_many(categorizations: Categorization, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>> }
# #[model(table = "categorizations")]
# #[belongs_to(author: Author)]
# pub struct Categorization { pub id: Id<Categorization>, pub post_id: Option<Id<Post>>, pub author_id: Option<Id<Author>> }
# async fn run(db: &Db) -> Result<()> {
Post::query()
    .join(Post::author)
    .join(Post::categorizations)
    .merge_joined(Categorization::query().join(Categorization::author));
// ... INNER JOIN "authors" ON ..  INNER JOIN "categorizations" ON ..
//     INNER JOIN "authors" AS "authors_categorizations" ON "authors_categorizations"."id" = "categorizations"."author_id"
# Ok(()) }
```

A condition the merged query brings on the aliased table (`Categorization::query().join(..).filter(Author::id.eq(1))`)
cannot be moved to the alias, so the query reports `Error::Unsupported` when it runs, never a wrong statement.

An aggregate-only select over a set that is empty by construction (an empty `IN`, `none`) still runs: it is one
row (`COUNT(*)` is `0`). `Query::sum`, `count`, `minimum`, `maximum` and `average` (Rails' `calculate`) send nothing
over an empty set.

`tests/cd_features.rs` runs this page on SQLite and Postgres (`guide_morph_counter_page`,
`a_merged_join_to_a_table_already_read_is_aliased`, `a_merge_takes_the_from_of_the_merged_query`).

## 100. A model, then the columns the statement added (FC, D198)

Rails' `find_by_sql("SELECT firms.*, AVG(accounts.credit_limit) AS avg_credit_limit ..")` returns a
firm that also answers `avg_credit_limit`. A record has no field its struct does not declare, so the
extra columns are read beside it: `raw::WithValues<M, (A,)>` is the model's columns (they come first,
in the struct's order) followed by one to four values, by position.

```rust,ignore
use loco_orm::raw::{self, WithValues};

let row = raw::query::<WithValues<Firm, (f64,)>>(
    "SELECT firms.*, CAST(AVG(accounts.credit_limit) AS DOUBLE PRECISION) AS avg \
     FROM firms INNER JOIN accounts ON firms.id = accounts.firm_id \
     WHERE firms.id = ? GROUP BY firms.id",
)
.bind(firm.id)
.one(db)
.await?;
assert_eq!(row.model, firm);   // the record
assert_eq!(row.values.0, 52.5); // the virtual attribute
```

A value is `T` for a column that is never NULL and `Option<T>` for one that can be. An `AVG` of an
integer column is a `NUMERIC` on Postgres and a `REAL` on SQLite: `CAST(.. AS DOUBLE PRECISION)` reads
the same on both, or read a `Decimal`. `tests/fc_raw_features.rs` runs this page on SQLite and
Postgres (`guide_with_values`).

## 101. `new`, `build` and `first_or_initialize` on a relation, `find_or_create_by` that survives a race (RT, D199)

`Query::build(new)` is Rails' `relation.new(attrs)`: an unsaved row that starts as `Query::create`
would start it (the values you give, over `create_with`, over the query's equality conditions). It is a
`Built<M>`: it reads what it holds (`get(Model::column)`), checks the model's `#[validate]` rules
(`validate()`, Rails `valid?`), and `create(db)` writes it. `build_many` is `relation.new([..])`.
`first_or_initialize(new, db)` and `find_or_initialize_by(condition, new, db)` answer an `OrNew<M>`:
`Found(row)`, or `New(built)` when nothing matched (`is_new()` is Rails `new_record?`). `find_or_initialize_by`
reads with no implicit order (Rails `find_by`), `first_or_initialize` orders by the key (Rails `first`).

`find_or_create_by` is Rails' `find_by(..) || create_or_find_by(..)` (`relation.rb`): it reads first with no implicit order, and when it inserts a
row that another transaction committed in between, the unique violation is answered by reading that
row back, not an error. `Grouped::records()` reads a grouped query as whole records (Rails
`Post.group(:id)`: `SELECT posts.* .. GROUP BY posts.id`); on PostgreSQL the grouping must cover the key.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let t = "title";
# let id: Id<Post> = any();
// `Bird.where(color: "green").new([{ name: "parrot" }, { name: "canary" }])`
let birds = Bird::filter(Bird::color.eq("green"))
    .build_many([Bird::new().name("parrot"), Bird::new().name("canary")]);
assert_eq!(birds[0].get(Bird::color), Some("green".to_owned()));
// `Bird.where(color: "green").first_or_initialize` is not valid: `validates_presence_of :name`
let blank = Bird::filter(Bird::color.eq("green")).first_or_initialize(Bird::new(), db).await?;
assert!(blank.is_new());
blank.validate().unwrap_err();
// `Post.where(title: t).having(id: 1).group(:id)`
let rows = Post::filter(Post::title.eq(t)).having(Post::id.eq(id)).group_by(Post::id).records().all(db).await?;
# Ok(()) }
```

`tests/rt_features.rs` runs this page on SQLite and, with `ORM_PG_URL`, on PostgreSQL.

## 102. Deleting join rows moves the join's counter, `numericality` (AB, D200)

Rails' `post.tags.delete(tag)` (and `clear`, `replace`) deletes the join rows in one `DELETE` and still moves the counter the join model keeps on
its owner (`tags_count`). The join row is deleted by key and counted down, as `has_many ... dependent: :delete_all` does:

```rust,ignore
// Tagging: #[morph_to(Post, counter_cache = tags_count)] taggable   (or belongs_to(.., counter_cache))
let tag = post.assoc(Post::tags).create(Tag::new().name("doomed"), db).await?;   // posts.tags_count + 1
post.assoc(Post::tags).delete(&tag, db).await?;                                  // DELETE taggings; posts.tags_count - 1
```

`#[validate(numericality)]` is `validates_numericality_of` for a typed number column: a number column holds nothing but a
number, so the rule fails on `NULL` only, as `ErrorKind::NotANumber { value: None }` (`not_a_number`, "is not a number"). The
rule takes number types only (`i16`, `i32`, `i64`, `f32`, `f64`); on a `String` field the model does not compile. Used on a child of
an indexed `has_many`, it files under `tuning_pegs[1].pitch`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table = "propellers")]
pub struct Propeller {
#   pub id: Id<Propeller>,
    #[validate(numericality)]
    pub pitch: Option<f64>,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

`tests/ab_features.rs` runs this page on SQLite and Postgres (`guide_through_counter_page`), with the statements as sent snapshotted.

## 103. A draft that reads back, and a hook that writes

A create draft answers `attribute(column)` with what it holds (Rails' reader on an unsaved
record, `Topic.build(title: "x").title`); a column the draft leaves unset, or sets to NULL, is
`None`. Nothing is sent: an unsaved record is simply one the table does not hold yet.

A callback hook can write too. `after_write` runs on the executor of the write that triggered it,
which is a transaction; the typed `update` cannot prove that to the compiler, so a hook uses
`update_in_hook` (Rails' `update_attribute` inside `after_create` / `after_update`). A hook that
updates its own model is called again for that update, so guard it the way Rails guards with
`saved_change_to_title?`: write only while the stored row lacks the value.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "notes", callbacks)]
# pub struct Note { pub id: Id<Note>, pub title: String, pub tag: Option<String> }
# async fn run(db: &Db) -> Result<()> {
let draft = Note::new().title("first");
assert_eq!(draft.attribute(Note::title).as_deref(), Some("first"));
assert_eq!(draft.attribute(Note::tag), None);

impl Callbacks for Note {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            self.clone().change().tag("hooked").update_in_hook(db).await?;
        }
        Ok(())
    }
}
# Ok(()) }
```

`tests/fc_features.rs` runs this page on SQLite and Postgres (`guide_draft_and_hook`).

A hook that must lock a row (Rails `after_save { with_lock { } }`) implements `after_write_in` instead: it receives a `Primary + Lockable` executor, so `for_update` is available inside the write's own transaction (D404).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Lockable, Primary};
# #[model(table = "frogs", callbacks)]
# pub struct Frog { pub id: Id<Frog>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Frog {
    async fn after_write_in<E: Primary + Lockable>(&self, _op: Op, db: &E) -> Result<()> {
        Self::query().for_update().find(self.id, db).await?;
        Ok(())
    }
}
# Ok(()) }
```

## 104. A relation scope that removes the default scope (HM, D201)

A model's default scope is part of every relation that reaches it. A relation scope can take a condition of it off with `unscope`, or replace it with `rewhere` (Rails `has_many :all_bulbs, -> { unscope(where: :name) }`):

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
fn defaulty(q: Query<Bulb>) -> Query<Bulb> { q.filter(Bulb::name.eq("defaulty")) }

#[model(table = "cars")]
#[has_many(bulbs: Bulb, foreign_key = car_id)]                                   // WHERE name = 'defaulty' AND car_id = ?
#[has_many(all_bulbs: Bulb, foreign_key = car_id, scope = |q| q.unscope(Bulb::name))]   // WHERE car_id = ?
#[has_many(other_bulbs: Bulb, foreign_key = car_id,
           scope = |q| q.unscope(Bulb::name).filter(Bulb::name.eq("other")))]    // WHERE car_id = ? AND name = ?
#[has_many(old_bulbs: Bulb, foreign_key = car_id, scope = |q| q.rewhere(Bulb::name.eq("old")))]
pub struct Car { pub id: Id<Car> }

#[model(table = "bulbs", default_scope = defaulty)]
#[belongs_to(car: Car)]
pub struct Bulb { pub id: Id<Bulb>, pub car_id: Option<Id<Car>>, pub name: Option<String> }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let car: Car = any();
car.related(Car::all_bulbs).all(db).await?;                    // every bulb, the default scope's condition is gone
Car::query().with(Car::all_bulbs).first(db).await?;            // the preload reads the same scope
# Ok(()) }
```

`unscope(column)` and `unscope(Clause::Where)` inside the scope act on the default scope under it (the owner key stays: it is the link's `ON`); the scope's own conditions are added after. `related`, `with`, `eager_load` and `join` read the same scope. `tests/hm_features.rs` runs this page on SQLite and Postgres (`guide_unscope_relation_page`).

## 105. A through that keeps a count, writes a polymorphic source, and unscopes (HT, D202)

`has_many :tags, through: :taggings` moves the counters the way Rails does when its join rows go.
A plain unlink (`delete`, `clear`, `replace`) takes the join model's own counter caches down
(`Tagging belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`). A through that
names `counter_cache = col` and a `dependent` keeps its own count as well: `dependent = delete`
(Rails `dependent: :destroy`) and `dependent = nullify` take the removed rows off `col`.

A through over a polymorphic source writes the target's type with its key, so `create`, `push`,
`replace` and `delete` work and find only the join rows of that type.

```rust,ignore
#[has_many(taggings: Tagging, as = taggable, counter_cache = tags_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(tags_with_destroy: Tag, through = taggings, source = tag, dependent = delete,
    counter_cache = tags_with_destroy_count)]
#[has_many(all_readers: Reader, foreign_key = post_id, scope = |q| q.unscope(Reader::skimmer))]
pub struct Post { /* .. */ }
#[has_many(tagged_posts: Post, through = taggings, source = taggable, source_type = Post)]
pub struct Tag { /* .. */ }

post.assoc(Post::tags).delete(&tag, db).await?;              // tags_count - 1
post.assoc(Post::tags_with_destroy).delete(&tag, db).await?; // tags_count - 1 and tags_with_destroy_count - 1
tag.assoc(Tag::tagged_posts).create(Post::new(), db).await?; // taggable_type = 'Post', taggable_id = the post
tag.assoc(Tag::tagged_posts).replace(&[], db).await?;        // every post's tags_count - 1
post.related(Post::all_readers).all(db).await?;              // reads past `default_scope { where(skimmer: true) }`
Num::query().distinct().sum(Num::n, db).await?;              // SUM(DISTINCT n)
```

A relation scope that unscopes a column takes the target's default-scope conditions on it off the
link; one that unscopes `Clause::Order` drops the order of the links before it (a `DISTINCT`
through over an ordered first link would otherwise sort by a column that is not selected).

`tests/ht_features.rs` runs this page on SQLite and Postgres (`guide_ht_page`,
`a_scope_that_unscopes_reads_past_the_default_scope`).

## 106. A scope that reorders (EG, D203)

A relation scope's `order_by` adds a term after the order the link already has (the target's
default scope). `reorder` in a scope replaces it, as Rails' `has_one :last_post, -> {
reorder(title: :desc) }` over a `default_scope { order(:title) }`. `related`, a preload (`with`)
and the other readers of the link all read the replaced order.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn by_title(q: Query<Post>) -> Query<Post> { q.order_by(Post::title) }
#[model(table = "posts", default_scope = by_title)]   // default_scope { order(:title) }
pub struct Post { /* .. */
#   pub id: Id<Post>,
#   pub author_id: Option<Id<Author>>,
#   pub title: String,
}

#[model(table = "authors")]
#[has_one(post: Post, foreign_key = author_id)]                        // ORDER BY title ASC
#[has_one(last_post: Post, foreign_key = author_id,
    scope = |q| q.reorder(Post::title.desc()))]                        // ORDER BY title DESC
#[has_one(newest_post: Post, foreign_key = author_id,
    scope = |q| q.order_by(Post::id.desc()))]                          // ORDER BY title ASC, id DESC
pub struct Author { pub id: Id<Author>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let david: Author = any();
let last = david.related(Author::last_post).first(db).await?;
# Ok(()) }
```

`tests/eg_features.rs` runs this page on SQLite and Postgres (`guide_reorder_page`).

## 107. Preloading rows you already hold, and what a preloader here does not do (AS, D204)

`Query::preload(rows, db)` runs a query's `.with(..)` relations over rows already read, one
statement per relation per level, so Rails' `Preloader.new(records:, associations:).call` over
one model is `Model::query().with(a).with(b).preload(rows, &db)`. A nested include is
`.with(Author::published_author.with(PublishedAuthor::books))`, and each relation reads its
target's own type: two models over one table stay two types.

A preloader that groups statements across record classes, takes an `available_records` pool, or
reads a composite key is not built; those rows are known gaps (`preload-grouped-statements`,
`preload-available-records`, `persistence-composite-key`).

## 108. Relations over a composite key (CR, D206)

A foreign key of several columns is a tuple (Rails `foreign_key: [:shop_id, :order_id]`). On a `belongs_to` the fields
are the owner's and map onto the target's key in key order; on a `has_many` / `has_one` they are columns of the target
and map onto the owner's key. The number of fields must equal the width of the key and each field must have the key
component's type, or the model does not compile:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "receipts")]
# #[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
# pub struct Receipt { pub id: Id<Receipt>, pub shop_id: i32, pub order_id: i32, pub total: i32 }
#[model(table = "orders", key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, order_id), dependent = nullify)]
#[has_one(receipt: Receipt, foreign_key = (shop_id, order_id))]
pub struct Order { pub shop_id: i32, pub id: i32, pub status: Option<String> }

#[model(table = "items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]   // nullable fields: an optional relation
pub struct Item { pub id: Id<Item>, pub shop_id: Option<i32>, pub order_id: Option<i32>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let order: Order = any();
# let item: Item = any();
# let other: Order = any();
Order::query().with(Order::items).all(db).await?;          // WHERE (shop_id = ? AND order_id = ?) OR (..): one statement
Item::query().join(Item::order).all(db).await?;            // ON orders.shop_id = items.shop_id AND orders.id = items.order_id
Order::query().filter(Order::items.missing()).all(db).await?;
order.related(Order::items).all(db).await?;                // WHERE shop_id = ? AND order_id = ?
item.assoc(Item::order).set(&other, db).await?;            // sets both columns; `.clear(db)` nulls both
order.assoc(Order::items).create(Item::new().name("x"), db).await?;
# Ok(()) }
```

An item with a NULL component reaches no order. `primary_key = (a, b)` names the owner fields a `has_many` link
reads instead of the key (Rails `primary_key: [..]`): `#[has_many(tags: Tag, foreign_key = (note_shop, note_code),
primary_key = (shop, code))]`. `touch` and `counter_cache` on the `belongs_to` move the parent addressed by both
columns, and `clear` on a `belongs_to` keeps a column the owner's own key shares with the link (Rails keeps the shared
primary-key column when the target is nil). A writer on a `through` relation over a composite link
writes every column of both links (§133, §350); `query_constraints` stays the model's `key = (..)` declaration (D187).
`tests/cr_features.rs` runs this page on SQLite and Postgres (`guide_composite_relations`).

## 109. A preloader over rows you hold, and an optional polymorphic reference (PL, D207)

`Query::preload` (§87) loads a query's relations for rows already in hand. `Preloader` is the same call without a query (Rails `Preloader.new(records:, associations:, available_records:).call`), and a relation can be given target rows that stand in for the statement:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
#[model(table = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let posts: Vec<Post> = any();
# let authors: Vec<Author> = any();
let posts = Preloader::on(posts)                              // rows you hold
    .with(Post::author.available(authors))                    // authors you already hold: no statement for their keys
    .with(Post::comments)
    .run(db).await?;
posts[0].author();                                            // the loaded rows come back in the order given
# Ok(()) }
```

`available` takes the target rows of a `belongs_to` or `has_one` (a `has_many` has no such method: a collection is always read). A parent whose key a pool row carries gets that row, and its key leaves the `IN` list; when every key is covered no statement is sent. The pool is not used when the link has a relation scope, a polymorphic type test or goes `through` another table, or when the include has a `filter` or `order_by`: the statement is sent as usual (Rails "queries when scoped"). A pool is per relation, so rows of two classes (`Essay::category` and `Essay::author`) are two `available` calls.

Rows of several models load together with `also`: includes that read the same target, key and scope are one statement over the union of their keys (Rails' grouped preloader).

```rust,ignore
let (books, posts) = Preloader::on(books).with(Book::author)
    .also(Preloader::on(posts).with(Post::author))
    .run(db).await?;                                          // one statement for the authors of both
```

Only the first level of each preloader is grouped, and a `through` relation is never grouped. The result of `also` is the pair of the two results (nested for more: `((a, b), c)`).

A polymorphic reference can be optional (Rails `belongs_to :target, polymorphic: true, optional: true`): declare the field `Option<..>`; both columns are then nullable together.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String }
#[model(table = "pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[morph_to(Post, Book)]
    pub target: Option<Subject>,
    pub note: String,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
# let pin: Pin = any();
Pin::new().note("loose").create(db).await?;                   // both columns NULL: `target` is None
Pin::new().note("on a post").target(post.id).create(db).await?;
pin.change().target(None).update(db).await?;                  // clears kind and key together
Pin::filter(Pin::target.none()).all(db).await?;               // WHERE target_id IS NULL
Pin::query().with(Pin::target).all(db).await?;                // pin.target(): Option<&SubjectRecord>; a gone target is None too
# Ok(()) }
```

A key without a kind, or a kind without a key, is `Error::Decode`; an empty kind with a NULL key reads as no reference (Rails reads `sponsorable_type: ""` as nil). `#[has_many(pins: Pin, as = target, dependent = nullify)]` clears both columns of the target's pins when the owner is deleted; it needs the target's field to be optional, which the compiler checks. `tests/pl_features.rs` runs this page on SQLite and Postgres (`guide_preloader_page`, `guide_optional_morph_page`).

## 110. `through` in a graph, where an autosave runs, association callbacks (AU, D209)

A parent saved after children were built in memory is a `Graph` carrying the unsaved children (§51): a record is a row and an
association is a query, so there is no in-memory target for `save` to discover, and the caller says which children belong to the
save. A `has_many … through` over one plain link is attached with `Graph::through`. The target is saved as `has_many` saves it
(a new one is inserted, a stored one is linked as it is, or saved with its changes under a new owner or an `autosave` relation), and
the join row that links the two is written in the same save with both keys:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "au_posts")]
# #[has_many(readers: Reader, foreign_key = post_id)]
# #[has_many(people: Person, through = readers, source = person)]
# pub struct Post { pub id: Id<Post>, pub title: Option<String> }
# #[model(table = "au_people")]
# pub struct Person { pub id: Id<Person>, pub name: Option<String> }
# #[model(table = "au_readers")]
# #[belongs_to(post: Post, foreign_key = post_id)]
# #[belongs_to(person: Person, foreign_key = person_id)]
# pub struct Reader {
#     pub id: Id<Reader>,
#     pub post_id: Option<Id<Post>>,
#     pub person_id: Option<Id<Person>>,
#     pub skimmer: Option<bool>,
# }
# async fn run(db: &Db) -> Result<()> {
# let sean: Person = any();
// post.people = [person]; post.save
let post = Graph::create(Post::new().title("Hello"))
    .through(Post::people, Person::new().name("Sean"))
    .save(db)
    .await?;                      // INSERT posts, INSERT people, INSERT readers (post_id, person_id)

Graph::of(&post).through(Post::people, Graph::of(&sean)).save(db).await?;   // linked once, however often it is saved
Graph::of(&post).through_with(Post::people, Person::new().name("Bob"), Reader::new().skimmer(true)).save(db).await?;
Graph::of(&post).through(Post::people, Destroy(sean)).save(db).await?;     // the join rows go, the person stays
# Ok(()) }
```

The join record's own rules count: when `Reader` (or `Categorization`) is invalid the save fails with `Error::Validation` and
`ValidationErrors` says `Readers is invalid` (Rails' `RecordInvalid`, `Categorizations is invalid`); nothing is written. What a
graph does not say is in memory: the size of an unsaved `categorizations`, a through read from an owner that has no row, or a
callback that builds a child for the save to insert. Those rows are known gaps (`association-target-memory`,
`through-unsaved-owner`, `callback-built-children`), not a different spelling.

**Where an autosave runs.** Rails saves a `has_one` / `has_many` as an `after_create` / `after_update` callback at the position the
association is declared, so a callback declared before it sees the child unsaved and one declared after sees it saved. A chain
callback is sync and has no executor, so the position is a marker: `Chain::autosave(Eye::iris)` stands where `has_one :iris` stands,
and a `Graph` save runs that relation's attached records there. A relation with no marker is saved after the whole chain, and
`after_save` always follows the autosave.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table = "irises")]
# pub struct Iris { pub id: Id<Iris>, pub eye_id: Option<Id<Eye>>, pub color: Option<String> }
# fn trace(_: &str) {}
#[model(table = "eyes", callbacks)]
#[has_one(iris: Iris, foreign_key = eye_id, autosave)]
pub struct Eye { pub id: Id<Eye>, pub name: Option<String> }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Eye {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| { trace("create: before iris"); Ok(()) })
            .autosave(Eye::iris)
            .after_create(|_| { trace("create: after iris"); Ok(()) });
    }
}
// create: before iris, (the iris is inserted), create: after iris
# Ok(()) }
```

**Association callbacks.** `before_add`, `after_add`, `before_remove` and `after_remove` of a `has_many` (and a habtm) are typed
functions on the relation, `fn(Owner<Source>, Member<Target>) -> Result<()>`. `Owner::New` is an owner that has no row yet (the owner of a
`Graph::create` attachment) and `Member::New(values)` a record that has no row yet, whose columns the callback reads by typed column
(`values.get(Reader::skimmer)`, Rails' `record.first_name` before the insert); `Owner::Stored(&row)` / `Member::Stored(&row)` are stored ones (Rails
tells them apart by `id.nil?`). A `before_*` that returns `Err` aborts that operation, and the transaction it runs in is undone; so does
an `after_add` that fails, because the write and its `after_add` are one transaction. They run on the writers (`create`, `push`, `delete`,
`destroy`, `destroy_many`, `destroy_all`, `clear`, `replace`, `set_ids`, on `has_many`, through and habtm) and on a `Graph`
(`has_many`, `through`, `habtm`; a `Destroy` under an `autosave` relation is a remove).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use loco_orm::{Member, Owner};
# #[model(table = "readers")]
# #[belongs_to(post: Post, foreign_key = post_id)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Option<Id<Post>> }
# fn note_after_remove(_: Owner<'_, Post>, _: Member<'_, Reader>) -> Result<()> { Ok(()) }
#[model(table = "posts")]
#[has_many(watchers: Reader, foreign_key = post_id, autosave, before_add = note_before_add, after_remove = note_after_remove)]
pub struct Post { pub id: Id<Post>, pub title: Option<String> }

fn note_before_add(owner: Owner<'_, Post>, member: Member<'_, Reader>) -> Result<()> { /* Err(Error::aborted::<Post>(Op::Create)) vetoes */ Ok(()) }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

Rails runs the add callbacks at `build`. A `Graph::create` attachment under a new owner runs both at the attach, at the start of `save`
and before anything is written, with `Owner::New` and `Member::New` (a stored record attached is `Member::Stored`); under a stored owner
`before_add` runs before the child's insert and `after_add` after it. `Graph::attached(rel)` counts what a graph holds under a relation
(`category.categorizations.size` of the join records a through attach builds) before it is saved, and `Graph::detach(rel, shape)` takes back a
record that was attached as a create shape and not saved yet (Rails `post.people.delete(built)`).

`tests/au_features.rs` runs this page on SQLite and Postgres (`guide_example` and the checks around it), with the statements as sent snapshotted.

## 114. A table read twice by `eager_load`, and joins inside relation scopes (JS, D214)

`eager_load(rel)` joins the target under its own table name, so a relation whose target is the
owner's table (`Comment.children`, `Citation.citations`, `Firm.clients`) would read `nodes LEFT
JOIN nodes`. `eager_load_as::<Alias, _, _>(rel)` joins the target under a declared alias, reads
the target's rows from it, and puts the alias in the query's scope, so a condition or an order on
the joined rows is `Alias::col(Node::label)`. Name the alias as Rails does (`children_comments`);
the relation must be a single link.

A relation scope that joins (`-> { left_joins(:kind).where(kinds: { name: "hot" }) }`) is read by
`with`, `related`, `exists`, `join` and `eager_load`. As Rails does, a preload and `exists` write
the scope's conditions in the `WHERE`, while `join` and `eager_load` write the conditions on the
joined tables into the `ON` of the scope's last join: over a `LEFT JOIN` they narrow the joined
`kinds`, not the items. A scope that joins a table the statement already reads, and a write path
(`dependent`) over such a relation, are `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "js_nodes")]
# #[has_many(children: Node, foreign_key = parent_id)]
# #[belongs_to(parent: Node, foreign_key = parent_id)]
# pub struct Node { pub id: Id<Node>, pub parent_id: Option<Id<Node>>, pub label: String }
# #[model(table = "js_kinds")]
# pub struct Kind { pub id: Id<Kind>, pub name: String }
# #[model(table = "js_shops")]
# #[has_many(items: Item, foreign_key = shop_id)]
# #[has_many(hot_items: Item, foreign_key = shop_id,
#     scope = |q| q.left_join(Item::kind).filter(Kind::name.eq("hot")))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "js_items")]
# #[belongs_to(shop: Shop)]
# #[belongs_to(kind: Kind)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub kind_id: Option<Id<Kind>>, pub name: String }
# loco_orm::alias!(pub ChildNodes = Node as "children_js_nodes");
# async fn run(db: &Db) -> Result<()> {
// loco_orm::alias!(pub ChildNodes = Node as "children_js_nodes");

let nodes = Node::query()
    .eager_load_as::<ChildNodes, _, _>(Node::children)   // LEFT JOIN js_nodes AS children_js_nodes
    .filter(ChildNodes::col(Node::label).eq("a"))        // a condition on the joined rows
    .all(db)
    .await?;
let kids = nodes[0].children();

// #[has_many(hot_items: Item, foreign_key = shop_id,
//     scope = |q| q.left_join(Item::kind).filter(Kind::name.eq("hot")))]
let preloaded = Shop::query().with(Shop::hot_items).all(db).await?;         // JOIN in the preload
let eager = Shop::query().eager_load(Shop::hot_items).all(db).await?;       // kinds.name in the ON
let any = Shop::query().filter(Shop::hot_items.exists()).all(db).await?;
# Ok(()) }
```

`tests/js_features.rs` runs this page on SQLite and Postgres (`guide_js_page`) and snapshots the
statements. A `default_scope` that joins (`joins(..)`) is built: see §355. Only the same-statement eager default
(`includes(..).references(..)` that also loads the association) is not, for the reason given there.

## 115. Soft delete (SO, D215)

A model with one `#[soft_delete] deleted_at: Option<Timestamp>` field is soft-deleted: `delete`
sets the marker instead of removing the row, and every query leaves marked rows out. Rails has no
soft delete (people reach for `default_scope`, which leaks into every association); here it is
built in, and a default scope you write stays a separate, explicit thing.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment, dependent = delete)]
# pub struct Post {
#     pub id: Id<Post>,
#     pub author_id: Id<Author>,
#     pub title: String,
#     #[soft_delete]
#     pub deleted_at: Option<Timestamp>,
#     pub created_at: Timestamp,
#     pub updated_at: Timestamp,
# }
# #[model(table = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
# let id: Id<Post> = any();
// #[model(table = "posts")]
// #[belongs_to(author: Author)]
// #[has_many(comments: Comment, dependent = delete)]
// pub struct Post {
//     pub id: Id<Post>,
//     pub author_id: Id<Author>,
//     pub title: String,
//     #[soft_delete]
//     pub deleted_at: Option<Timestamp>,
//     pub created_at: Timestamp,
//     pub updated_at: Timestamp,
// }

post.delete(db).await?;                          // UPDATE posts SET deleted_at = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL
Post::find(id, db).await;                        // Err(NotFound): WHERE deleted_at IS NULL AND id = ?
Post::query().with_deleted().count(db).await?;   // no filter
Post::query().only_deleted().all(db).await?;     // deleted_at IS NOT NULL
let back = Post::query().only_deleted().one(db).await?.restore(db).await?;   // deleted_at = NULL, updated_at = now
back.force_delete(db).await?;                    // DELETE FROM posts WHERE id = ?
Post::filter(Post::author_id.eq(Id::new(1))).delete_all(db).await?;        // one UPDATE of the rows still live
Post::filter(Post::author_id.eq(Id::new(1))).force_delete_all(db).await?;  // DELETE of the rows still live
# Ok(()) }
```

**Where the filter applies.** On every read and bulk write of the model: `find`, `query`, `count`
and the aggregates, `exists`/`any`/`none`, `update_all`, `delete_all`, a `join` (the filter is in
the join's `ON`), a preload and an association load (`related`, `eager_load`, `dependent`). It is
built where a default scope is: `Query::new`, `Query::raw` and the link a relation reads. So it
is not repeated at call sites, and a relation to a soft-deleted model never reads marked rows.
`eager_load(Author::posts.with_deleted())` and `.only_deleted()` change the join's `ON` the same
way, and `join_on::<N>` / `join_as` add the filter to the `ON` you write. On a `through` relation
`with_deleted()` lifts every soft link of the chain, `only_deleted()` flips the target link.
`eager_load` reads one join, so a `filter`, `order_by` or `available` on its relation
(`eager_load(Author::posts.filter(..))`) is `Error::Configuration` ("`eager_load` reads the
join .."); use `with(..)` for those.
`with_deleted()` removes exactly the soft-delete term (a condition of your own on `deleted_at`
stays), and `only_deleted()` removes it and asks for `deleted_at IS NOT NULL`. On a relation,
`Author::posts.with_deleted()` loads marked rows in a `.with(..)`; `related(..).with_deleted()`
reads them from a record.

**What does not change.**
- `Model::unscoped()` and `unscope(..)` lift a `default_scope`, **not** the soft-delete filter
  (as a single-table-inheritance `type` condition survives them, D116): the only way to read
  marked rows is to say so with `with_deleted()` or `only_deleted()`. A model with
  `default_scope = mine` and `#[soft_delete]` reads `owner = 'me' AND deleted_at IS NULL`;
  `unscoped().with_deleted()` reads everything.
- A reload is by key: `record.reload(db)` finds the row whatever its marker.
- The unfiltered-write guard still holds: `Post::query().delete_all(db)` is
  `Error::UnfilteredWrite` even though the soft term is on the query; `.all_rows()` says it is meant.

**Writes.** `delete` is one `UPDATE` setting `deleted_at` and `updated_at` to the connection's
clock (`ConnectOptions::clock`, the one `created_at` uses), checked against `#[lock_version]` and
bumping it. A row already marked is not stamped again (a second `delete` is `NotFound`/`Stale`,
as deleting a deleted row is). `delete_all` does the same in bulk, and `restore` is an update
that clears the marker and sets `updated_at`: its update hooks run, no validation does.
`restore` moves a `counter_cache` back up by one, as `delete` moved it down. `force_delete` and
`force_delete_all` really delete; `force_delete_all` keeps the query's own filter, so a marked
row is outside it unless the query says `with_deleted()`.
`restore`, `force_delete`, `force_delete_all` and `delete_all` need the primary: they do not
compile on a `Replica`. `restore` and `with_deleted` exist only on a model with `#[soft_delete]`.

**Callbacks and `dependent`.** A soft `delete` runs the delete callbacks (`before_delete`,
`after_delete`, commit hooks) and the `dependent` options, exactly like a plain delete, with one
difference: a child that is itself soft-deleted is soft-deleted too (`dependent = delete` runs
the child's `delete`, `dependent = delete_all` is one `UPDATE`), and `nullify` and `restrict`
read live children only. `force_delete`, and the delete of a model that is not soft, take the
children with them for real (marked ones included), so a foreign key never points at a missing
parent. `restore` does not restore the children: they were soft-deleted by their own marker, and
restoring them is a decision for the caller.

**Unique keys that ignore deleted rows** are partial indexes (§10.3), which the migration DSL
builds with `where_`: a deleted post's title can be used again, a live one's cannot.

```rust,ignore
s.add_index("posts", ["title"]).unique().where_("deleted_at IS NULL");
// CREATE UNIQUE INDEX index_posts_on_title ON posts (title) WHERE deleted_at IS NULL
```

`tests/so_features.rs` runs this page on SQLite and Postgres (`guide_soft_delete`), and
`tests/ui/so_*.rs` are the compile-fail probes.

## 116. Transaction options, timeouts, lazy transactions (TO, D216)

`Db::transaction_with(options, block)` and `Db::begin_with(options)` take a `TxOptions`. The
isolation level is the closed enum `Isolation` (`ReadUncommitted`, `ReadCommitted`,
`RepeatableRead`, `Serializable`), so Rails' `isolation: :unknown_level` does not compile.

```rust,ignore
use std::time::Duration;
use loco_orm::{Isolation, Retry, TxOptions};

db.transaction_with(
    TxOptions::new()
        .isolation(Isolation::RepeatableRead)
        .lock_timeout(Duration::from_millis(250))     // SET LOCAL lock_timeout
        .statement_timeout(Duration::from_secs(2))    // SET LOCAL statement_timeout
        .retry(Retry::times(3)),                      // the whole block again on a retryable error
    async |tx| {
        assert_eq!(tx.isolation(), Some(Isolation::RepeatableRead));
        Ok::<_, Error>(())
    },
).await?;
```

- **PostgreSQL** sends `BEGIN ISOLATION LEVEL .. [READ ONLY] [DEFERRABLE]`. `read_only` makes a
  write fail with `Error::ReadOnly`. A statement that outwaits `lock_timeout` is
  `Error::LockTimeout`; one that outruns `statement_timeout` is `Error::StatementTimeout`.
  `ConnectOptions::lock_timeout` (default 5 s) and `statement_timeout` (default 30 s) are set on every
  connection; a transaction narrows them with `SET LOCAL`, which ends with it.
- **SQLite** is serializable and has no shared cache here: any `isolation(..)` is
  `Error::TransactionIsolation` (Rails raises `TransactionIsolationError` too), and `read_only`,
  `deferrable` and the timeouts are `Error::Unsupported`. `immediate()` is what SQLite does anyway.
- **Inside a transaction** a block cannot change the level: `tx.transaction_with(isolation(x), ..)`
  is `Error::TransactionIsolation` unless `x` is the level the transaction already has.
  `tx.isolation()` / `savepoint.isolation()` answer `Option<Isolation>`.
- **A default level** lives on a handle, never in ambient state: `ConnectOptions::default_isolation`,
  or `db.with_default_isolation(level)?`, a clone of the pool that begins every transaction
  at `level` unless the options name another. A transaction has no method that sets one, so
  "a default set inside an open transaction" does not compile.
  A write on such a handle (`Item::new().create(&scoped)`) runs in a transaction at that level, as Rails
  wraps `create!`. `db.with_lock(&row, TxOptions::new().isolation(..), async |tx, locked| ..)` re-reads
  the row `FOR UPDATE` in a transaction with those options (`record.with_lock(isolation:)`).
- **Joinable** (`TxOptions::new().joinable(false)`, Rails `joinable: false`): `tx.is_joinable()` /
  `sp.is_joinable()` answer `true` unless the transaction or block was begun with `joinable(false)`
  (a harness's fixture transaction is not joinable either). A nested block is always its own savepoint
  (Rails `requires_new: true`), so nothing joins a parent; the flag is what code that asks sees.
  `tx.with_lock(&row, TxOptions::new().joinable(false), async |sp, locked| ..)` is the nested form of
  `db.with_lock`: a savepoint that re-reads the row `FOR UPDATE`, rolled back alone on `Err`.
- **Retry** re-runs the block in a new transaction on `Error::is_retryable()` (a deadlock, a
  serialization failure, a lock timeout), up to `Retry::times(n)` more attempts with jittered backoff, never
  after an outcome-unknown error. The block must be repeatable.

### Lazy transactions

A `transaction` block sends its `BEGIN` with its first statement: a block that runs none sends
nothing, and neither does a savepoint block inside it. A nested block opened while its parent has
written nothing takes no savepoint; if it rolls back, the parent restarts (Rails'
`RestartParentTransaction`). `begin()` and `TxOptions::eager()` send the `BEGIN` at once
(`disable_lazy_transactions!`), `TxOptions::lazy()` makes a guard wait, and `tx.materialize()`
sends it now. A block that joins its parent in Rails is the parent's handle here; a block you
want undone separately is `tx.transaction(..)`.

`tests/to_features.rs` runs this page on SQLite and PostgreSQL (`guide_options_page`).

## 117. Default scopes, `create_with`, `rewhere`, `unscope` and `extending` (DS, D217)

The relation surface of Rails is a handful of methods on one value. Here each is a method on
`Query<M>` and the rows it reads are the ones you ask for; nothing is ambient.

**A query reads up to eight tables.** `join_on::<N, _, _>(cond)` and `left_join_on` extend the
scope one table at a time and the type of the query is the tuple of what it reads, up to
`(T1, .., T8)`. A condition or a projection naming a table outside that tuple does not compile,
and a ninth join does not either.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ds_t1")]
# pub struct T1 { pub id: Id<T1>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t2")]
# pub struct T2 { pub id: Id<T2>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t3")]
# pub struct T3 { pub id: Id<T3>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t4")]
# pub struct T4 { pub id: Id<T4>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t5")]
# pub struct T5 { pub id: Id<T5>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t6")]
# pub struct T6 { pub id: Id<T6>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t7")]
# pub struct T7 { pub id: Id<T7>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t8")]
# pub struct T8 { pub id: Id<T8>, pub k: i32, pub v: i32 }
# async fn run(db: &Db) -> Result<()> {
let q = T1::query()
    .join_on::<T2, _, _>(T2::k.eq(T1::k))
    .join_on::<T3, _, _>(T3::k.eq(T2::k))
    .join_on::<T4, _, _>(T4::k.eq(T3::k))
    .join_on::<T5, _, _>(T5::k.eq(T4::k))
    .join_on::<T6, _, _>(T6::k.eq(T5::k))
    .join_on::<T7, _, _>(T7::k.eq(T6::k))
    .join_on::<T8, _, _>(T8::k.eq(T7::k))
    .filter(T8::v.eq(8));
# Ok(()) }
```

**`rewhere` and `unscope`.** `q.rewhere(cond)` is `unscope(where: columns of cond).where(cond)`:
every earlier condition on a column the new one tests goes, whether it was `=`, `BETWEEN`, `>=`
or `IN`, and a condition on an alias of the column (`alias_attribute`) is the same column.
`rewhere(nil)` is `unscope(Clause::Where)`. `unscope(Model::column)` removes the conditions on one
column, `unscope(Clause::Order)` and the other clauses remove a clause. On an association read,
`related(rel).unscope(Target::col)` reads the link without the target's default scope condition
on `col` (Rails `Target.unscoped { owner.rel }`), because the scope is part of the value, not of
the thread.

**`create_with`.** `q.create_with(shape)` sets the defaults of a row `q.create(..)` starts;
equality conditions of `q` (and of a default scope) are defaults too, and `create_with` wins over
them; `scope_for_create()` reads them back. `scoping()` (§43) keeps a relation as a value you
pass, so `VerySpecialComment.where(post_id: 1).scoping { create }` is
`Comment::filter(..).scoping().all().create(..)`.

**`regroup`.** `Grouped::regroup(keys)` replaces the grouping: `.group_by(a).regroup(b)` groups
by `b`.

**`extending`.** A Rails extension is a module mixed into one relation. Here it is a trait
implemented for the query of one model, in scope where the extension is wanted:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ds_t1")]
# pub struct T1 { pub id: Id<T1>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t2")]
# pub struct T2 { pub id: Id<T2>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t3")]
# pub struct T3 { pub id: Id<T3>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t4")]
# pub struct T4 { pub id: Id<T4>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t5")]
# pub struct T5 { pub id: Id<T5>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t6")]
# pub struct T6 { pub id: Id<T6>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t7")]
# pub struct T7 { pub id: Id<T7>, pub k: i32, pub v: i32 }
# #[model(table = "ds_t8")]
# pub struct T8 { pub id: Id<T8>, pub k: i32, pub v: i32 }
# async fn run(db: &Db) -> Result<()> {
# let db: Db = any();
pub trait Ranked: Sized {
    fn above_one(self) -> Self;
}
impl<L> Ranked for Query<T1, T1, L> {
    fn above_one(self) -> Self { self.filter(T1::v.gt(1)) }
}
let rows = T1::query().above_one().all(&db).await?;
# Ok(()) }
```

`relation.is_a?(Module)` and `extending_values` of a module made at run time have no typed form.

**What a default scope cannot do.** It is `fn(Query<M>) -> Query<M>`: it can filter and order, and
it cannot add a preload (the load list is in the query's type, `known_gap`:
`default-scope-includes`), a join (the table list is in the type, `default-scope-joins`) or a
`select` (it would no longer be a query of rows, `scope-select`). Name the preload where the row
is read: `Developer::query().with(Developer::projects)`.

`tests/ds_features.rs` runs this page on SQLite and Postgres (`guide_ds_page`).

## 118. Reflection is a value, and an extension is a trait (HB, D218)

Rails' `reflect_on_association(:posts)` returns an object. Here the same question is asked of the
relation marker and answered with a plain value: `RelationInfo::describe(Author::posts)`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hb_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_one(essay: Essay, foreign_key = writer_name, primary_key = name)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "hb_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# #[has_and_belongs_to_many(tags: Tag, join_table = "hb_posts_tags")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table = "hb_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Option<Id<Post>>, pub body: String }
# #[model(table = "hb_tags")]
# #[has_and_belongs_to_many(posts: Post, join_table = "hb_posts_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table = "hb_essays")]
# #[belongs_to(writer: Author, foreign_key = writer_name, primary_key = name)]
# pub struct Essay { pub id: Id<Essay>, pub writer_name: Option<String> }
# use loco_orm::load::chain_of;
# use loco_orm::habtm_join_table;
# async fn run(db: &Db) -> Result<()> {
let posts = RelationInfo::describe(Author::posts);
posts.kind;                        // "has_many"        (reflection.macro)
posts.target;                      // "Post"            (reflection.klass)
posts.target_table;                // "hb_posts"        (reflection.table_name)
posts.foreign_key;                 // Some("author_id") (reflection.foreign_key)
posts.association_primary_key;     // Some("id")
posts.active_record_primary_key;   // Some("id")
posts.collection;                  // true              (reflection.collection?)

let comments = RelationInfo::describe(Author::comments);   // has_many :comments, through: :posts
comments.through;                  // true              (a ThroughReflection)
comments.foreign_key;              // None: a through has one per link
chain_of(Author::comments);        // [comments, posts]  (reflection.chain)

RelationInfo::describe(Post::tags).join_table;      // Some("hb_posts_tags")
habtm_join_table("catalog_categories", "catalog_products");  // "catalog_categories_products"
# Ok(()) }
```

`has_and_belongs_to_many(posts: Post)` without `join_table` takes the name Rails derives from the
two table names (`habtm_join_table`: lexical order, a shared `prefix_` or `prefix.` written once);
`join_table = ".."` names it. `foreign_key` and `association_foreign_key` of a reflection are
`RelColumn` values (`.table()`, `.name()`), `counter_cache` on a `has_many` defaults to
`<assoc>_count`, and `post.assoc(Post::comments).size(db)` reads that counter column when it holds
a number. `RelationInfo::nested` is a `through` over more than two links, a habtm counting two. A row that builds a
reflection from a hash of options (`Reflection.create(:has_many, :x, nil, { class_name: .. })`),
passes a class where a string belongs, or asks a model without a key for its primary key has no
Rust form: a target is a type, a relation is a marker and a link needs a key.

An association extension (`has_many :comments do def find_most_recent .. end`, `extend: Mod`,
`-> { extending(Mod) }`) is a trait implemented for the proxy of that one relation. The proxy gives
the collection as a query:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hb_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_one(essay: Essay, foreign_key = writer_name, primary_key = name)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "hb_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# #[has_and_belongs_to_many(tags: Tag, join_table = "hb_posts_tags")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table = "hb_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Option<Id<Post>>, pub body: String }
# #[model(table = "hb_tags")]
# #[has_and_belongs_to_many(posts: Post, join_table = "hb_posts_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table = "hb_essays")]
# #[belongs_to(writer: Author, foreign_key = writer_name, primary_key = name)]
# pub struct Essay { pub id: Id<Essay>, pub writer_name: Option<String> }
# use loco_orm::write::HasManyOf;
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
trait CommentsExtension {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>>;
}
impl CommentsExtension for HasManyOf<'_, post::comments> {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>> {
        self.query().order_by(Comment::id.desc()).first(db).await
    }
}

post.assoc(Post::comments).find_most_recent(db).await?;   // another relation's proxy has no such method
# Ok(()) }
```

`tests/hb_features.rs` runs this page on SQLite and Postgres (`guide_reflection_page`).

## 119. Rows that cannot be written, values that tidy themselves, tokens, and touches that wait (RR, D219)

Five Rails record features that a record-as-value model can state in types.

**`readonly` is a row type.** `Query::readonly()` hands back `Readonly<M>` rows. A `Readonly` row can
be read (`attribute(col)`, `Serialize`, `Debug`) and has no `change`, `delete`, `touch` or
association writer, so Rails' `ReadOnlyRecord` is a compile error. `.writable()` is `readonly(false)`;
`into_writable()` is Rails' `dup`, the one explicit way out.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let rows = Widget::query().order_by(Widget::id).readonly().all(db).await?;   // Vec<Readonly<Widget>>
let code = rows[0].attribute(Widget::code);                                    // Option<String>
// rows[0].change();         // error: no method `change` on `Readonly<Widget>`
let plain = Widget::query().readonly().writable().first(db).await?;           // readonly(false)
# Ok(()) }
```

**`normalizes` is `#[column(normalize = f)]`.** `f` runs on every value a create shape or a changeset
writes to the column (a nullable column's `f` may return `None`); `Model::normalize_<field>(v)` is the
value a finder compares with. A row read from the database is not normalized, and neither are
`update_all`, `insert_many` and `upsert`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# fn titlecase(name: String) -> Option<String> {
#     let name = name.trim();
#     if name.is_empty() {
#         return None;
#     }
#     Some(name.split(' ').map(|word| {
#         let mut chars = word.chars();
#         chars.next().map_or_else(String::new, |first| {
#             first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
#         })
#     }).collect::<Vec<_>>().join(" "))
# }
# fn shout(code: String) -> String { code.trim().to_uppercase() }
# #[model(table = "rr_widgets")]
# pub struct Widget {
#     pub id: Id<Widget>,
#     #[column(normalize = titlecase)]
#     pub name: Option<String>,
#     #[column(normalize = shout)]
#     pub code: String,
#     #[column(secure_token)]
#     pub token: String,
#     #[column(secure_token(length = 36))]
#     pub auth_token: String,
#     pub updated_at: Timestamp,
#     pub created_at: Timestamp,
# }
# async fn run(db: &Db) -> Result<()> {
// #[column(normalize = titlecase)] pub name: Option<String>,    // fn(String) -> Option<String>
// #[column(normalize = shout)]     pub code: String,            // fn(String) -> String

Widget::new().name("fly HIGH").code("  ab1 ").create(db).await?;   // "Fly High", "AB1"
Widget::query().filter(Widget::code.eq(Widget::normalize_code(" ab1"))).one(db).await?;
# Ok(()) }
```

**`has_secure_token` is `#[column(secure_token)]`.** A `String` column gets a random base58 token on
create unless the caller set one; `secure_token(length = 36)` sets the length (under 24 does not
compile), `secure_token(initialize)` puts it in `Model::new()` already. `record.regenerate(Widget::token, db)`
replaces it.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# fn titlecase(name: String) -> Option<String> {
#     let name = name.trim();
#     if name.is_empty() {
#         return None;
#     }
#     Some(name.split(' ').map(|word| {
#         let mut chars = word.chars();
#         chars.next().map_or_else(String::new, |first| {
#             first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
#         })
#     }).collect::<Vec<_>>().join(" "))
# }
# fn shout(code: String) -> String { code.trim().to_uppercase() }
# #[model(table = "rr_widgets")]
# pub struct Widget {
#     pub id: Id<Widget>,
#     #[column(normalize = titlecase)]
#     pub name: Option<String>,
#     #[column(normalize = shout)]
#     pub code: String,
#     #[column(secure_token)]
#     pub token: String,
#     #[column(secure_token(length = 36))]
#     pub auth_token: String,
#     pub updated_at: Timestamp,
#     pub created_at: Timestamp,
# }
# async fn run(db: &Db) -> Result<()> {
# let widget: Widget = any();
// #[column(secure_token)]              pub token: String,       // 24 characters
// #[column(secure_token(length = 36))] pub auth_token: String,
let again = widget.regenerate(Widget::token, db).await?;
# Ok(()) }
```

**`touch(time:)` and `touch_later`.** `touch_at(time, db)` and `touch_columns_at(cols, time, db)` stamp
`time`. `touch_later(db)` inside a transaction queues the `UPDATE`: it goes out once, just before the commit (a savepoint release sends nothing), and a rollback of the savepoint drops it; rows read meanwhile still hold the
old stamps, the row it returns holds the new ones. `belongs_to(.., touch = happy_at)` also stamps the
parent's `happy_at`. `touch_columns` refuses a `#[column(readonly)]` column at compile time.

```rust,ignore
let tx = db.begin().await?;
touched.touch_later(&tx).await?;                    // no statement yet
assert_eq!(touched.reload(&tx).await?.updated_at, then);
tx.commit().await?;                                  // the one UPDATE
```

**Guards, not blocks.** `Model.no_touching { .. }` and `Model.suppress { .. }` are executors you hold:
`let quiet = db.no_touching::<Widget>();` then `widget.touch(&quiet)` leaves the stamps alone, and
`db.suppress::<Widget>()` makes a `create`/`update` through it answer `Error::Suppressed`. Code that
holds another executor is not affected, and there is no thread state to restore.

**`#[transient]` and `readonly` relations.** `#[transient] #[validate(length(min = 1))] nickname: String`
is a field with no column: the create shape and changeset set it, the rules read it, nothing stores it.
`#[has_many(frozen_toys: Toy, foreign_key = pet_id, readonly)]` (Rails `-> { readonly }`) loads
`Readonly<Toy>` rows. `#[column(normalize = f)]` columns normalize in `eq`, `ne`, `in_list`, `update_all`
and `insert_many` as well. A virtual `attribute :x, :decimal` with precision and scale, and a write from
inside a hook, are known gaps (`transient-decimal-cast`, `hook-writes`). `tests/rr_features.rs` runs this page on SQLite and
Postgres (`guide_record_page`); `tests/ui/rr_*.rs` are the programs that must not compile.

## 120. What loco-orm refuses that Rails refuses (SA, D220)

Rails finds these mistakes when the line runs; here the compiler finds them. Each is a trybuild probe (`tests/ui/sa_*.rs`), and `tests/sa_features.rs` runs the page below on SQLite and Postgres (`guide_sa_page`).

**A first or last with no order.** `Edge.all.first` raises `MissingRequiredOrderError` when `Edge` has no key and no `implicit_order`. A model with neither (`key = none`, a view without `#[key]`) is not `Ordered`, and `first`, `last`, `first_n`, `last_n`, `nth` and `nth_last` (and `Edge::first(db)`) do not compile for it. Name the order instead: `first_in_order(order, db)` and `last_in_order(order, db)` add it to the query's own and read one row.

```rust,ignore
#[model(table = "edges", key = none)]
pub struct Edge { pub source_id: i64, pub sink_id: i64 }

Edge::query().first_in_order(Edge::source_id, db).await?;            // Edge.order(:source_id).first
Edge::query().last_in_order(Edge::source_id, db).await?;             // Edge.order(:source_id).last
Edge::filter(Edge::source_id.gt(1)).first_in_order(Edge::sink_id.desc(), db).await?;
// Edge::query().first(db)                                           // does not compile: `Edge` is not `Ordered`
```

**A writer through a collection.** `has_many :comments, through: :posts` writes nothing when the source (`Post#comments`) is a `has_many` or a `has_one`: Rails raises `HasManyThroughCantAssociateThroughHasOneOrManyReflection`. The writers of a through (`push`, `push_with`, `create`, `create_with`, `delete`, `destroy`, `clear`, `replace`, `set_ids`, `set_ids_by`, `first_or_create`, `find_or_create_by`, `delete_all`, and `set` of a `has_one`) only exist when the source is a `belongs_to` (or a polymorphic `source_type`); reading the relation is unchanged. A nested through (a through whose link is itself a through) keeps its writers, which answer `Error::Unsupported`: Rails' `ThroughNestedAssociationsAreReadonly`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "sa_owners")]
# #[has_many(links: Link)]
# #[has_many(tags: Tag, through = links)]
# pub struct Owner { pub id: Id<Owner>, pub name: String }
# #[model(table = "sa_links")]
# #[belongs_to(owner: Owner)]
# #[belongs_to(tag: Tag)]
# pub struct Link { pub id: Id<Link>, pub owner_id: Id<Owner>, pub tag_id: Id<Tag> }
# #[model(table = "sa_tags")]
# pub struct Tag { pub id: Id<Tag>, pub label: String }
# async fn run(db: &Db) -> Result<()> {
# let owner: Owner = any();
# let red: Tag = any();
owner.assoc(Owner::tags).push(&red, db).await?;                      // tags through links, source `Link::tag` is a belongs_to
owner.assoc(Owner::tags).delete(&red, db).await?;
// author.assoc(Author::comments).push(&comment, db)                 // does not compile: `Post::comments` is a has_many
# Ok(()) }
```

**An upsert that copies and sets.** `update(cols)` is Rails' `update_only:` and `set(col, value)` is `on_duplicate:`; Rails raises `ArgumentError` for both. An upsert is in one state or the other, so `update(..).set(..)` and `set(..).update(..)` do not compile. `update` may follow `update`, `set` may follow `set` (or `update_all_columns`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "sa_books")]
# pub struct Book { pub id: Id<Book>, pub isbn: String, pub name: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
Book::upsert(Book::new().isbn("a").name("n").hits(1)).on_conflict(Book::isbn).update(Book::name).update(Book::hits).run(db).await?;
Book::upsert(Book::new().isbn("a").name("n").hits(1)).on_conflict(Book::isbn).set(Book::hits, Book::hits + excluded(Book::hits)).run(db).await?;
// Book::upsert(Book::new().isbn("a").name("n").hits(1)).on_conflict(Book::isbn).update(Book::name).set(Book::hits, 1)   // does not compile
# Ok(()) }
```

**A foreign key the target does not have.** `#[has_one(account: Account, foreign_key = inexistent)]` raises `UnknownAttributeError` on the first write in Rails. The macro reads the key as the target's column (`Account::inexistent`), so a name the target lacks is a compile error; the default `<owner>_id` is checked the same way. A renamed column (`#[column(name = "shop_id")] pub shop_ref: ..`) is found by its database name.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "sa_shops")]
# #[has_many(items: Item, foreign_key = shop_ref)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "sa_items")]
# pub struct Item {
#     pub id: Id<Item>,
#     #[column(name = "shop_id")]
#     pub shop_ref: Id<Shop>,
#     pub name: String,
# }
# async fn run(db: &Db) -> Result<()> {
// #[model(table = "shops")]
// #[has_many(items: Item, foreign_key = shop_ref)]                     // Item::shop_ref, column `shop_id`
// pub struct Shop { pub id: Id<Shop>, pub name: String }
let shop = Shop::query().with(Shop::items).one(db).await?;
# Ok(()) }
```

**Relation names.** A relation expands to an associated constant of the model, so it may not be named like a verb the model already has (`new`, `find`, `create`, `becomes`, `unscoped`, `touch`, `assoc`, ..): the macro says so. Rails' own examples `errors` and `save` shadow nothing here (no model or record method has either name) and are accepted.

**An upsert target that is not unique.** `on_conflict(columns)` must name the primary key or a unique index or constraint (`ON CONFLICT` needs one). Rails raises `ArgumentError` ("No unique index found for ..") before it sends anything; here `run` and `returning` answer `Error::Configuration` with the same message, also before any statement. The table's key and unique indexes are read once per pool and a target that passed is remembered; one that failed is read again, so a migration that adds the index is seen. A partial index is a target only with `target_where`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "sa_books")]
# pub struct Book { pub id: Id<Book>, pub isbn: String, pub name: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
Book::upsert(Book::new().isbn("a").name("n").hits(1)).on_conflict(Book::name).update(Book::hits).run(db).await;   // Err(Configuration("No unique index found for name"))
Book::upsert(Book::new().isbn("a").name("n").hits(1)).on_conflict(Book::isbn).update(Book::name).run(db).await?;   // `isbn` is UNIQUE
# Ok(()) }
```

### Messages, interpolation and human names

`message = "%{attribute} needs %{count}"` interpolates `%{attribute}` and `%{count}`. `Topic::human_name()`
is `model_name.human`, `Topic::title.human_name()` is `human_attribute_name` (`Price estimate`,
`Author name`). `loco_orm::messages::Messages` is the typed form of Rails' translation lookup: build
overrides keyed by `ErrorKind`, model, column or relation and pass it where you render errors:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::error::{ErrorKind, ValidationErrors};
# use loco_orm::messages::Messages;
# async fn run(db: &Db) -> Result<()> {
# let errors: ValidationErrors = any();
let messages = Messages::new()
    .message(&ErrorKind::Taken, "is already used")                         // every model
    .model_message::<Topic>(&ErrorKind::Taken, "is a duplicate topic")      // one model
    .attribute_message(Topic::title, &ErrorKind::Taken, "title is taken");  // one column
let errors = messages.translate::<Topic>(&errors);   // attribute, model, record-wide, global, built-in
# Ok(()) }
```

`messages_and_human_names` in `tests/va_features.rs` runs it. One `Messages` is one locale; locale
fallback (`en-US` to `en`) is a known gap (`i18n-locale`).

### `validates_associated` and `validates_size_of` on a relation

`size(min, max)` and `validate` are options of the relation. The owner is checked together with the
children it holds, built or loaded; no association is read behind your back:

```rust,ignore
#[has_many(pets: Pet, foreign_key = owner_id, size(min = 1, max = 2))]   // validates_size_of
#[belongs_to(topic: Topic, validate)]                                     // validates_associated

owner.valid_with(Owner::pets.holding(&pets))?;                  // a stored owner
shape.validate_children(Owner::pets.holding(&pets))?;           // a new one
```

A failure is filed under the relation: `is invalid`, `too_short`, `too_long`. A `Graph` checks `size(..)`
over what is attached when it validates. `declarative_children` in `tests/va_features.rs` runs it.

## 121. Model-level validation, `valid()` and `validates_associated` (VA, D221)

`#[model(validate = f)]` is Rails' `validate :check`: a function over the whole record, for a rule that
reads two columns or is about no column. `f` takes a `Validator<Self>`; it sees the record as the write
leaves it (the value the write sets, else the stored one) and files errors with `error`, `error_kind`
and `base`. It runs wherever the field rules run (create, update, `insert_many`, `upsert`,
`upsert_many`, `validate()`), after them, and on every update. `validate(with = f, on = create)` limits
it to a context.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# fn not_in_the_past(v: &Validator<Booking>) { let _ = v; }
# #[model(table = "bookings", validate = ends_after_start, validate(with = not_in_the_past, on = create))]
# pub struct Booking { pub id: Id<Booking>, pub starts: i64, pub ends: i64 }
# fn ends_after_start(v: &Validator<Booking>) {
#     if let (Some(starts), Some(ends)) = (v.get(Booking::starts), v.get(Booking::ends)) {
#         if ends <= starts { v.error(Booking::ends, "must be after the start"); }
#     }
# }
# async fn run(db: &Db) -> Result<()> {

# Ok(()) }
```

`record.valid()` is `valid?` on a loaded record: every rule over every column (a changeset checks only
the columns it sets). `errors.associated(Owner::items, results)` files one `is invalid` under the
relation when any of the associated records' own `validate()` / `valid()` failed (Rails
`validates_associated`); `associated_with(.., "message")` is `message:`. A `Uuid` key the application
generates is `#[key] #[column(generate = Uuid::new_v4)] pub id: Uuid`.

`tests/va_features.rs` runs this page on SQLite and Postgres (`guide_model_validate`,
`associated_validation`, `generated_uuid_key`).

`unique(conditions = f)` is Rails' `conditions: -> { where(approved: true) }`: `f` takes the draft
(`fn(&Draft<Topic>) -> Cond<Topic>`) and only the rows it selects can make the value taken.
`unique_conditions` in `tests/va_features.rs` runs it.

## 122. Nested habtm, `set_ids` in the update, polymorphic columns, aggregates (HC, D223)

**Nested attributes over a `has_and_belongs_to_many`.** `nested(..)` takes the options it takes on a
`has_many` (`allow_destroy`, `limit`, `reject_if`, `reject_all_blank`, `index_errors`; `update_only`
is for a single record). A new entry inserts the target and its join row; an `id` updates that
target among the owner's own linked ones (another owner's target is `Error::NestedNotFound`);
`_destroy` removes the join row and leaves the target.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hcf_crews", params)]
# #[has_and_belongs_to_many(members: Member, join_table = "hcf_crews_members", nested(allow_destroy, limit = 2))]
# pub struct Crew { pub id: Id<Crew>, pub name: String }
# #[model(table = "hcf_members", params)]
# #[has_and_belongs_to_many(crews: Crew, join_table = "hcf_crews_members")]
# pub struct Member { pub id: Id<Member>, pub name: Option<String> }
# #[derive(serde::Deserialize)]
# pub struct Form { pub members: NestedMany<MemberParams> }
# async fn run(db: &Db) -> Result<()> {
# let crew: Crew = any();
# let form: Form = any();
Graph::of(&crew).nested(Crew::members, form.members).save(db).await?;
# Ok(()) }
```

**`set_ids` with the update.** `author.update(name: .., post_ids: [..])` is one transaction in Rails;
here it is `Graph::update(..).set_ids(..)`. The row is validated first; the collection is replaced
inside the graph's transaction, so a missing key undoes the row update as well.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hcf_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: Option<String> }
# #[model(table = "hcf_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
# let post: Post = any();
Graph::update(author.change().name("Dave"))
    .set_ids(Author::posts, [post.id])   // a has_many, a through or a habtm
    .save(db)
    .await?;
# Ok(()) }
```

**`foreign_type` and `foreign_key` on a polymorphic reference.** A `#[morph_to]` field owns two
columns, `<field>_type` and `<field>_id`; name others with `foreign_type = col, foreign_key = col`.
The `as` side may state them again, and a disagreement is a compile error. `foreign_type_of(field)`
and `foreign_key_of(field)` are Rails' `reflection.foreign_type` / `foreign_key` of the reference;
`RelationInfo::type_column` is `type` of the `as` link.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hcf_images")]
# pub struct Image {
#     pub id: Id<Image>,
#     #[morph_to(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
#     pub imageable: Imageable,
# }
# #[model(table = "hcf_docs")]
# #[has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)]
# pub struct Doc { pub id: Id<Doc>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let doc: Doc = any();
// #[morph_to(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
// pub imageable: Imageable,
// on Doc: has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)
doc.related(Doc::images).all(db).await?;
# Ok(()) }
```

**Aggregates and counter caches.** `Composed::aggregate()` is the reflection of a `composed_of`
(`aggregate_of::<Model, Value>()`): its name, the value class, the `(column, attribute)` mapping
and `allow_nil`. `counter_cache(column = col, active = false)` on a `has_many` is
`counter_cache: { column:, active: false }`: `RelationInfo::counter_cache` names the column,
`counter_cache_active` is false, and `size` counts rows. `RelationInfo::try_association_primary_key()`
and `try_active_record_primary_key()` raise `Error::UnknownPrimaryKey { model, table }` for a model
without a key, as Rails' readers do.

`tests/hc_features.rs` runs this page on SQLite and Postgres (`guide_nested_habtm`,
`guide_set_ids`, `guide_foreign_type`, `aggregates_and_counter_caches_and_keyless_targets_are_reflected`).

## 125. Conditional DDL, constraints, comments, bulk alters and table names in migrations (MG, D229)

**`if_exists` / `if_not_exists`.** An index, a foreign key and a check already took them (§10.3). The
rest of the migration DSL has a sibling method each, so a call that does nothing when the object is
already (or not) there reads as it does in Rails:

```rust,ignore
s.create_table_if_not_exists("tags", |t| { t.id(); });   // CREATE TABLE IF NOT EXISTS
s.create_table_force("tags", |t| { t.id(); });           // DROP TABLE IF EXISTS, then create (force: true)
s.drop_table_if_exists("tags");
s.drop_tables_if_exists(["tags", "taggings"]);
s.add_column_if_not_exists("posts", "slug", |c| { c.string().null(); });
s.remove_column_if_exists("posts", "slug");
s.add_check_if_not_exists("posts", "positive", "votes >= 0");
s.add_reference("posts", "author_id", "users").if_not_exists();
s.join_table("artists", "musics").if_exists().drop(|_| {});
```

The inverse of a conditional call does only what the call did: going down never drops a table or
column the migration did not make. `create_table_if_not_exists` inverts to a plain `drop_table`,
`add_column_if_not_exists` to a `remove_column` that skips when the call skipped. On SQLite the
column forms read the migrations' catalog (SQLite has no `ADD COLUMN IF NOT EXISTS`). Rails'
`t.remove :c, if_exists: true` and `t.string :c, if_not_exists: true` inside `change_table` raise
`ArgumentError`; here `remove` returns nothing and `ColumnBuilder` has no `if_not_exists`, so they do
not compile.

**Unique and exclusion constraints** (PostgreSQL; SQLite answers `Unsupported`):

```rust,ignore
s.add_unique_constraint("sections", ["position"]).deferrable_immediate().name("unique_position");
s.add_unique_constraint_using_index("sections", "unique_index");   // promote an index
s.remove_unique_constraint("sections", ["position"]);              // inverse: adds it back
s.remove_unique_constraint_named("sections", "unique_position");   // no columns, no inverse
s.add_exclusion_constraint("invoices", "daterange(start_date, end_date) WITH &&")
    .using("gist").where_("start_date IS NOT NULL").deferrable();
s.change_table("sections", |t| { t.unique_constraint(["position"]).deferrable(); });
```

The default names are Rails': `uniq_rails_<hash>` and `excl_rails_<hash>`. `deferrable()` takes no
value (`deferrable: true` does not compile), and `using_index` is its own call (columns and
`using_index` together does not compile).

**Comments** (PostgreSQL; ignored on SQLite): `t.comment("..")` inside `create_table`,
`.comment("..")` on an index, `s.change_table_comment("t", Some("old"), Some("new"))` and
`s.change_column_comment("t", "c", from, to)` (`None` is no comment). Both name both sides, so they
reverse; Rails' one-value form has no inverse and does not exist. `c.no_comment()` in `change_column`
removes a column's comment. The dump writes them back (`t.comment(..)`, `.comment(..)` on columns and
indexes, a primary key's comment on `t.id()`), and writes a check added `NOT VALID` as
`s.add_check_not_valid(..)` after the table.

**Validating a foreign key** added with `.validate(false)`: `s.validate_foreign_key_to("astronauts",
"rockets")` (columns inferred; `.column(..)` / `.name(..)` pick another),
`s.validate_foreign_key_named("astronauts", "fancy_fk")`, `s.validate_constraint("t", "name")`. A key
the table does not have is `Error::Configuration`; SQLite has no unvalidated keys and sends nothing.

**Bulk `change_table`.** `s.change_table_bulk("people", |t| { .. })` is Rails' `bulk: true`: on
PostgreSQL the neighbouring column additions, removals and changes are one `ALTER TABLE` (an index, a
rename or a backfill ends the group; comments follow it); SQLite has no bulk alter and runs them one
by one. It records as one `change_table` operation and its inverse reverses the block. `add_timestamps`
is one statement on PostgreSQL.

**Table name affixes and the bookkeeping tables.** `Migrations::new().table_names(&TableNames::new("p_",
"_s"))` (or `Migrator::table_names`) puts a prefix and suffix around every table the migrations name,
foreign key targets included; an index or key named by default follows its table, a name you gave
stays. `Migrator::ledger_table("changed")` renames `schema_migrations`. `Migrator::environment("test")`
stores the environment in `ar_internal_metadata` (key `environment`) before any migration runs, so it
is there when one fails; `InternalMetadata` reads and writes the table (`get`, `set`, `delete_all_entries`,
`create_table`, `drop_table`), `.enabled(false)` keeps none, and `Migrator::internal_metadata(..)` says
where it lives.

`loco-orm/tests/mg_features.rs` runs this page on SQLite and PostgreSQL
(`guide_conditional_ddl`, `guide_constraints`, `guide_comments`, `guide_validate_foreign_key`,
`guide_bulk_change_table`, `guide_table_names_and_metadata`).

## 126. Query logs, annotate, the statement cache and index-aware uniqueness (QL, D230)

**Query logs** are Rails' `ActiveRecord::QueryLogs`: a `/*key:value,..*/` comment on every statement of
a pool. They are configured on the `Db`, not globally, and the tags are a closed enum plus typed custom
tags (a `TagName` constant and one of four sources), never a string map. Tags are written in name
order, a tag whose value is `None` is dropped, and a comment with no tag is not written.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagFormat, TagName, TagValue};
# const PID: TagName = TagName::new("pid");
# async fn run(db: &Db) -> Result<()> {
# let id: Id<Post> = any();
const REQUEST_ID: TagName = TagName::new("request_id");

db.set_query_logs(
    QueryLogs::new()
        .application("blog")
        .tag(Tag::Application)                       // application:blog
        .tag(Tag::Controller)                        // from the context
        .tag(Tag::Action)
        .tag(Tag::context(REQUEST_ID))               // the context's value under that name
        .tag(Tag::call(PID, || Some(TagValue::Int(std::process::id() as i64))))
        .format(TagFormat::Legacy)                   // or SqlCommenter: key='url%20encoded'
        .prepend(false)                              // true: the comment goes first
        .cache(true),                                // build once per handle
);
let request = db.with_query_context(QueryContext::request("posts", "show").with(REQUEST_ID, "9f2"));
Post::find(id, &request).await?;   // ... /*action:show,application:blog,controller:posts,request_id:9f2*/
# Ok(()) }
```

A Loco app's **context** is the controller and action of the request, or the job: a `QueryContext`
value carried by a `Db` handle (`with_query_context`). There is no thread-local; a transaction,
connection or replica taken from the handle keeps the context. Build one per request (or job) at the
top of the handler and pass that handle down. With `cache(true)` the comment is built once per
handle and again after `set_query_logs`. `clear_query_logs()` turns it off.
`BEGIN`, `SAVEPOINT`, `ROLLBACK TO SAVEPOINT` and `RELEASE SAVEPOINT` carry the comment. `COMMIT` and
`ROLLBACK` are sqlx's own text and stay bare: a divergence from Rails, which tags them too (the remaining
known gap `query-log-control-statements`).

**annotate** writes the comment Arel writes: after the clauses of a select and before `ORDER BY`, at
the end of an `UPDATE` or `DELETE` (`Post::query().annotate("foo").delete_all(db)` ends `/* foo */`).
`*/` and `/*` inside a note are spaced apart; a note's own delimiters are stripped; repeats drop.

**The statement cache** renders a query once. `StatementCache::<Book, (String,)>::new(|(name,)|
Book::filter(Book::name.eq(name)))` builds it with typed slots; `cache.execute(("my book".into(),),
&db)` sends the same SQL text with that value, and the next call's value never reaches this one.
`cache.renders()` is how many times the SQL was rendered (once per dialect used). A slot the query
never uses is `Error::Configuration`. A slot can be a `String`, `i16`/`i32`/`i64`, `Uuid` or an `Id`.

**Index-aware uniqueness.** `#[validate(unique)]` on an unchanged, stored record sends no query only
when a unique, non-partial index over the column and its scope already guards the table, as Rails 7.1+
decides from `schema_cache.indexes`. The index list is read once per pool through schema reflection
(an internal read, not reported to `on_statement`) and forgotten by `db.clear_schema_cache()`. A
`conditions = f`, a `case_insensitive` or an explicit `case_sensitive` always asks.

`tests/ql_features.rs` runs this page on SQLite and Postgres (`guide_query_logs`,
`guide_statement_cache`, `guide_unique_index`).

## 127. `disable_joins`: a `through` read one statement per link (DJ, D231)

`disable_joins` on a `through` relation is Rails' `disable_joins: true`: reading it sends one statement per
link instead of one `JOIN`. It is for a database or a sharding layout where the links live in tables that
cannot be joined; the rows are the same.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "dj_authors")]
# #[has_many(posts: Post)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "dj_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# #[model(table = "dj_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
# let mary: Author = any();
// #[has_many(comments: Comment, through = posts, source = comments)]                    // one JOIN
// #[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]
// SELECT posts.id FROM posts WHERE posts.author_id = ?
// SELECT comments.* FROM comments WHERE comments.post_id IN (?, ?, ..)
let rows = mary.related(Author::no_joins_comments).order_by(Comment::id.asc()).all(db).await?;
let n = mary.related(Author::no_joins_comments).count(db).await?;   // the same two statements, `COUNT(*)`
# Ok(()) }
```

`related(..)` is still a query: `filter`, `order_by`, `limit`, `count`, `first`, `select(..)` apply to the
target. The links before the last are read when a terminal method runs, each by the ids the one before
returned (deduplicated, in the order read, `= ?` for one id and `IN (..)` for several); the last link
is the query's own `WHERE <key> IN (..)`. An owner with no rows on a link costs the statements up to that
link: the next one is not sent. A scope on a link (`scope = |q| ..`) filters and orders that link's
statement, and the relation's own scope the last one, as it does for a joined read.

- **Order.** When the link before the last is ordered and the relation's scope has no order, the last
  statement carries no `ORDER BY`, `LIMIT` or `OFFSET`: the rows are put in the order of the ids and
  `limit(n)` / `first()` are taken in memory (Rails' `DisableJoinsAssociationRelation`). A relation scope
  that orders keeps SQL order, and `reorder` replaces it.
- **Through a `disable_joins` relation.** A relation declared through another `disable_joins`
  relation reads one statement per link of the whole chain (`no_joins_ratings` is three).
- **`with(..)`.** `Author::query().with(Author::no_joins_comments)` reads the owners, then one statement
  per link over every owner's key (no join), and each owner is given its rows.
- **Keys.** The intermediate columns are read without a model: integer, text and uuid keys, composite
  links as row values (`(shop_id, order_id) IN ..`).
- `disable_joins` without `through` is a compile error.

`tests/dj_features.rs` runs this page on SQLite and Postgres (`guide_page`).

## 128. Delegated types, typed events, and what Rails reads from strings (DT, D235)

**`delegated_type`.** Rails' `delegated_type :entryable, types: %w[Message Comment]` is a polymorphic
`belongs_to` plus a set of methods over a string type column. Here the set is typed: the `#[morph_to]`
field is the closed key enum, and `#[delegated_type(role(A, B), over = field)]` on the model names which
of its targets a role delegates to. The two columns are the morph field's (Rails'
`foreign_type:`/`foreign_key:`); a second declaration over the same field is Rails' second
`delegated_type` over the same columns.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "messages")]
# pub struct Message { pub id: Id<Message>, pub subject: String }
# #[model(table = "comments")]
# pub struct Comment { pub id: Id<Comment>, pub body: String }
# #[model(table = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
#[model(table = "entries")]
#[delegated_type(entryable(Message, Comment))]
#[delegated_type(thing(Post), over = entryable)]
pub struct Entry {
    pub id: Id<Entry>,
    #[morph_to(Message, Comment, Post)]
    pub entryable: EntryEntryable,
}
# async fn guide_delegated_page(db: &Db, message: Message) -> Result<()> {
let entry = Entry::new().entryable(message.id).create(db).await?;
let class: EntryEntryableClass = entry.entryable_class();       // Rails `entryable_class`
assert_eq!(class.singular(), "message");                        // `entryable_name`
assert!(entry.is_message() && !entry.is_comment());             // `message?`, `comment?`
let messages = Entry::messages().all(db).await?;                // the scope `Entry.messages`
assert!(messages.iter().any(|m| m.id == entry.id));
let id: Option<Id<Message>> = entry.message_id();              // `message_id`
assert_eq!(id, Some(message.id));
let delegate: Option<Message> = entry.message(db).await?;      // `message`: one explicit load
assert_eq!(delegate.map(|m| m.id), Some(message.id));
let types: &[EntryEntryableClass] = Entry::entryable_types();  // `entryable_types`
assert_eq!(types.len(), 2);
let built = Entry::build_entryable(EntryEntryableClass::Message); // `build_entryable`
assert_eq!(built.class(), EntryEntryableClass::Message);
# Ok(()) }
```

`<role>_class()` is the class of whatever the column holds (so `thing_class()` of a message entry is
`Message`: the types of a declaration limit its predicates and scopes, not the class). `<Key>Class` is a
fieldless enum with `name()` (the stored class name), `singular()` and one `is_<singular>()` per target
(Rails' `StringInquirer`). A type that is not a target of the morph field does not compile. `Entry::DELEGATED`
lists the declarations (`DelegatedInfo { role, types, foreign_type, foreign_key }`). `delegated_type` does not
take `scope:`; the loaded accessor is an explicit `entry.message(db)`, never an implicit load.

**Typed events.** `Db::on_statement` events carry `operation()` (`Select`, `Insert`, `Update`, `Delete`,
`Transaction`, `Other`), `is_async()` (the statement ran for a `load_async` handle) and `lock_wait()` (the
time spent taking a pooled connection, `None` on a connection you hold). `Db::on_instantiation` is Rails'
`instantiation.active_record`: `model()` and `record_count()` per result set, an eager-load JOIN
counting every joined row. A query is already a future, so Rails' `async_*` promises are the
`Future` itself; `load_async` is the handle that starts the query early.

**Rows Rails reads through strings.** `includes` + `joins` that Rails turns into one JOIN is
`.join(Post::comments).eager_load(Post::comments)` (the INNER JOIN is reused). `#[morph_to(A = "polymorphic_a", touch = col)]`
touches `col` on the old and the new target. `RelationInfo::foreign_key_columns(Comment::blog_post)` lists every
column of a composite link; `query_constraints = (..)` on a relation does not compile, with Rails' own
advice (use `foreign_key = (a, b)`). `tests/dt_features.rs` runs this page on SQLite and Postgres
(`guide_delegated_page`).

## 129. Batches ordered per column, `explain`, a join inside `from_query` (BX, D236)

A batch walk over a composite key gives each key column its own direction. `order(o)` is one
direction for every column; `orders([..])` is one per column (`order: [:asc, :desc]`). A different
count is `Error::Configuration` before any statement is sent, and a direction that is not
`BatchOrder::Asc` / `Desc` does not compile (Rails' `order: :invalid` is a runtime `ArgumentError`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "bx_books", key = (author_id, id))]
# pub struct Book { pub author_id: i32, pub id: i32, pub title: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let db: Db = any();
// (author_id, id) walked author ascending, id descending, two rows at a time.
Book::query().in_batches(2).orders([BatchOrder::Asc, BatchOrder::Desc])
    .each_record(&db, async |book| { /* .. */ Ok(()) }).await?;

// `start:` and `finish:` are keys, inclusive, in walk order.
Book::query().in_batches(2).orders([BatchOrder::Asc, BatchOrder::Desc])
    .start((1, 2)).finish((2, 2)).load(true).all(&db).await?;
# Ok(()) }
```

`cursor(Post::title)` or `cursor((Post::author_id, Post::id))` walks by other columns than the key:
typed columns, whose `start` and `finish` are their values (a pair for two columns, so a missing half
does not compile). The columns must include the primary key or cover a full unique index (a partial or
expression index does not count), or the walk fails with `Error::Configuration` ("`:cursor` must include a
primary key or other unique column(s)"). The indexes are read once per pool; `db.clear_schema_cache()`
makes the next walk read them again after you change one.

The condition for the next batch is Rails' own: `a > ? OR a = ? AND b < ?` (strict on every column
but the last, each in its column's direction), on both databases. A query that carries an order of its
own has it dropped by the walk, with a `tracing` warning (target `loco_orm::batches`); `error_on_ignore(true)`
fails instead, and `db.set_error_on_ignored_order(true)` (`ActiveRecord.error_on_ignored_order`) makes that the
default for every walk of the pool, `find_in_batches` included (it is `in_batches(..).load(true)`). Rows already loaded are cut in memory with `loaded.in_batches(of)` (no executor is taken, so no statement can be
sent; `.start(..)`, `.finish(..)`, `.orders([..])`, `.all()`), or `loaded_batches_by(rows, of, start, finish, &[..])`.

`query.explain(&db)` is `Relation#explain`: `EXPLAIN for: <sql> [["$1", "David"]]`, a newline, then the
database's plan (SQLite `EXPLAIN QUERY PLAN`, `id|parent|notused|detail` per row; PostgreSQL `EXPLAIN`,
pretty-printed as Rails does: `QUERY PLAN` centred over a dash rule two wider than the longest line, each plan
line indented one space, an `(N rows)` footer).
Binds are named by position because a bound value carries no column name. `exec_explain(dialect, queries, plan)`
writes the same text for `(sql, binds)` pairs you collected (for instance from an `ExplainRegistry`) and
a function that answers each plan; `ExplainBind::new("wadus", Value::I32(1))` prints `[["wadus", 1]]`.

`from_query` keeps the order of binds when its subquery has a join and conditions of its own: the join's
condition, the subquery's `WHERE`, then the outer `WHERE`.

`tests/bx_features.rs` runs this page on SQLite and Postgres (`guide_batches`, `cursor_sql`,
`composite_find_in_batches`, `custom_cursor`, `guide_explain`, `from_with_join`).

## 130. Index and enum renames, timestamp checks, extensions, virtual tables and more migration DDL (M2, D239)

**Renaming an index.** `s.rename_index("posts", "old_idx", "new_idx")` (or `t.rename_index(..)` in
`change_table`) is `ALTER INDEX` on PostgreSQL and a drop and create on SQLite, so the columns and the
`WHERE` clause stay. It inverts by swapping the names; an index the table does not have, or a name over
the dialect's limit, is `Error::Configuration`.

```rust,ignore
s.add_index("posts", "title").name("old_idx").where_("published");
s.rename_index("posts", "old_idx", "new_idx");
```

**Renaming enum types and values** (PostgreSQL; nothing on SQLite): `s.rename_enum("dog_breed", "breed")`
and `s.rename_enum_value("breed", "retriever", "lab")`. Both values are required (Rails' "without
`from:`" and "without `to:`" are `IrreversibleMigration`; here they do not compile). On SQLite a column of
the enum keeps the old text, so renaming a value that a column uses is `Error::Unsupported`.

**Timestamp checks.** A `Migrator` refuses a migration whose version is not below tomorrow's
`YYYYMMDDHHMMSS` with `Error::InvalidMigrationTimestamp` (a version at or past that bound: 18 digits is, and so is one a month ahead);
a small number such as `1` is fine. `Migrator::validate_migration_timestamps(false)` and
`timestamped_migrations(false)` are Rails' options of the same names.

**Extensions and schemas** (PostgreSQL; `Unsupported` on SQLite): `s.enable_extension("hstore")`,
`s.disable_extension("hstore")` (`disable_extension_cascade` is `force: :cascade`),
`s.create_schema("my_schema")`, `s.drop_schema("my_schema")`; each inverts to its pair. A table in a schema is
named `my_schema.values`, and so is a constraint added to it (`s.add_check("my_schema.values", ..)`); its indexes live in that schema. Reflection (`check_constraints("values")`, `unique_constraints`, `exclusion_constraints`) reads the current schema only, so a same-named table in `my_schema` is not listed. The dump writes `s.enable_extension(..)`.

```rust,ignore
s.enable_extension("citext");
s.create_schema("my_schema");
s.create_table("my_schema.values", |t| { t.id(); t.integer("value").null(); });
s.add_index("my_schema.values", "value");
```

**Checks added `NOT VALID`** in `change_table`: `t.check_not_valid("quantity_check", "quantity > 0")`,
then `t.validate_check("quantity_check")` or `t.validate_constraint("name")`.

**Virtual tables** (SQLite): `s.create_virtual_table("searchables", "fts5", ["content", "meta UNINDEXED"])`;
`s.drop_virtual_table_with("searchables", "fts5", [..])` reverses it. A bare `s.drop_virtual_table("t")` has
no definition and is irreversible.

**`INCLUDE` indexes** (PostgreSQL): `s.add_index("t", "last_name").include(["foo", "bar"])`;
`schema().indexes("t")` returns them as `DbIndex::include`.

**Typed references.** `s.add_reference("taggings", "user_id", "users").key(|c| { c.string(); })` is Rails'
`type: :string`; `t.morph("taggable").key(|c| { c.small_integer(); })` (Rails `limit: 2`) types the polymorphic id.

**Tables from a query.** `s.create_table_as("first_person", "SELECT id FROM people WHERE id = 1")` (raw SQL, as in Rails; the same goes for the module and values of `create_virtual_table`) or
`s.create_table_as_query("first_person", &Person::query().filter(..).select(Person::id))` for a typed query, which writes the
query with its values inline (DDL takes no binds). It inverts to `drop_table`. `s.create_table_force_cascade(..)`
is `force: :cascade`: PostgreSQL `DROP TABLE IF EXISTS .. CASCADE` (a table that a foreign key points at can
then be re-created); SQLite has no `CASCADE`.

**Other.** `t.xml("body")` (PostgreSQL `xml`). `s.primary_key_prefix(PrimaryKeyPrefix::TableNameWithUnderscore)`
names the key `t.id()` makes for the tables after it (`testing_id`; `TableName` is `testingid`); the ledger's
key stays `version`. `migrator.up_matching(|version, name| name == "add_last_name")` and `down_matching(..)`
run only the migrations the closure accepts.

`loco-orm/tests/m2_features.rs` runs this page on SQLite and PostgreSQL (`guide_rename_index`,
`guide_rename_enum`, `migration_versions_are_checked_as_timestamps`, `guide_extensions_and_schemas`,
`guide_validate_check_in_change_table`, `guide_virtual_tables`, `guide_include_index_reflects`,
`guide_reference_key_type`, `guide_create_table_as`, `guide_force_cascade`, `guide_primary_key_prefix`,
`guide_migration_filter`).

## 131. Dirty-tracking remainders, raw connections, optimizer hints and `LIKE` escapes (DY, D240)

A record is a stored row; what Rails keeps in the record, loco-orm keeps in the changeset (`change()`)
or in the `Saved` a write answers. These are the remaining readers.

**Assigning a key.** `person.id = 42; person.save!` is `person.change().rekey(Id::new(42)).update(db)`:
`UPDATE people SET id = 42 .. WHERE id = <stored>`, still guarded by the lock version. A composite key
takes its tuple (`book.change().rekey((42, 42))`). Before the write `attribute_was(Person::id)` answers
the stored key and `attribute(Person::id)` the assigned one. Another row's key is `Error::UniqueViolation`.
`delete` of the record deletes the stored row: the assignment lives in the changeset, which `delete` never reads.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let person: Person = any();
# let db: Db = any();
let moved = person.change().rekey(Id::new(42)).update(&db).await?;
# Ok(()) }
```

**A rolled-back write.** Rails' record is dirty again after `raise ActiveRecord::Rollback`. Take the
`Saved` out of the block and ask it: `saved.rolled_back(original)` is the changeset over the row as it was,
holding each column the write changed (the managed `updated_at` and the lock version are left to the retry);
`first.and_then(second)` takes two saves of one transaction together (each column keeps the earlier `was`
and the later `now`). A changeset and a create shape can also be cloned before the write (`Clone`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let topic: Topic = any();
# let db: Db = any();
let saved = db.transaction(async |tx| {
    let saved = topic.clone().change().title("Ruby on Rails").update_saved(tx).await?;
    tx.set_rollback_only();
    Ok::<_, Error>(saved)
}).await?;
let dirty = saved.rolled_back(topic);                  // topic.changes["title"] == [was, now]
let retried = dirty.update_saved(&db).await?;          // topic.save; topic.saved_changes
# Ok(()) }
```

**A new record's changes.** `Topic::new().title("x")` answers `changes()`, `will_save_change_to(col)` and
`attribute_change(col)` (`(None, Some("x"))`: a new record's `was` is NULL).

**A belongs_to's changes.** `change.association_changed(Book::order)` is `book.order_changed?` (its foreign key
columns, and a polymorphic one's type, differ); `saved.association_previously_changed(Book::order)` is
`order_previously_changed?`. `book.assoc(Book::order).set_saved(&order, db)` assigns and saves, answering the `Saved`.
`record.touch_saved(db)` is `touch` with `saved_changes` (the stamps and a bumped lock version).

**Raw connection.** `db.raw_connection()` takes the connection: lazy transactions are switched off for the pool
(`disable_lazy_transactions!`), so an empty `transaction` block sends `BEGIN` and `COMMIT`; `db.enable_lazy_transactions()`
switches them back. `tx.raw_connection().await?` first sends the `BEGIN` and every `SAVEPOINT`; `.execute(sql)` runs a statement.

**Optimizer hints.** `Post::query().optimizer_hints("NO_INDEX(posts)")` renders `SELECT /*+ NO_INDEX(posts) */ ..`
right after `SELECT` (before `DISTINCT`), joined by a space, deduplicated across `merge`, and sanitised as `annotate` is
(`**//X//**` becomes `** //X// **`, a leading `/*+` and trailing `*/` are stripped).

**`LIKE` escapes.** `sanitize_like(text, escape)` puts `escape` before `%`, `_` and itself;
`LikePattern::literal(text, escape)` is that text with `ESCAPE 'escape'`, so `Post::title.like(LikePattern::literal(term, '!'))`
matches the term literally (Rails `sanitize_sql_like(term, "!")`).

**Timestamps and indexes.** `t.timestamps().null().index()` is `t.timestamps null: true, index: true`: an index on
`created_at` and one on `updated_at` (`index_<table>_on_created_at`, `..._on_updated_at`).

**Refused at compile time.** `#[has_many(.., query_constraints = (a, b))]` and `#[has_one(..)]` with it are errors,
with Rails' sentence: use `foreign_key = (a, b)` instead. `RelationInfo::describe(rel).foreign_key` names the one column of
an ordinary link, and `foreign_key_columns(rel)` every column of a composite one.

`tests/dy_features.rs` runs this page on SQLite and Postgres (`guide_rekey`, `guide_rolled_back`,
`guide_raw_connection`, `guide_hints_and_like`).

## 132. Signed ids and `generates_token_for` (SG, D241)

Rails' `signed_id` and `generates_token_for` hand out a short string that names a record and can
not be forged. Both are built on one message verifier: HMAC-SHA256 over a JSON envelope (the
message, its purpose and its expiry), base64url, compared in constant time. The secret is a value
you pass in (the Loco app builds it from `ctx.config` and gives it to the pool); loco-orm never
reads an environment variable. A pool with no secret answers `Error::Configuration`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let url: &str = any();
# let secret: &str = any();
let db = Db::connect_with(
    ConnectOptions::new(url).message_verifiers(MessageVerifiers::new(secret)?),
).await?;
// later, or in a test:
db.set_message_verifiers(MessageVerifiers::new("another secret")?);
# Ok(()) }
```

**Signed ids.** A stored record signs its key (a number, a string or a composite tuple). A builder has
no `signed_id`, and a keyless model has no `find_signed`, so Rails' "Cannot get a signed_id for a new
record" and `UnknownPrimaryKey` do not compile.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::purpose;
# #[model(table = "sg_users")]
# pub struct User { pub id: Id<User>, pub name: Option<String>, pub digest: Option<String>, pub active: bool }
# async fn run(db: &Db) -> Result<()> {
# let user: User = any();
purpose!(pub Invite = "invite");                          // a purpose is a type

let token = user.signed_id(db)?;
User::find_signed(&token, db).await?;                     // Option<User>: None for a bad, expired or deleted one
User::find_signed_or_fail(&token, db).await?;             // find_signed!: InvalidSignature / NotFound

let invite = user.signed_id_with(db, Signing::new().purpose::<Invite>().expires_in(Duration::from_secs(3600)))?;
User::find_signed_with(&invite, Signing::new().purpose::<Invite>(), db).await?;
User::query().filter(User::active.eq(true)).find_signed(&token, db).await?;   // the relation form
# Ok(()) }
```

The purpose a token carries is the model's name plus yours, so a token for one model never opens
another. `expires_in` is measured on the pool's clock (`ConnectOptions::clock`), the one that stamps
`updated_at`, so a test moves both with one clock; `expires_at` takes an instant. A verifier can
rotate: `MessageVerifier::new(new)?.rotate(old)?.on_rotation(|| ..)`; `Signing::on_rotation` is
the per-call callback. `MessageVerifiers::new(root).for_model::<User>(verifier)` is Rails'
`User.signed_id_verifier = ..`.

**Generated tokens.** A token definition is a type declared for its model; the data its block returns
is embedded and checked again on use, so a changed password digest ends a password-reset token.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::token_for;
# #[model(table = "sg_users")]
# pub struct User { pub id: Id<User>, pub name: Option<String>, pub digest: Option<String>, pub active: bool }
# async fn run(db: &Db) -> Result<()> {
# let user: User = any();
token_for!(pub Login for User = "login");
token_for!(pub PasswordReset for User = "password_reset", expires_in = Duration::from_secs(900),
    data = |user| -> Option<String> { user.digest.clone() });

let token = user.generate_token_for::<PasswordReset, _>(db)?;
User::find_by_token_for::<PasswordReset, _>(&token, db).await?;          // Option<User>
User::find_by_token_for_or_fail::<PasswordReset, _>(&token, db).await?;  // find_by_token_for!
User::query().filter(User::active.eq(true)).find_by_token_for::<Login, _>(&token, db).await?;
# Ok(()) }
```

An unknown purpose, or a purpose another model declared, does not compile (Rails' `KeyError`); nor
does a token on a keyless model. Rails' bytes (Marshal and JSON nested in base64) are not
reproduced: a Loco token is only read by Loco.

`tests/sg_features.rs` runs this page on SQLite and Postgres (`guide_signed_ids`,
`guide_generated_tokens`); the rejected spellings are `tests/ui/sg_*.rs`.

### The prepared-statement registry (MI, D250)

`db.prepared_statements()` lists the SQL every statement the pool has sent (Rails' adapter
`@statements`), least recently used first and as sent, query-log comment included; it holds at most
`statement_cache_capacity` of them. `db.clear_statement_cache().await` is `clear_cache!`: it empties the
list and the driver's cache of every idle connection. Rails leaves an `IN (..)` list and a
`where("sql ?")` out of the registry because it inlines their values; here every value is a bind, so
every statement is listed. `tests/mi_features.rs` runs it (`statement_registry_*`).

### Schema cache files and the result object (MI, D250)

`DatabaseTasks::dump_schema_cache(&db, path)` writes the tables, columns and indexes the database reports as YAML
(`version: 1`, names quoted); `DatabaseTasks::cache_dump_filename(&config, None)` gives the default path and
`clear_schema_cache(path)` removes the file. `raw::select_all(sql).run(&db)` returns a `ResultSet`; build one with
`ResultSet::new(columns, rows, types)` and call `cast_values()`. `CopyOptions::default().on(&db)` numbers copied
migrations from the pool's clock. Errors reading or writing files are `Error::Io { path, kind, message }`.

## 133. Composite keys end to end: key order and `through` writers (CK, D243)

A composite key is the tuple of its columns' types, and the key's order is the one `key = (..)` names, not
the order the struct declares its fields in (Rails' `self.primary_key = [:shop_id, :id]` over a table whose
columns start with `id`):

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table = "carts", key = (shop_id, id))]
pub struct Cart { pub id: i64, pub shop_id: i64, pub title: Option<String> }

# async fn run(db: &Db) -> Result<()> {
Cart::query().first(db).await?;      // ORDER BY shop_id ASC, id ASC LIMIT ?
Cart::find((2, 1), db).await?;       // WHERE shop_id = ? AND id = ? LIMIT ?
# Ok(()) }
```

A `has_many … through` whose hops are composite writes the join row from both links. A column both links name
(a sharded join table's `blog_id`) is set once:

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table = "posts", key = (blog_id, id))]
#[has_many(post_tags: PostTag, foreign_key = (blog_id, post_id))]
#[has_many(tags: Tag, through = post_tags, source = tag)]
pub struct Post { pub blog_id: i32, #[column(default)] pub id: i64, pub title: String }

#[model(table = "post_tags", key = (blog_id, id))]
#[belongs_to(post: Post, foreign_key = (blog_id, post_id))]
#[belongs_to(tag: Tag, foreign_key = (blog_id, tag_id))]
pub struct PostTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub post_id: Option<i64>,
    pub tag_id: Option<i64>,
}

#[model(table = "tags", key = (blog_id, id))]
pub struct Tag { pub blog_id: i32, #[column(default)] pub id: i64, pub name: String }

# async fn run(db: &Db, post: Post, tag: Tag, rust: Tag) -> Result<()> {
post.assoc(Post::tags).push(&tag, db).await?;     // INSERT INTO post_tags (blog_id, post_id, tag_id) ..
post.assoc(Post::tags).create(Tag::new().blog_id(7).name("new"), db).await?;
post.assoc(Post::tags).replace(&[rust.clone()], db).await?;
post.assoc(Post::tags).delete(&rust, db).await?;  // deletes this post's join row only
post.assoc(Post::tags).clear(db).await?;
# Ok(()) }
```

`dependent = nullify` over a composite link and `set` / `clear` of a singular `has_one … through` are built too (§350).
Misuse a type can rule out does not compile: a composite key addressed by a scalar (`Book::find(1_i64, db)`), a
`foreign_key` whose arity differs from the key's (Rails' `CompositePrimaryKeyMismatchError`), and a subquery of
whole rows where one column is expected (`where(id: subquery)` on a composite model).
`tests/ck_features.rs` runs this page on SQLite and Postgres (`guide_composite_through`).

## 134. Default loads and default joins (SC, D246)

Rails' `default_scope { includes(:comments) }` is a **default load list** here: the model names the
relations every `Model::query()` loads, and the output type has the accessors.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# #[model(table = "posts", default_load = [comments])]
# #[has_many(comments: Comment, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let db: Db = any();

let posts = Post::query().order_by(Post::id.asc()).all(&db).await?;
posts[0].comments();                       // already read: no statement
let found = Post::filter(Post::title.eq("a")).first(&db).await?;   // loaded too
# Ok(()) }
```

`Model::query()`, `filter()` and `none()` start from the list. `Model::all`, `first`, `find_by`, `count`, `exists`,
`paginate` and `ids` start from the plain query and return plain rows: they skip the list. `Post::unscoped()` and
`query().unscope_loads()` read the rows alone (Rails `unscoped` / `unscope(:includes)`), and the
type has no accessor then. `with(..)` adds a relation to the default ones; naming one twice does
not compile. `unscope(Clause::..)` never removes the list (it is in the type); `unscope_loads()` does. The relation is a preload (a second statement), as `includes` is without a
reference; the names are identifiers of relations of the same model, never strings.

**A default scope may join.** `requery` turns the joined query back into a query of the model:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::__private::requery;
# #[model(table = "sc_posts")]
# #[has_many(comments: Comment, foreign_key = post_id)]
# pub struct LivePost { pub id: Id<LivePost>, pub title: String }
# #[model(table = "sc_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<LivePost>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
fn approved(q: Query<LivePost>) -> Query<LivePost> {
    requery(q.join(LivePost::comments).filter(Comment::body.eq("ok")))
}
# Ok(()) }
```

The join and its condition are part of every read, `count`, `update_all` and `delete_all` of
`LivePost`; `unscoped()` reads past them. A default scope that orders by a referenced table
(`includes(:developer).order("developers.name").references(:developer)`) is
`requery(q.left_join(..).order_by(Developer::name.asc()))`. Joining an association whose target
has a default scope puts the scope in the join's `ON`.

**Still not a default scope:** a joined load (`eager_load` widens the scope type) and a `select`
(a read would no longer be whole rows): `default-scope-includes` (eager variant), `scope-select`.

`tests/sc_default_load_features.rs` runs this page on SQLite and Postgres (`guide_sc_page`).

## 135. Partial records, a common table or a select read as the model's table, loaded `pluck` (MS, D247)

Rails `select(:id, :body)` returns models with only those attributes; reading another one raises
`MissingAttributeError`. `select_partial` is that read, typed: the rows are `Partial<M>`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
let rows = post.related(Post::comments)
    .order_by(Comment::id.asc())
    .select_partial((Comment::id, Comment::body))      // columns of Comment only, up to 8
    .all(db).await?;
rows[0].attribute_names();        // ["id", "body"]            Rails attributes.keys
rows[0].has(Comment::body);       // true                      Rails has_attribute?
rows[0].get(Comment::body)?;      // the value, at the column's own type (Option<T> if nullable)
rows[0].get(Comment::post_id);    // Err(Error::MissingAttribute { model: "Comment", column: "post_id" })
# Ok(()) }
```

A column of another model, an expression or a name does not compile (use `select` for a tuple of
typed values). A `Partial` has no write API. A grouped read keeps its typed tuple:
`firm.related(Firm::clients).group_by(Client::firm_id).select(Client::firm_id)`, whose `count` is
Rails `size` (which loads the target for a grouped relation; the count is the same number) and whose
`all().len()` is `length`.

**A common table as the model's table.** Rails `Post.with(tagged: ..).from("tagged AS posts")` is
`Post::query().from_cte(&tagged)`: the statement carries the CTE and reads `FROM "tagged" AS "posts"`, so
the query's columns and conditions still name `posts.col`. `merge` carries it, and a merge that brings two
different definitions of one CTE name sends both (the database refuses them, as in Rails); one definition
twice is kept once.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ms_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String, pub tags_count: i32, pub note: Option<String> }
# #[model(table = "ms_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# #[model(table = "ms_tagged")]
# pub struct Tagged { #[key] pub id: Id<Post>, pub title: String, pub tags_count: i32 }
# fn tagged() -> Query<Tagged, Tagged, ()> {
#     Query::<Tagged>::cte(Post::filter(Post::tags_count.gt(0)).select((Post::id, Post::title, Post::tags_count)))
# }
# async fn run(db: &Db) -> Result<()> {
# let tagged = tagged();
let ids = Post::filter(Post::tags_count.gt(1))
    .merge(Post::query().from_cte(&tagged))
    .select(Post::title).all(db).await?;
# Ok(()) }
```

**A select as a table with columns of its own.** `Query::<Shape>::derived(select)` reads
`SELECT .. FROM (<select>) AS "shape"`, where `Shape` is a shape model (as for `Query::cte`) whose fields are the
select's row: Rails `Comment.from(relation, "grouped_comments").group("type").average("post_count")`.

**Joining a select under an alias.** `join_derived::<Shape, _, _, _>(select, condition)` and `left_join_derived` read
`JOIN (<select>) AS "shape" ON ..` (Rails `posts.join(counts.as("counts")).on(..)`); `Shape`'s fields are the select's row,
and its columns can be read in the condition and the projection (they are `Option` after a left join).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ms_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String, pub tags_count: i32, pub note: Option<String> }
# #[model(table = "ms_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# use loco_orm::sql::count;
# #[model(table = "ms_tally")]
# pub struct Tally { #[key] pub n: i64, pub post: Id<Post> }
# async fn run(db: &Db) -> Result<()> {
let counts = Comment::query().group_by(Comment::post_id)
    .select((count().as_(Tally::n), Comment::post_id.as_(Tally::post)));
let rows = Post::query()
    .join_derived::<Tally, _, _, _>(counts, Tally::post.eq(Post::id))
    .order_by(Post::id.asc())
    .select((Post::title, Tally::n)).all(db).await?;   // posts with comments, and their counts
# Ok(()) }
```

**A loaded relation reads its rows.** `let loaded = query.load(&db).await?;` then
`loaded.pluck(Company::new_name)?` and `loaded.pick(..)?` send no statement; an aliased attribute is a second
const of the column, and a NULL in a column typed NOT NULL is `Error::Decode`.

`tests/ms_features.rs` runs this page on SQLite and Postgres (`guide_partial_records`, `guide_cte_as_table`).

## 136. Eager loading and preload statement shape (EP, D248)

**A scope that reads the owner is preloaded one owner at a time.** Rails `has_many :posts_with_signature,
->(author) { where(..) }` is `scope_with = |q, owner| ..`. `with(..)` of it sends the owners' statement
and one statement per distinct owner key, each read as `record.related(..)` reads it; `eager_load`
of it is `Error::Configuration` ("The association scope 'x' is instance dependent ... Eager loading
instance dependent scopes is not supported."), since a join cannot see one owner at a time.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ep_shops")]
# #[has_many(own_items: Item, foreign_key = shop_id,
#     scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "ep_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
let shops = Shop::query().with(Shop::own_items).order_by(Shop::id).all(db).await?;
let first: Vec<&str> = shops[0].own_items().iter().map(|i| i.name.as_str()).collect();
// `Shop::query().eager_load(Shop::own_items)` is a Configuration error.
# Ok(()) }
```

**A limit over a joined collection cuts parents, not rows.** `eager_load(Post::author)` with a
`join` / `left_join` along a `has_many`, then `limit(n)`, picks the parents' keys first, as Rails'
`limited_ids_for` does. An eager load of a single relation with no collection join keeps the plain limit.

**Loaded rows cannot be asked again.** A relation's accessor exists only on a row read with that relation
(`.with(..)`), and it is a plain method with no executor: a "no queries" read of it is guaranteed by the
types, so Rails' `assert_no_queries { record.assoc }` rows are `na(R17)` under D205 with a trybuild probe.
A pool for `rel.available(..)` is typed by the relation, so a row of another model cannot be handed in.

**A `Preloader` reads a `through` hop by hop.** `Preloader::on(rows).with(Shop::north_tags).with(Shop::tags)` sends
one statement per link, each keyed by the previous link's rows, and merges the statements of equal shape
(here the `tags` read of both relations is one statement: three in all). `rel.available(pool)` on a
`through` covers the last link; the middle rows are still read. `Query::with` of a `through` stays one
joined statement. Links with a polymorphic type, a composite key or a scope that joins are read joined.

**A nested `eager_load` is one statement** (`Shop::query().eager_load(Shop::items.eager_load(Item::tags))`,
Rails' `JoinDependency`): every level is joined, the rows are deduplicated per level into the graph, and a
condition or order on a nested table compiles (`.filter(Tag::label.eq(..))`). `with` on the same relation
(`Shop::items.with(Item::tags)`) still preloads the next level, one statement more. A table the tree reads
twice is read under an alias, as Rails' `alias_tracker` names it: `<relation>_<parent table>`, then `_2`, `_3`
(`Shop::query().eager_load(Shop::items.eager_load(Item::tags)).eager_load(Shop::north_items.eager_load(Item::tags))`
reads `items` a second time as `"north_items_shops"` and the `tags` under it as `"tags_items"`; each branch is
read from its own join).
A typed column names the first visit; a filter on the second visit is not addressable (use `eager_load_as` for a
self-join of the root).

`tests/ep_features.rs` runs this page on SQLite and Postgres (`guide_owner_scope_preload`, `hop_by_hop`,
`limited_order`, `belongs_to_owner_scope`, `nested_eager_load`, `nested_alias_eager_load`).

## 137. Decimal transients, `find` messages, validating children in a context (VI, D249)

**Decimal transients.** `#[transient(decimal(precision = 4, scale = 2))]` is Rails' `attribute :n, :decimal,
precision: 4, scale: 2`: the setter takes a float, text or `Decimal` (`DecimalInput`) and stores what the cast
makes of it. A float goes through its shortest decimal text, rounds to the scale (half away from zero) and to
`precision` significant digits; text is parsed (`0` when it is not a number). `range(.., digits = n)` compares the
value and its bounds each rounded to `n` significant digits, which is what `validates_numericality_of` does
(`n` is `Float::DIG`, 15, unless the column says less). A strict bound (`greater_than`) is a `custom = f` rule.

```rust,ignore
#[model(table = "prices")]
pub struct Price {
    pub id: Id<Price>,
    #[transient(decimal(precision = 4, scale = 2))]
    #[validate(range(max = Decimal::new(9999, 2), digits = 4))]
    pub amount: Decimal,
}
let price = Price::new().amount(99.999_f64);   // stored as 100.00: invalid
assert_eq!(price.attribute(Price::amount), Some(Decimal::new(10_000, 2)));
```

**`find` says what it looked for.** `Model::find` and `find_many` answer `Error::NotFound { model, lookup }` (`lookup` is
`Some(KeyLookup { column, ids, found })`; still `is_not_found()`, label `not_found`); its text is Rails' `RecordNotFound#message`:
``Couldn't find Car with 'name'="Hello World!"`` and ``Couldn't find all Cars with 'name': ("a", "b") (found 1
results, but was looking for 2).`` Every other finder (`first!`, `find_by!`, `one`) keeps `Error::NotFound`.
An empty `Cond::any_of([])` renders `1 = 0` (`where(author: [])`); `Cond::never()` stays `FALSE`.

**Validating children in a context.** `Owner::notes.holding(&notes).on(OwnerContext::Audit)` is
`validates_associated :notes, on: :audit`: the check runs only when the owner is validated in that context
(`owner.valid_in_with(OwnerContext::Audit, children)`, `shape.validate_children_in(ctx, children)`), and the
children are then validated in the same context by name (`Valid::check_in(&child, Some("audit"))`), so a child
rule `on = audit` fires. `:create` and `:update` are not passed along (Rails does not either). `.message("..")`
is `message:`; naming `.on(..)` or `.message(..)` makes the check explicit, so it runs whether or not the relation
declares `validate`. `Valid` is public: any type that names the model it stands for and answers `check()` can be
held (Rails' duck-typed `valid?`).

**Message locales.** `Messages::fallback(parent)` names the parent locale's catalogue (`en` for `en-US`): each
scope (attribute, model, record-wide, global) is asked of the whole chain before the next, wider scope is, as
`I18n::Backend::Fallbacks` does. A catalogue is still a value you pass, never ambient state.

`tests/vi_features.rs` runs this page on SQLite and Postgres (`guide_decimal_transient`, `guide_key_not_found`,
`guide_associated_contexts`, `duck_typed_children`, `message_locale_chain`).

## 138. Migration files on disk: `from_dir` and `copy_migrations` (MI, D250)

A migration is a Rust type (§10.1), so a file that Rails would `load` is known here by its name only:
`<version>_<name>[.<scope>].rb|rs`. `Migrations::from_dir` lists a directory (subdirectories
included) the way Rails' `MigrationContext#migrations` does; the migrations it makes do nothing
when run, so status, `up_to`, `current_version` and pending checks work over them, which is what
copying between apps needs.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use std::path::{Path, PathBuf};
# use loco_orm::migrate::{copy_migrations, CopyOptions, Migrations, Migrator};
# async fn run(db: &Db) -> Result<()> {
# let a: PathBuf = any();
# let b: PathBuf = any();
let migrations = Migrations::from_dir("db/migrate")?;                       // one directory
let migrations = Migrations::from_dirs(&[a.as_path(), b.as_path()])?;      // merged by version
Migrator::new(db, migrations).status().await?;

// ActiveRecord::Migration.copy(dest, bukkits: "engine/db/migrate")
let copied = copy_migrations(
    Path::new("db/migrate"),
    &[("bukkits", Path::new("engine/db/migrate"))],
    CopyOptions::default().on_skip(|scope, m| println!("skipped {scope} {}", m.class_name())),
)?;
# Ok(()) }
```

A copy is numbered after the last migration of the destination: at least the current UTC
timestamp, and one more than the last version when that is later (`.at(t)` sets "now"; `.sequential()`
is `timestamped_migrations = false`). Its file is `<version>_<name>.<scope>.<ext>` with a
`# This migration comes from <scope> (originally <version>)` comment after any `frozen_string_literal` /
`coding` magic comment. A name the destination has already is left out; `on_skip` runs when that name
came from another scope. Two files with one version or one name are `Error::Configuration`.

`tests/mi_features.rs` runs this page (`guide_migration_files`).

## 139. `query_constraints`, and a composite key with a NULL component (KQ, D251)

Rails' `query_constraints :clothing_type, :color` names the columns a *row is addressed by* for
`update`, `reload`, `delete` and `destroy`, while the primary key (`id`) stays what `find` and
associations use. `#[model(query_constraints = (a, b))]` is that declaration:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "kq_clothing", query_constraints = (clothing_type, color))]
# pub struct Clothing {
#     pub id: i64,
#     pub clothing_type: String,
#     pub color: String,
#     pub description: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
# let shirt: Clothing = any();
// #[model(table = "clothing_items", query_constraints = (clothing_type, color))]
let shirt = Clothing::find(1, db).await?;                         // WHERE id = 1  (the key)
shirt.clone().reload(db).await?;                                  // WHERE clothing_type = ? AND color = ?
shirt.clone().change().description("Lovely").update(db).await?;   // UPDATE .. WHERE clothing_type = ? AND color = ?
shirt.clone().change().color("blue").update(db).await?;           // SET color = 'blue' WHERE .. color = 'green'
shirt.clone().delete(db).await?;                                  // DELETE .. WHERE clothing_type = ? AND color = ?
Clothing::query_constraints_list();                               // Some(["clothing_type", "color"])
# Ok(()) }
```

A write that changes a constraint column addresses the row by the value the record was read with,
as Rails does (`test_it_is_possible_to_update_parts_of_the_query_constraints_config`). The list
takes one to six fields of the struct, written as field names, never as strings. A child that
keeps its parent's list repeats it and one that overrides it declares its own (a model is one
struct, SPEC §12.32).

A constraint field may be nullable. `Sharded::Comment` is `query_constraints :blog_id, :id` and
loses its `blog_id` when it is taken off its post; the row stays addressable, matched with
`IS NULL`:

```rust,ignore
#[model(table = "sharded_comments", query_constraints = (blog_id, id))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
}

comment.reload(db).await?;      // WHERE blog_id IS NULL AND id = ?   once blog_id is None
```

A composite *key* may have a nullable component too (`Cpk::Order` is created with a NULL
`shop_id`): `key = (shop_id, id)` over `shop_id: Option<i32>` is `CompositeKey<(Option<i32>, i64)>`,
and `Order::find((None, 5), db)` is `WHERE shop_id IS NULL AND id = 5`. A link row is absent only
when a non-nullable component of its key is NULL; a foreign key field has to be `Option<T>`
where the key component is.

Rails derives an association's foreign key from the target's constraints and raises when the list is
longer than two or leaves out the key ("more than 2 attributes", "does not include the primary
key"). Here the foreign key is written, `foreign_key = (blog_id, blog_post_id)`, and its arity and
component types are compile-time checks (`tests/ui/cr_arity.rs`, `kq_nullable_component_fk.rs`).

A relation can also be read from a create shape, before anything is saved (Rails reads an unsaved
record's association by the key it was given, `Cpk::Book.new(id: [1, 10]).chapters`). The shape
holds the columns the relation's first link reads; a column it does not set reaches nothing:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "kq_cbooks", query_constraints = (author_id, id))]
# #[has_many(chapters: Chapter)]
# pub struct Book { pub id: Id<Book>, pub author_id: i32 }
# #[model(table = "kq_cchapters")]
# pub struct Chapter { pub id: Id<Chapter>, pub author_id: i32, pub book_id: Id<Book> }
# #[model(table = "kq_authors")]
# #[has_many(notes: Note, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: Option<String> }
# #[model(table = "kq_notes")]
# #[belongs_to(author: Author)]
# pub struct Note { pub id: Id<Note>, pub author_id: Id<Author>, pub body: Option<String> }
# async fn run(db: &Db) -> Result<()> {
let held = Book::new().author_id(1).id(Id::new(10)).related(Book::chapters).all(db).await?;  // the chapters of book (1, 10)
let none = Book::new().author_id(1).related(Book::chapters).all(db).await?;         // no id: no rows, no statement
let owner = Note::new().author_id(Id::new(7)).related(Note::author).first(db).await?;         // a belongs_to reads its foreign key
# Ok(()) }
```

It reads and never writes: the shape is not a stored row (SPEC §12.7).

`tests/kq_features.rs` runs this page on SQLite and Postgres (`guide_query_constraints`,
`guide_nullable_constraint`, `guide_nullable_key`, `guide_draft_reads`); the rejected spellings are
`tests/ui/kq_*.rs`.

### Carrying a key change into the children

Rails autosaves a loaded `has_one` child with the key it now reads. Here the carry is named on
the changeset, `cascade(relation)`: after the owner's `UPDATE`, in the same transaction, the
relation's rows get the new key (`UPDATE .. SET fk = new WHERE fk = old`). It runs only when a
column of the link moved.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "kq_cr_orders", query_constraints = (shop_id, id))]
# #[has_many(book: CrBook)]
# pub struct CrOrder {
#     #[key]
#     #[column(default)]
#     pub id: i64,
#     pub shop_id: i32,
# }
# #[model(table = "kq_cr_books")]
# pub struct CrBook { pub id: Id<CrBook>, pub shop_id: i32, pub cr_order_id: i64 }
# async fn run(db: &Db) -> Result<()> {
# let order: CrOrder = any();
order.change().shop_id(3).cascade(CrOrder::book).update(db).await?;
# Ok(()) }
```

Only a direct `has_one` / `has_many` can be named (a `belongs_to` or a `through` has no rows to
rewrite and does not compile). A NULL old key sends nothing, a polymorphic link (`as = ..`) also
matches its type column, and a scoped link its scope.

Covered by `guide_cascade_key_change` and `guide_cascade_guards` in `tests/kq_features.rs`.

### A `has_one` through a `has_many`

A `has_one … through` may end on a `has_many` source; it reads the first row, as Rails does. When
the link in the middle is itself a `has_one`, a preload keeps that link's first row per owner
before the next hop, so it never reads the rest.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "kq_writers")]
# #[has_many(articles: Article, foreign_key = writer_id)]
# #[has_one(newest_article: Article, foreign_key = writer_id, scope = |q| q.order_by(Article::id.desc()))]
# #[has_one(first_remark: Remark, through = newest_article, source = remarks)]
# pub struct Writer { pub id: Id<Writer> }
# #[model(table = "kq_articles")]
# #[has_many(remarks: Remark, foreign_key = article_id)]
# pub struct Article { pub id: Id<Article>, pub writer_id: Id<Writer> }
# #[model(table = "kq_remarks")]
# pub struct Remark { pub id: Id<Remark>, pub article_id: Id<Article> }
# async fn run(db: &Db) -> Result<()> {
# let writer: Writer = any();
// #[has_one(first_remark: Remark, through = newest_article, source = remarks)]
let remark = writer.related(Writer::first_remark).first(db).await?;
# Ok(()) }
```

Covered by `guide_has_one_through_many` in `tests/kq_features.rs`.

## 140. Association writers over a held target (AW, D252)

A Rails owner that has already loaded its `has_one` target replaces it without reading it again.
`set_over` is that assignment: you pass the record you hold.

```rust,ignore
// `captain.ship = new` while `captain` holds `old`
captain.assoc(Captain::ship).set_over(Some(&old), &new, db).await?;
```

Assigning the held record sends nothing. Any other record replaces the held one as the relation's
`dependent` says (no `dependent`: its key is cleared) and is saved with the owner's key; no
`SELECT` of the current target is sent. `None` says the owner holds no target, so only the new
record is written. `set` is the same assignment for an owner that holds nothing: it reads the
current target first.

`clear_over(held, db)` is `firm.account = nil` over a held target: with `Some(&held)` the relation's
`dependent` runs on that one record (`delete` here destroys it, so its `before_delete_in` runs inside
the same transaction) and no `SELECT` of the target is sent; with `None` nothing is sent and the
answer is `false`. `before_delete_in` only reads (`E: Executor`): a write there does not compile.

**A hook that reads before a delete.** `Callbacks::before_delete_in(&self, db)` is `before_delete`
with the executor the delete runs on, so a hook can look at the record's associations (Rails
`before_destroy { raise unless students.empty? }`). An `Err` stops the delete; it runs after
`before_delete` and before the chain's `before_destroy` callbacks.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "au_lessons", callbacks)]
# #[has_many(students: Student, foreign_key = lesson_id)]
# pub struct Lesson { pub id: Id<Lesson> }
# #[model(table = "au_students")]
# pub struct Student { pub id: Id<Student>, pub lesson_id: Id<Lesson> }
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Lesson {
    async fn before_delete_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(Lesson::students).exists(db).await? {
            return Err(Error::aborted::<Lesson>(Op::Delete));
        }
        Ok(())
    }
}
# Ok(()) }
```

`tests/aw_features.rs` runs this page on SQLite and Postgres (`guide_example`).

### Joining without the target's default scope

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "uc_posts")]
# #[has_many(special_comments: SpecialComment, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table = "uc_comments")]
# pub struct SpecialComment { pub id: Id<SpecialComment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
// Rails: SpecialComment.unscoped { Post.joins(:special_comments) }
let posts = Post::query().join_unscoped(Post::special_comments).all(db).await?;
let comments = post.related_unscoped(Post::special_comments).all(db).await?;
let eager = Post::query().with(Post::special_comments.unscoped()).all(db).await?;
# Ok(()) }
```

The STI `type IN (...)` condition and the soft-delete term stay; only the target's `default_scope` filter comes off. `join_unscoped` is an `INNER` join and `left_join_unscoped` (D1338) a `LEFT` one; both also drop the scope's own joins (§355). `tests/t3_features.rs` (`unscoped_association`) runs this on SQLite and Postgres.

### 140.5 Collection counters and commit-callback dedupe (AW round 3)

A `has_many` with `counter_cache = col` now moves the owner's counter on `create` (+1), `delete` /
`destroy` (-n), `clear` and `delete_all(Dependent::DeleteAll)` (-n; with no child hook that needs the
rows this is one `DELETE` and one `UPDATE`). When the child's own `belongs_to` or `morph_to` already keeps the same
column, only that side moves it (Rails `inverse_updates_counter_cache?`). `push` of a stored child is
not wired yet. Inside a transaction, writes to one record (same model, same key) from separate instances run their
`after_commit` / `before_commit` callbacks once, for the last instance: a create followed by an
update is one `Create` hearing the final state, and a delete wins over any other op.

## 141. Attribute predicates and `composed_of` assignment (AT, D254)

**Attribute predicates.** Rails' `title?` and `attribute_present?(:title)` are two methods on a record, a create
shape or any value. The column is its typed marker, never a string.

- `row.present(Topic::title)` is `attribute_present?`: `false` for NULL and for an empty string, an empty JSON
  document (`{}`, `[]`) or an empty byte string; `0` and `false` are present, and so is `"  "`.
- `row.predicate(Topic::title)` is `title?`: `false` for NULL, `false`, a zero number and a blank string; `true`
  for anything else (so `"false"` and `"0"` in a text column are `true`: the column is text).
- `use loco_orm::Attribute;` gives the same two methods on a value: `value.present()`, `value.predicate()`, for
  every column type and for `Option` of one. A typed projection of a computed column (`1 = 2`) is a value,
  so `select((Topic::id, val(1).eq(val(2))))` answers `is_test?` as `.predicate()` on the second field.
- A column of another model does not compile.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "at_items")]
# pub struct Item {
#     pub id: Id<Item>,
#     pub title: Option<String>,
#     pub qty: Option<i32>,
#     pub ratio: Option<f64>,
#     pub active: Option<bool>,
#     pub born: Option<Date>,
#     pub at: Option<NaiveDateTime>,
#     pub doc: Option<serde_json::Value>,
# }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::prelude::*;

let shape = Item::new().title("hello there!".to_owned()).qty(0);
assert!(shape.present(Item::title));
assert!(shape.present(Item::qty));                 // 0 is present
assert!(!shape.present(Item::doc));                // never set
let spaces = Item::new().title("  ".to_owned());
assert!(spaces.present(Item::title));              // attribute_present? does not strip
assert!(!spaces.predicate(Item::title));           // title? does
# Ok(()) }
```

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "at_items")]
# pub struct Item {
#     pub id: Id<Item>,
#     pub title: Option<String>,
#     pub qty: Option<i32>,
#     pub ratio: Option<f64>,
#     pub active: Option<bool>,
#     pub born: Option<Date>,
#     pub at: Option<NaiveDateTime>,
#     pub doc: Option<serde_json::Value>,
# }
# async fn run(db: &Db) -> Result<()> {
let stored = Item::new().active(false).create(db).await?;
let found = Item::find(stored.id, db).await?;
assert!(found.present(Item::active));              // false is a value
assert!(!found.predicate(Item::active));           // and is not true
# Ok(()) }
```

```rust,ignore
for (value, expected) in [(None, false), (Some(0), false), (Some(1), true)] {
    let row = Item::new().qty(value).create(&db).await?;
    assert_eq!(Item::find(row.id, &db).await?.predicate(Item::qty), expected);
}
let rows = Item::query()
    .select((Item::id, sql::val(1).eq(sql::val(2)), sql::val(2).eq(sql::val(2))))
    .all(&db)
    .await?;
assert!(!rows[0].1.predicate() && rows[0].2.predicate());
```

**Assigning a value object.** `composed_of` could be read (`Address::compose(&row)`) and filtered
(`Address::matches`); it can now be written. An aggregate that is assignable implements `ComposedWrite`, whose
`decompose` lists one typed `Part` per mapped column (`Part::new(Customer::balance, 100)`; a column of another
model, a key or a read-only column does not compile; `Part::null(col)` needs a nullable column). The changeset
then has:

| Rails | loco-orm |
|---|---|
| `customer.address = address` | `change.compose(&address)` |
| `customer.address = nil` (`allow_nil: true`) | `change.compose_none::<Address>()`, needs `impl ComposedNil` |
| `customer.fullname = "Barnoit Gumbleau"` (`converter:`) | `change.compose_from::<Fullname, _>("Barnoit Gumbleau")`, needs `impl Convert<Customer, &str>` |
| a converter that may answer nil | `change.compose_from_nil::<Gps, _>(input)`, needs `impl ConvertNil<Customer, &str>`; `None` writes NULL |
| `customer.address` after assigning | `change.composed::<Address>()` |

Rails raises `NoMethodError` for nil assigned to an aggregate without `allow_nil` and for a value with no
converter; here the call does not compile. `compose_none` takes no input, so no converter runs for nil
(`gps_conversion_was_run` stays unset). The setters write ordinary columns: `changes()`, `attribute(col)`
and the `UPDATE` see them, and `query.change().compose(&v).update_all(db)` writes a value object to many rows.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{ComposedNil, ComposedWrite, Convert, ConvertNil, Part};
# #[model(table = "at_customers")]
# pub struct Customer {
#     pub id: Id<Customer>,
#     pub name: Option<String>,
#     pub balance: Option<i32>,
#     pub address_street: Option<String>,
#     pub address_city: Option<String>,
#     pub address_country: Option<String>,
#     pub gps_location: Option<String>,
# }
# #[derive(Debug, Clone, PartialEq)]
# pub struct Address { pub street: String, pub city: String, pub country: String }
# impl Composed<Customer> for Address {
#     fn matches(&self) -> Cond<Customer> {
#         Cond::all_of([
#             Customer::address_street.eq(self.street.clone()),
#             Customer::address_city.eq(self.city.clone()),
#             Customer::address_country.eq(self.country.clone()),
#         ])
#     }
#     fn blank() -> Cond<Customer> {
#         Cond::all_of([
#             Customer::address_street.is_null(),
#             Customer::address_city.is_null(),
#             Customer::address_country.is_null(),
#         ])
#     }
#     fn compose(row: &Customer) -> Option<Self> {
#         Some(Self {
#             street: row.address_street.clone()?,
#             city: row.address_city.clone()?,
#             country: row.address_country.clone()?,
#         })
#     }
#     fn aggregate() -> loco_orm::AggregateInfo {
#         loco_orm::AggregateInfo::new::<Customer, Self>("address")
#             .map(Customer::address_street, "street")
#             .map(Customer::address_city, "city")
#             .map(Customer::address_country, "country")
#     }
# }
# async fn run(db: &Db) -> Result<()> {
# let row: Customer = any();
# let elm: Address = any();
impl ComposedWrite<Customer> for Address {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            Part::new(Customer::address_street, self.street.clone()),
            Part::new(Customer::address_city, self.city.clone()),
            Part::new(Customer::address_country, self.country.clone()),
        ]
    }
}
impl ComposedNil<Customer> for Address {
    fn nil() -> Vec<Part<Customer>> {
        vec![
            Part::null(Customer::address_street),
            Part::null(Customer::address_city),
            Part::null(Customer::address_country),
        ]
    }
}

let change = row.change().compose(&elm);
assert_eq!(change.composed::<Address>(), Some(elm));   // in memory, before the write
let saved = change.update(db).await?;
let cleared = saved.change().compose_none::<Address>().update(db).await?;
# Ok(()) }
```

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{ComposedNil, ComposedWrite, Convert, ConvertNil, Part};
# #[model(table = "at_customers")]
# pub struct Customer {
#     pub id: Id<Customer>,
#     pub name: Option<String>,
#     pub gps_location: Option<String>,
# }
# #[derive(Debug, Clone, PartialEq)]
# pub struct Gps { pub gps_location: String }
# impl Composed<Customer> for Gps {
#     fn matches(&self) -> Cond<Customer> { Customer::gps_location.eq(self.gps_location.clone()) }
#     fn blank() -> Cond<Customer> { Customer::gps_location.is_null() }
#     fn compose(row: &Customer) -> Option<Self> {
#         row.gps_location.clone().map(|gps_location| Self { gps_location })
#     }
#     fn aggregate() -> loco_orm::AggregateInfo {
#         loco_orm::AggregateInfo::new::<Customer, Self>("gps_location")
#             .map(Customer::gps_location, "gps_location")
#             .allow_nil()
#     }
# }
# impl ComposedWrite<Customer> for Gps {
#     fn decompose(&self) -> Vec<Part<Customer>> {
#         vec![Part::new(Customer::gps_location, self.gps_location.clone())]
#     }
# }
# impl ComposedNil<Customer> for Gps {
#     fn nil() -> Vec<Part<Customer>> { vec![Part::null(Customer::gps_location)] }
# }
# impl ConvertNil<Customer, &str> for Gps {
#     fn convert(input: &str) -> Option<Self> {
#         (!input.is_empty()).then(|| Self { gps_location: input.to_owned() })
#     }
# }
# #[derive(Debug, Clone, PartialEq)]
# pub struct Fullname { pub first: String, pub last: String }
# impl Fullname {
#     fn to_s(&self) -> String { format!("{} {}", self.first, self.last.to_uppercase()) }
# }
# impl Composed<Customer> for Fullname {
#     fn matches(&self) -> Cond<Customer> { Customer::name.eq(self.to_s()) }
#     fn blank() -> Cond<Customer> { Customer::name.is_null() }
#     fn compose(row: &Customer) -> Option<Self> {
#         let name = row.name.clone()?;
#         let mut parts = name.split(' ');
#         Some(Self {
#             first: parts.next().unwrap_or_default().to_owned(),
#             last: parts.next().unwrap_or_default().to_owned(),
#         })
#     }
#     fn aggregate() -> loco_orm::AggregateInfo {
#         loco_orm::AggregateInfo::new::<Customer, Self>("fullname").map(Customer::name, "to_s")
#     }
# }
# impl ComposedWrite<Customer> for Fullname {
#     fn decompose(&self) -> Vec<Part<Customer>> { vec![Part::new(Customer::name, self.to_s())] }
# }
# impl Convert<Customer, &str> for Fullname {
#     fn convert(input: &str) -> Self {
#         let (first, last) = input.split_once(' ').unwrap_or((input, ""));
#         Self { first: first.to_owned(), last: last.to_owned() }
#     }
# }
# async fn run(db: &Db) -> Result<()> {
# let row: Customer = any();
// impl Convert<Customer, &str> for Fullname {
//     fn convert(input: &str) -> Self { /* split at the first space */ }
// }
let change = row.clone().change().compose_from::<Fullname, _>("Barnoit Gumbleau");   // name = "Barnoit GUMBLEAU"
let gps = row.change().compose_from_nil::<Gps, _>("");                       // "" is nil: gps_location = NULL
# Ok(()) }
```

Not covered: the create shape (`Customer::new().compose(..)`); `Composed`/`ComposedWrite` are written by hand, as `Composed` is.

`loco-orm/tests/at_features.rs` runs this page on SQLite and PostgreSQL (`guide_present_on_a_create_shape`,
`guide_present_with_booleans_and_after_a_round_trip`, `guide_predicates_by_type`, `guide_predicate_of_a_computed_column`,
`guide_compose_writes_every_mapped_column`, `guide_compose_none_writes_null`, `guide_compose_from_runs_the_converter`,
`guide_a_converter_may_answer_nil_and_nil_runs_none`, `compose_in_update_all`); the refusals are the probes `tests/ui/at_*.rs`.

**A store key.** Rails' `store :settings, accessors: [:color, :homepage]` is a field of the typed document
`Json<Settings>`. Dirty tracking stays per column; a *key* is a typed projection of the document, declared once
as a const next to the model. `prefix:` and `suffix:` are the const's name.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Key;
# use serde::{Deserialize, Serialize};
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Settings {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub color: Option<String>,
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub homepage: Option<String>,
# }
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Spouse {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub name: Option<String>,
# }
# #[model(table = "at_users")]
# pub struct Member {
#     pub id: Id<Member>,
#     pub name: Option<String>,
#     pub settings: Option<Json<Settings>>,
#     pub spouse: Option<Json<Spouse>>,
# }
# impl Member {
#     pub const COLOR: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.color.clone());
#     pub const HOMEPAGE: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.homepage.clone());
#     pub const PARTNER_NAME: Key<Self, Spouse, Option<String>> = Key::new(Self::spouse, |s| s.name.clone());
# }
# async fn run(db: &Db) -> Result<()> {
// #[model(table = "users")]
// pub struct Member { id, settings: Option<Json<Settings>>, spouse: Option<Json<Spouse>> }
// Member::COLOR, Member::HOMEPAGE and Member::PARTNER_NAME are `Key` constants over those columns.
let _ = (Member::COLOR, Member::HOMEPAGE, Member::PARTNER_NAME);
# Ok(()) }
```

`Key::new` takes the column constant and a non-capturing accessor: a column that is not a `Json<T>` column of the
model does not compile, and a key of one model does not fit another model's changeset. A changeset (and the
create shape) answers the six dirty methods Rails generates per accessor:

| Rails | loco-orm |
|---|---|
| `color_changed?` | `change.will_save_change_to_key(Member::COLOR)` |
| `color_change` | `change.attribute_change_key(Member::COLOR)`: `Some((was, now))` or `None` |
| `color_was` | `change.attribute_was_key(Member::COLOR)`: `None` when the store column is unchanged, as in Rails |
| `saved_change_to_color?` | `saved.saved_change_to_key(Member::COLOR)` |
| `saved_change_to_color` | `saved.saved_key_change(Member::COLOR)` |
| `color_before_last_save` | `saved.key_before_last_save(Member::COLOR)` |

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Key;
# use serde::{Deserialize, Serialize};
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Settings {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub color: Option<String>,
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub homepage: Option<String>,
# }
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Spouse {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub name: Option<String>,
# }
# #[model(table = "at_users")]
# pub struct Member {
#     pub id: Id<Member>,
#     pub name: Option<String>,
#     pub settings: Option<Json<Settings>>,
#     pub spouse: Option<Json<Spouse>>,
# }
# impl Member {
#     pub const COLOR: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.color.clone());
#     pub const HOMEPAGE: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.homepage.clone());
#     pub const PARTNER_NAME: Key<Self, Spouse, Option<String>> = Key::new(Self::spouse, |s| s.name.clone());
# }
# async fn run(db: &Db) -> Result<()> {
# let john: Member = any();
let change = john.change().settings(Json(Settings { color: Some("red".into()), homepage: None }));
assert!(change.will_save_change_to(Member::settings));            // the column
assert!(change.will_save_change_to_key(Member::COLOR));           // the key
assert!(!change.will_save_change_to_key(Member::HOMEPAGE));       // a sibling key is not changed
assert_eq!(
    change.attribute_change_key(Member::COLOR),
    Some((Some("black".to_owned()), Some("red".to_owned())))
);
# Ok(()) }
```

A key is changed when the column is and the accessor reads a different value from the stored and the new
document: replacing the whole document with one that reads the same color changes the column and not the key, and
assigning the stored value back changes neither. A NULL document reads as `T::default()` (Rails' empty store), so
`Member::new()` has `attribute_was_key(COLOR) == None` (the column is unchanged) and nullifying the store is `(Some("black"), None)`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Key;
# use serde::{Deserialize, Serialize};
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Settings {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub color: Option<String>,
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub homepage: Option<String>,
# }
# #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
# pub struct Spouse {
#     #[serde(default, skip_serializing_if = "Option::is_none")]
#     pub name: Option<String>,
# }
# #[model(table = "at_users")]
# pub struct Member {
#     pub id: Id<Member>,
#     pub name: Option<String>,
#     pub settings: Option<Json<Settings>>,
#     pub spouse: Option<Json<Spouse>>,
# }
# impl Member {
#     pub const COLOR: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.color.clone());
#     pub const HOMEPAGE: Key<Self, Settings, Option<String>> = Key::new(Self::settings, |s| s.homepage.clone());
#     pub const PARTNER_NAME: Key<Self, Spouse, Option<String>> = Key::new(Self::spouse, |s| s.name.clone());
# }
# async fn run(db: &Db) -> Result<()> {
# let john: Member = any();
# let red = Settings { color: Some("red".into()), homepage: None };
let saved = john.change().settings(Json(red)).update_saved(db).await?;
assert!(saved.saved_change_to_key(Member::COLOR));
assert_eq!(saved.saved_key_change(Member::HOMEPAGE), None);
assert_eq!(saved.key_before_last_save(Member::COLOR), Some(Some("black".to_owned())));
# Ok(()) }
```

**`filter_attributes`.** A model's `Debug` is `inspect`, and `{:#?}` is `pretty_print`. A filtered, non-NULL
value shows as `[FILTERED]`; NULL is never filtered. The redacting `Debug` is opt-in: a model without
`filter_attributes` keeps the derived `Debug` and prints every value. `#[model(filter_attributes)]` (bare) redacts
with the process-wide default (below); `filter_attributes = [..]` lists the model's own filters, which replace the
default; `filter_attributes = []` filters nothing.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(
#     table = "at_logins",
#     filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")]
# )]
# pub struct Login {
#     pub id: Id<Login>,
#     pub name: Option<String>,
#     pub password: Option<String>,
#     pub auth_token: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
# let login: Login = any();
// #[model(table = "logins", filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")])]
let shown = format!("{login:?}");   // Login { id: .., name: Some("David"), password: [FILTERED], auth_token: [FILTERED] }
assert_eq!(login.attribute_for_inspect(Login::password), "[FILTERED]");
# Ok(()) }
```

| Rails pattern | loco-orm |
|---|---|
| a symbol or string (partial match on the name) | `AttrFilter::name_contains("auth")`, ignoring case; or exactly one column, `AttrFilter::column(Login::password)` |
| a regexp | `AttrFilter::name_where(\|name\| re.is_match(name))` (loco-orm has no regex dependency) |
| a proc | `AttrFilter::rewrite::<M>(\|column, text\| ..)`: the typed `ColumnRef<M>` and the value's `Debug` text; the result is printed as is |
| `ActiveRecord::Base.filter_attributes = [..]` | `filter::set_default([..])`, a guard that restores the previous default when dropped (`.keep()` leaves it set) |

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::filter;
# #[model(table = "at_plain", filter_attributes)]
# pub struct Plain { pub id: Id<Plain>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let plain: Plain = any();
let _default = filter::set_default([AttrFilter::column(Plain::name)]);
assert!(format!("{plain:?}").contains("name: [FILTERED]"));
let _default = filter::set_default([AttrFilter::rewrite::<Plain>(|column, text| {
    if column.is(Plain::name) { text.chars().rev().collect() } else { text }
})]);
# Ok(()) }
```

The default is one process-wide value (like Rails' `Base.filter_attributes`), so code that sets it concurrently
must take turns. A real value that spells `"[FILTERED]"` prints quoted, so it is told apart from a mask.

`tests/at_features_b.rs` runs this page on SQLite and Postgres (`guide_store_key_changes`,
`guide_store_saved_key_changes`, `guide_model_filter_attributes`, `guide_default_filter_attributes`,
`guide_name_patterns_and_rewrites`).

### Float-backed enums and attribute defaults (D322)

Rails' `enum :rating, { low: 0.0, medium: 0.5, high: 1.0 }` over a float column is `#[db_enum(float)]`: every
variant names its stored value with `#[stored(0.5)]` (a float literal, optionally negative; a missing, integer
or repeated value is a compile error). The column is `Option<Rating>` when it can be NULL; an unknown stored
float is `Error::Decode`, and a value is found by exact equality as Rails' hash lookup does.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::types::DbFloatEnum;
# #[db_enum(float)]
# pub enum Rating {
#     #[stored(0.0)] Low,
#     #[stored(0.5)] Medium,
#     #[stored(1.0)] High,
# }
# #[model(table = "at_rated_books")]
# pub struct Book { pub id: Id<Book>, pub rating: Option<Rating> }
# async fn run(db: &Db) -> Result<()> {
let book = Book::new().rating(Rating::Medium).create(db).await?;   // INSERT .. rating = 0.5
assert_eq!(book.rating.map(|r| r.as_float()), Some(0.5));           // Rails `rating_for_database`
# Ok(()) }
```

An enum default (`enum :status, .., default: :published`) and `attribute :status, default: 2` are the same
`#[column(initial = f)]` of section 146: `new()` already holds the value.

```rust,ignore
fn published() -> Status { Status::Published }

#[model(table = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(initial = published)]
    pub status: Option<Status>,
}
assert_eq!(Book::new().get(Book::status), Some(Status::Published));
```

A label that stands for NULL (`enum :last_read, { forgotten: nil }`) is `Option::None`; the oracle prints it as
the label, and this crate prints `None`.

## 142. Cache keys, `to_param` and secure passwords (BM, D255)

A model declares Rails' `ActiveRecord::Integration` class attributes on `#[model(..)]`, so each is fixed per
model (there is no class-level setting to flip in a test; a second model over the same table has the other
setting). The timestamp a key reads is the largest non-NULL `#[timestamp(updated)]` field, in UTC:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "bm_notes")]
# pub struct Note { pub id: Id<Note>, pub title: String, pub created_at: Timestamp, pub updated_at: Timestamp }
# #[model(table = "bm_notes", cache_versioning, cache_timestamp_format = number, cache_key = "bm/notes")]
# pub struct VersionedNote { pub id: Id<VersionedNote>, pub title: String, pub created_at: Timestamp, pub updated_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
# let note: Note = any();
# let versioned: VersionedNote = any();
note.cache_key();                  // "notes/1-20260108123456123456"
versioned.cache_key();             // "bm/notes/1": stable
versioned.cache_version();         // Some("20260108123456")
versioned.cache_key_with_version(); // "bm/notes/1-20260108123456"
# Ok(()) }
```

A query has the same three, reading the database once (`SELECT COUNT(*), MAX(updated_at) FROM ..`, over a derived
table when the query has a limit, an offset or `DISTINCT`). `collection_cache_versioning` makes the key stable and
sends nothing; the version carries the size and the time. `load_keyed` keeps the rows, and then the key is read
from them:

```rust,ignore
Note::query().cache_key(db).await?;                    // "notes/query-<md5 of the SQL>-2-20260108123456123456"
Note::query().cache_key_with(Note::created_at, db).await?;   // another timestamp column of this model
let rows = Note::query().load_keyed(db).await?;
rows.cache_key();                                      // no statement
```

`to_param` is the key as text; `#[model(to_param = name)]` appends the name, parameterized and cut at 20
characters on a hyphen, and a composite key joins its parts with `param_delimiter`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "bm_firms", to_param = name)]
# pub struct Firm { pub id: Id<Firm>, pub name: Option<String> }
# #[model(table = "bm_orders", key = (shop_id, id))]
# pub struct Order {
#     pub shop_id: i64,
#     #[column(default)]
#     pub id: i64,
# }
# async fn run(db: &Db) -> Result<()> {
# let firm: Firm = any();
firm.to_param();                                      // "4-flamboyant-software"
Order::query().build(Order::new().shop_id(1).id(123)).to_param();   // Some("1_123"); None until the key is set
# Ok(()) }
```

`#[column(secure_password)]` marks the digest column (bcrypt, cost 12; `secure_password(cost = 4)` in tests). `digest` writes it and refuses a password over 72 bytes with a `TooLong` validation error, `authenticate` is Rails'
`authenticate(password)`, and `authenticate_by` finds by the conditions and checks every password. Every password is checked; a stored digest costing more than 16 never matches. A missing or
empty password answers `None` without a statement; a call with no conditions or no password does not compile:

```rust,ignore
#[model(table = "users")]
pub struct User {
    pub id: Id<User>,
    pub token: String,
    #[column(secure_password(cost = 4))] pub password_digest: Option<String>,
    #[column(secure_password(cost = 4))] pub recovery_password_digest: Option<String>,
}

let user = User::new().token("t").password_digest(User::password_digest.digest("abc123").expect("72 bytes at most")).create(db).await?;
User::password_digest.authenticate(&user, "abc123");            // Some(&user)
User::query()
    .authenticate_by(User::token.eq("t"), password(User::password_digest, "abc123"), db)
    .await?;                                                     // Some(user)
```

`tests/bm_features.rs` runs this page on SQLite and Postgres (`guide_cache_keys_page`).

## 143. Serialized documents: `serialize :content, type: Hash` (AT, D254)

Rails' `serialize :content, type: Hash` reads a NULL column as `{}`, not as `nil`. `Json<T>` reads NULL as `None`;
`Serialized<T>` is the document type whose NULL reads as `T::default()`. Declare the column `Option<..>` (it is
nullable in the table); a row that is read is always `Some`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# pub type Hash = BTreeMap<String, String>;
# #[model(table = "at_topics")]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub settings: Option<Serialized<Hash>>,
#     pub tags: Option<Serialized<Vec<String>>>,
#     pub blob: Option<SerializedBlob<Vec<String>>>,
#     pub plain: Option<Json<Hash>>,
# }
# fn hash(pairs: &[(&str, &str)]) -> Hash {
#     pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
# }
# async fn run(db: &Db) -> Result<()> {
let topic = Topic::new().create(db).await?;          // every column is NULL in the table
assert_eq!(topic.settings, Some(Serialized(Hash::new())));
assert_eq!(topic.tags, Some(Serialized(Vec::new())));
assert_eq!(topic.blob, Some(SerializedBlob(Vec::new())));
assert_eq!(topic.plain, None);
# Ok(()) }
```

The JSON text `null` an old writer stored and an empty blob read the same way. Only absence defaults: a document of
another type is `Error::Decode`, and so is a blob that is not JSON.

A document is written as the document, and `None` and the empty document (`{}`, `[]`) are both written as NULL, as
in Rails, so `where(settings: nil)` finds both.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# pub type Hash = BTreeMap<String, String>;
# #[model(table = "at_topics")]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub settings: Option<Serialized<Hash>>,
#     pub tags: Option<Serialized<Vec<String>>>,
#     pub blob: Option<SerializedBlob<Vec<String>>>,
#     pub plain: Option<Json<Hash>>,
# }
# fn hash(pairs: &[(&str, &str)]) -> Hash {
#     pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
# }
# async fn run(db: &Db) -> Result<()> {
let topic = Topic::new().settings(Serialized(hash(&[("color", "blue")]))).create(db).await?;
let cleared = topic.change().settings(None::<Serialized<Hash>>).update(db).await?;
assert_eq!(cleared.settings, Some(Serialized(Hash::new())));       // NULL in the table, `{}` when read
let nulls = Topic::query().filter(Topic::settings.is_null()).all(db).await?;
# Ok(()) }
```

A record that reads NULL as `Some(default)` compares that value, not the NULL, so assigning `None` to it is a change;
keep a column on `Json<T>` when that must stay unchanged. The document type needs `Default`; one without does not
compile.

## 144. Write SQL, touches and the remaining STI rows (D262)

**`remove_column` and indexes (D263).** `remove_column` drops every index that contains the column, on SQLite as on PostgreSQL. Rails' SQLite adapter keeps the index on the remaining columns under its old name; here a migration means one schema on both.

**Long `IN` lists.** A statement that would bind more variables than the driver accepts (SQLite 32766, PostgreSQL 65535; this is the driver's limit, not Rails' `bind_params_length`) is written again with the integer and text values of its `IN` lists as literals. The count is the whole statement's: two lists, or a list plus other binds, switch it together. `Num::filter(Num::id.in_list(ids))` and `not_in_list` work for any length; a list of other types still binds.

**Unbounded decimals.** `t.decimal_unbounded("value_of_e")` declares `numeric` (PostgreSQL) / `decimal` (SQLite) with no precision and scale, and a model declares the column as `Option<Decimal>`.

**Queued parent touches.** In a transaction (a `Db::transaction` closure, a `transaction` block or a `begin_savepoint` guard) the `UPDATE` of a `belongs_to(touch)` parent is queued (Rails `touch_later`): several writes that touch one parent send one `UPDATE` before the outer commit, for a parent with no callbacks. A test harness's fixture transaction sends it with the write. Touches that name different columns are one `UPDATE` with their union and the latest stamp, and a parent deleted in the transaction is not touched. Inside the block the parent still reads its old stamp (`invoice.reload(&block)`), and the `UPDATE` goes out when the block commits; a parent with callbacks of its own is touched at once (SPEC §12 row 45).

**Counter and touch in one `UPDATE`.** `belongs_to(topic, counter_cache = replies_count, touch)` (and `#[morph_to(.., counter_cache = c, touch = col)]`) keeps the count, the stamps and the lock in one statement: `UPDATE cars SET wheels_count = COALESCE(wheels_count, 0) + 1, lock_version = COALESCE(lock_version, 0) + 1, updated_at = ?, wheels_owned_at = ? WHERE id = ?`. A wheel update that does not move its car (`size = 42`) touches alone, as before; moving the reference counts and stamps both cars, one `UPDATE` each.

`tests/d262_features.rs` runs this page (`long_in_list_is_written_as_literals`, `unbounded_decimal_column_declares_numeric`, `parent_touches_in_a_transaction_are_one_update`, `counter_and_touch_are_one_update`).

## 145. Reading a graph before it is saved

`Graph::targets(relation)` answers the records attached under a relation, oldest first, before
anything is written (Rails' `shop.items` on a record being built). Each entry is a typed draft,
never a model value: `is_new()` tells a create shape from a stored record, `marked_for_destruction()`
reads a `Destroy(..)` mark, and `get(Item::name)` reads a column a new record will be written with.
Nothing is read from the database.

```rust
# use loco_orm::prelude::*;
# use loco_orm::Graph;
# fn main() {}
# #[model(table = "shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn guide_targets_page(db: &Db) -> Result<()> {
let graph = Graph::create(Shop::new().name("North"))
    .has_many(Shop::items, Item::new().name("Tea"))
    .has_many(Shop::items, Item::new().name("Mug"));
let names: Vec<Option<String>> = graph.targets(Shop::items).iter().map(|t| t.get(Item::name)).collect();
# let _ = names;
let shop = graph.save(db).await?;
# let _ = shop;
# Ok(()) }
```

A draft that Rails would `mark_for_destruction` is `Graph::create(shape).mark_for_destruction()` (a stored record is `Destroy(record)`): it is not validated, does not count and is never written. `graph.validate_presence_of(Boy::face)` and `validate_absence_of(Boy::interests)` are `validates_presence_of` / `validates_absence_of` over what is attached, marked ones left out.

## 146. Precision and the attributes API (VI, D266)

**Precision.** `#[column(precision = n)]` (n at most 6) is Rails' `precision: n` on a `datetime`/`time` column: the
value is truncated to `n` fractional digits when it is assigned, so what the draft holds is what the database
stores and what a read returns. A column without it keeps what it is given. The migration side (`precision(Some(n))`)
rejects more than six digits with Rails' message.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use chrono::{NaiveDate, Timelike};
# fn time_with_nanos(n: u32) -> NaiveDateTime {
#     NaiveDate::from_ymd_opt(2024, 3, 5)
#         .and_then(|d| d.and_hms_nano_opt(10, 20, 30, n))
#         .expect("a valid time")
# }
# #[model(table = "vi2_events")]
# pub struct Event {
#     pub id: Id<Event>,
#     #[column(precision = 3)]
#     pub starts_at: Option<NaiveDateTime>,
# }
# async fn run(db: &Db) -> Result<()> {
let event = Event::new().starts_at(time_with_nanos(123_456_789));
assert_eq!(event.attribute(Event::starts_at).map(|t| t.nanosecond()), Some(123_000_000));
# Ok(()) }
```

**Attributes.** Rails' `attribute :name, :type, default:` has two halves here. The default is
`#[column(initial = f)]` (`f` is a path to a function returning the value, called again for every `new()`, so a counter
or a clock works like Rails' proc default; `Model::column_defaults()` lists them). The type is an
`Attr<T: AttributeType>` field: `IntegerAttr<f64>` casts `"1.9"` to `1`, `FloatAttr` to `1.9`, `StringAttr<LIMIT>` carries
a limit, `DateTimeAttr<PRECISION, LIMIT, SCALE>` carries the options Rails forwards to the type. `Attr::<T>::cast(input)`
is the user-input cast. A `#[transient]` field takes `initial` too and is not stored.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::types::{Attr, IntegerAttr, StringAttr};
# fn five_hundred() -> Attr<IntegerAttr<f64>> { Attr(500) }
# #[model(table = "vi2_events")]
# pub struct Event {
#     pub id: Id<Event>,
#     #[column(initial = five_hundred)]
#     pub score: Option<Attr<IntegerAttr<f64>>>,
#     pub label: Option<Attr<StringAttr<5>>>,
# }
# async fn run(db: &Db) -> Result<()> {
assert_eq!(Event::new().attribute(Event::score).map(|s| s.0), Some(500));
let event = Event::new().score(Attr::<IntegerAttr<f64>>::cast("1.9").unwrap().unwrap());
assert_eq!(event.attribute(Event::score).map(|s| s.0), Some(1));
# Ok(()) }
```

`Model::attribute_names()` (on a model with `#[transient]` fields) is the column names, then the attributes no column backs (`#[transient]`), as Rails'
`attribute_names`. Casting follows Rails: `IntegerAttr` truncates floats and refuses `NaN` / infinity (Rails'
`FloatDomainError`, here `Error::ValueOutOfRange`); `StringAttr` prints a float the way Ruby does (`1.0`);
`DateTimeAttr` reads `"2020-01-01 10:00:00"`; `AttributeInput` also carries a date, JSON and bytes for custom types.

Not built (known gap): array and range type objects. Not ported (R17): in-place mutation of an attribute (`<<`, SPEC §12.8),
subclasses overriding a parent's attribute (`Class.new(Model)`), and time-zone-aware attributes (all times are UTC).

## 147. `dependent = restrict_with_error` (AG, D392)

Rails' `dependent: :restrict_with_error` refuses to destroy a parent that still has children and puts a message on the
parent's `errors` instead of raising. Here the same option answers the destroy with `Err(Error::Validation)`; nothing is
deleted, and the message is Rails' base error:

```rust,ignore
#[model(table = "firms")]
#[has_many(clients: Client, dependent = restrict_with_error)]
#[has_one(account: Account, dependent = restrict_with_error)]
pub struct Firm { /* .. */ }

let errors = firm.delete(db).await.unwrap_err().validation().unwrap();
assert_eq!(
    errors.full_messages(),
    ["Cannot delete record because dependent clients exist"]
); // has_one: "Cannot delete record because a dependent account exists"
```

`dependent = restrict` is unchanged (`Error::ForeignKeyViolation`, Rails' `DeleteRestrictionError`). On a `through`
association the check runs on the target rows the join reaches, as for `restrict` (`tests/ag_features.rs` covers it). The relation name is humanized (`line_items` is
`line items`). Not built: translating the message through I18n (see `i18n-messages` in GAPS-PP).

## 148. A scope on one link of a `through` (AH, D393)

A relation's `scope = |q: Query<Target>| ..` conditions the last table a `through` reaches. Rails' `-> { where(posts: { title: [..] }) }` on a through names an *intermediate* table instead; loco-orm spells that `scope_on = |q: Query<Link>| ..`. The closure's model annotation picks the link: the first hop that reaches `Link`'s table receives the filter, on `related`, `join` and `with` alike.

```text
#[has_many(misc_post_first_blue_tags: Tag, through = posts, source = first_blue_tags,
    scope_on = |q: Query<Post>| q.filter(Post::title.in_list(MISC_TITLES.map(String::from))))]
```

Naming a model no link of the relation reaches panics the first time the relation is read (not when it is declared), never silently drops the condition.

## 149. Updating each row of a query through its callbacks (QR, D394)

`Query::update_all` is one `UPDATE` and runs no callbacks. Rails' `relation.update(attrs)` loads each row and
updates it as a record, so `before_update`, validations and `after_write` run per row. That is
`Query::update_each`:

```rust,ignore
let rows = Topic::query()
    .filter(Topic::id.in_list([a.id, b.id]))
    .update_each(&tx, |c| c.title("adequaterecord"))
    .await?;
```

The ids form is `Query::update_ids(&tx, [id1, id2], |i, c| c.title(..))` (Rails `relation.update(ids, attrs)`): it finds each key through the model, so the query's own conditions (even `none()`) are not consulted, and a missing key is `NotFound`.

The closure receives each row's changeset and returns it with the columns to write; the answer is the rows as stored.
The first failure (a validation, an `Error::Aborted` from a hook) stops the run and is returned, which is Rails'
`update!`; rows already written stay, so hold a transaction when the run must be all-or-nothing. Rails'
`relation.update(ids, attrs_list)` is `update_ids` above.

A row compared with exactly one tuple renders as Rails writes it: `(a, b).in_list([(1, 2)])` is `a = ? AND b = ?` and `not_in_list` is `NOT (a = ? AND b = ?)`; two or more tuples stay `(a, b) IN ((..), (..))`.

An `order_by` with no limit on `update_all`/`delete_all` stays in the key subselect (`WHERE key IN (SELECT key .. ORDER BY ..)`), as Rails keeps it. `Author::query().all_rows().order_by(Author::id.desc()).change().rekey_with(expr).update_all(&db)` writes the single-column key (`SET id = id + 1`); `rekey_with` panics on a composite or missing key (D394).

A relation's declared `select` has no typed form: a select ends a `Query`, so neither an association scope nor an ambient `Scoped` can hold one, and `select_partial` takes the model's own columns with no loads or string aliases. Port those checks as an explicit chain: `Developer::filter(..).select_partial((Developer::id, Developer::name)).first(&tx)` answers a `Partial` whose `has(col)`, `get(col)` and `attribute_names()` read what the select carried (D394 add. 3).

## 152. Nested entries as targets, and their add callbacks (AG, D392)

`Graph::targets(relation)` lists what a graph holds under a relation, nested entries included. For
`.nested(Pirate::birds, params)` each entry is an `Attached`: `is_new()` for an entry with no id, `key_text()` for the
key an entry names (`{ "id": 7, .. }`, as text), `get(Column)` for the values it assigns and
`marked_for_destruction()` for `_destroy`. A graph holds drafts and reads nothing until it is saved, so there is no
loaded/not-loaded state (Rails `loaded?`) and no `Graph::loaded`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "n2_pirates")]
# #[has_many(birds: Bird, foreign_key = pirate_id, nested(allow_destroy))]
# pub struct Pirate { pub id: Id<Pirate>, pub name: Option<String> }
# #[model(table = "n2_birds", params)]
# #[belongs_to(pirate: Pirate)]
# pub struct Bird { pub id: Id<Bird>, pub pirate_id: Option<Id<Pirate>>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let pirate: Pirate = any();
# let params: NestedMany<BirdParams> = any();
let graph = Graph::of(&pirate).nested(Pirate::birds, params);
for bird in graph.targets(Pirate::birds) {
    if let Some(id) = bird.key_text() { /* an existing bird, `bird.get(Bird::name)` is its new name */ }
}
graph.save(db).await?;
# Ok(()) }
```

`before_add` / `after_add` of a nested relation run for each **new** entry, entry by entry, and not for an update or a
destroy entry. Rails runs them while the attributes are assigned; a graph runs nothing until `save`, so here they run
inside the save, just before the entry is inserted, with `Member::New(values)`. An `Err` from either aborts the whole
save and nothing is written (`tests/ag_nested_callbacks.rs`). A hook is a plain `fn` with no database handle, so a hook
that loads the target (Rails' `before_add` doing `birds.to_a`) is not expressible.

## 150. Drafts from a record and table-name settings (D395)

`Model::new_from(&record)` is Rails' `dup`: a create shape with the record's values, ready to change and
create. The create shape is `Clone`, as a new Rails record is. A column equal to its
`#[column(initial = f)]` value is not a change, so `will_save_change_to` answers as Rails does for a column
default.

```rust,ignore
let copy = Developer::new_from(&developer).name("Bjorn");
let saved = copy.create(db).await?;
```

Rails' `table_name_prefix`, `table_name_suffix` and `pluralize_table_names = false` are written on the model:

```rust,ignore
#[model(table_prefix = "test_", table_suffix = "_x")]   // test_categories_x
pub struct Category { pub id: Id<Category> }
#[model(singular)]                                      // category
pub struct Category2 { pub id: Id<Category2> }
```

There is no run-time setter and a subclass does not inherit a prefix; an explicit `table = ".."` wins.

`cast::<T>(e)` (`use loco_orm::sql::cast`) is `CAST(e AS T)`: `cast::<i64, _>(Client::account_id)` joins a 32-bit foreign key to a 64-bit key.

`AsText<Json<T>>` (or `AsText<Serialized<T>>`) is a document in a `text` column, Rails' `serialize :content` over `text`: it binds as the JSON text, so `Topic::content.eq(AsText(Json(doc)))` and `in_list` compare text with text on PostgreSQL (a bare `Json<T>` binds `jsonb`, and `text = jsonb` does not exist).

`loco_orm::after_all_commit(&[&outer, &inner], f)` is Rails' `ActiveRecord.after_all_transactions_commit`: the blocks (a `Transaction` or `Savepoint`, of any `Db`) are named because there is no ambient connection to ask; `f` runs once every one has committed, is dropped if any rolls back, and runs at once for an empty list.

A hook that writes other rows (`before_save { Book.create; throw :abort }`) is `Callbacks::before_write_in`; it gets an executor that can write, and an `Err` stops the save and, inside a transaction, takes the rows the hook wrote back:

```rust,ignore
async fn before_write_in<E: loco_orm::Primary>(_d: &mut Draft<'_, Self>, op: Op, db: &E) -> Result<()> {
    Book::new().create(db).await?;
    Err(Error::aborted::<Self>(op))
}
```

A commit callback that saves is `before_commit_in(&self, op, tx)` (inside the committing transaction, so its write commits or rolls back with it) or `after_commit_in(&self, op, db)` (on the pool, after the COMMIT). The write an `after_commit_in` makes runs its own `after_commit_in`: guard on `op`, as Rails guards with `on:`.

`chain.before_destroy_by(|row, by_association| ..)` registers a `before_destroy` hook that is told whether the row is being destroyed by its owner's `dependent: :destroy` (a cascade, or a has_one/has_many replace or clear) rather than directly. The hook is a plain `fn` without a record, so the answer is an argument, not ambient state (D392).


A `has_one` with `touch` stamps the owned row at the end of the save, so a child the same graph save inserts is touched too: the owner is inserted, then the child, then the child's `updated_at` is written.

A time in the record dump is `2006-08-01T00:00:00` (a `NaiveDateTime`) or RFC 3339 at full precision (a `Timestamp`), not Rails' `to_json` shape `2006-08-01T00:00:00.000Z`. Changing the dump would change every response, so Rails' shape is opt-in per field: `#[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]` (`serialize` for a non-`Option` field) writes RFC 3339 with milliseconds and a `Z`, a naive time taken as UTC (D404).

`#[model(ignored_columns = ["first_name", "last_name"])]` records the columns the table has and the struct leaves out (Rails `ignored_columns`); `Model::IGNORED_COLUMN_NAMES` reflects them, and a read lists its columns in `to_sql_inline` instead of `"table".*`. `Query::from_table("developers")` (Rails `Developer.from("developers")`) reads `FROM "developers" AS "<model table>"`, so the columns and conditions still name the model's table (D411).

A statement event names its transaction: `StatementEvent::transaction()` is `None` for a statement outside a block and, inside one, the `id` of the `TransactionEvent::Started` the block reported (Rails `payload[:transaction]`). Register `Db::on_transaction` before the block begins; without it the id is not tracked and stays `None`.

## 151. Trimming a model's JSON (serializable_hash, D396)

A model has no `to_json`: derive `serde::Serialize` and, when a response needs fewer columns, wrap the value in
`Serializable` and name columns and relations by their typed constants.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Serializable, Spec};
# #[derive(serde::Serialize)]
# #[model(table = "qc_s_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[derive(serde::Serialize)]
# #[model(table = "qc_s_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
let body = Serializable::new(&author)
    .only(Author::name)
    .include(Author::posts, Spec::new().only(Post::title))
    .to_json()?;
# Ok(()) }
```

`only` beats `except`; an STI subtype's inheritance column is left out unless you ask for it; an included
relation is filtered by its own `Spec`, never the parent's. `.root("author")` wraps the object under a key and
`to_json_list(&authors, &spec, root)` renders a list. Key order is serde's. A `Serialized<T>` column writes the
empty document (`{}`, `[]`) as NULL and reads NULL back as the empty value.

Dirty tracking compares binds: a record read from NULL holds `Some(Serialized(default))`, so assigning `None` to it
counts as a change (NULL against `{}`), where Rails sees none. A model that needs Rails' "nil stays unchanged" keeps
`Json<T>` for that column.

### Composite keys from strings, readonly relations, module table names (D400)

A string id is parsed at the caller boundary into the key's Rust type, then handed to the writer:
`author.assoc(CrAuthor::books).set_ids(parsed, &tx)` and `CrOrder::counters([parsed]).reset(CrOrder::books)` take
`(Id<CrAuthor>, i32)`, not `["1", "2"]`. A `readonly` relation yields `Readonly<T>` rows with no write API. A module's
table prefix or suffix is written on the model: `#[model(table_prefix = "global_")]`, `#[model(table_suffix = "_global")]`;
an explicit `table = ".."` is used as written.

## 154. Unsaved records, translated names, and `belongs_to default:` (SR, D403)

**`unsaved`.** `Post::new().title("x").unsaved(&db)` is Rails' `Post.new(title: "x")` held as a value
(`Unsaved<Post>`): each column as the shape sets it, else the table's own default, else NULL. Two unsaved
records are equal when their columns are. The table defaults are read once per table per `Db`, cached, and
kept out of statement hooks and logs; a migration clears the cache.

**Translated names.** `Messages` takes the I18n names Rails reads from `activerecord.attributes.*`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::messages::Messages;
# use loco_orm::error::ValidationErrors;
# #[model(table = "qc_m_firms")]
# #[has_many(companies: Company, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm> }
# #[model(table = "qc_m_companies")]
# pub struct Company { pub id: Id<Company>, pub firm_id: Option<Id<Firm>> }
# #[model(table = "qc_m_people")]
# #[has_many(references: Reference, foreign_key = person_id)]
# pub struct Person { pub id: Id<Person> }
# #[model(table = "qc_m_references")]
# pub struct Reference { pub id: Id<Reference>, pub person_id: Option<Id<Person>>, pub job_id: Option<i32> }
# async fn run(db: &Db) -> Result<()> {
# let errors: ValidationErrors = any();
let messages = Messages::new()
    .relation_name(Firm::companies, "client companies")              // %{record} of a restrict error
    .nested_attribute_name(Person::references, "job_id", "Job")      // a nested `references.job_id`
    .relation_format(Person::references, "%{message} (%{attribute})");
let texts = messages.full_messages_in(Person::references, &errors);
# Ok(()) }
```

A `restrict` refusal is `ErrorKind::Restricted { relation, many }`; its default text is unchanged ("Cannot
delete record because dependent companies exist"), and a registered relation name replaces the relation word.

**`belongs_to default`.** `#[belongs_to(developer: Developer, foreign_key = developer_id, default = first_developer)]`
names an async fn that picks the parent when the key is NULL, before validation, on create and on update:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Model;
# #[model(table = "qc_developers")]
# pub struct Developer { pub id: Id<Developer>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
async fn first_developer<M: Model, E: Executor>(_draft: &Draft<'_, M>, db: &E) -> Result<Option<Id<Developer>>> {
    Ok(Developer::query().first(db).await?.map(|d| d.id))
}
# Ok(()) }
```

A key the write sets is kept; clearing it (`developer_id(None)`) takes the default again. A single-column
foreign key only.
## 153. Statement names, cache events and the SQL log (IN, D398)

Every statement a model reports carries the name Rails puts in `payload[:name]`: `StatementEvent::name()` is
`Book Load`, `Book Eager Load`, `Book Exists?`, `Book Count` (also a grouped `count`), `Book Pluck`, `Book Create`,
`Book Update`, `Book Destroy`, `Book Update All` or `Book Delete All`; catalog reads are `SCHEMA` and `EXPLAIN` runs
are `EXPLAIN`; raw SQL has no name. `kind()` is the same fact as a `StatementKind`. A read the query cache answers
(`Cached::new(&db)`) is reported too, with `cached()` true, zero `elapsed()` and the cached row count.

`Db::log_statements()` writes Rails' log line for each statement to the `tracing` target `loco_orm::sql` at `DEBUG`:

```text
Developer Load (0.3ms)  SELECT "developers".* FROM "developers" WHERE "developers"."id" IN (?, ?)  [["id", 1], ["id", 2]]
CACHE Developer Load (0.0ms)  SELECT "developers".* FROM "developers"
```

Level gating is `tracing`'s: a subscriber at `INFO` sees nothing. Bind columns are named from the SQL text
(`"id" = ?`, `IN (?, ?)`, `INSERT (cols) VALUES`, `LIMIT ?`; an unnamed bind prints `nil`), a binary bind prints
`<16 bytes of binary data>` and never its bytes, and `SCHEMA` / `EXPLAIN` statements write nothing (`log_line()` is
`None`). `StatementEvent::log_line()`, `loggable_binds()` and `bind_names()` give the pieces without `tracing`.

Not built (known gap): `sql_statements_are_not_squeezed` (Rails collapsing whitespace in a multi-line raw string;
loco-orm sends the text as written), the log-line colouring, and `async_query` (no `load_async`).

Addendum to §153: query-cache answers reach only hooks registered with `Db::on_statement_with_cached` (and `Db::log_statements`). Plain `on_statement` hooks never see `cached()` events, so existing statement counters are unchanged (Rails' own `assert_queries_count` likewise ignores `payload[:cached]`).
### Composite keys from strings, readonly relations, module table names (D400)

A string id is parsed at the caller boundary into the key's Rust type, then handed to the writer:
`author.assoc(CrAuthor::books).set_ids(parsed, &tx)` and `CrOrder::counters([parsed]).reset(CrOrder::books)` take
`(Id<CrAuthor>, i32)`, not `["1", "2"]`. A `readonly` relation yields `Readonly<T>` rows with no write API. A module's
table prefix or suffix is written on the model: `#[model(table_prefix = "global_")]`, `#[model(table_suffix = "_global")]`;
an explicit `table = ".."` is used as written.

Addendum to §153 (D405): `Error::statement()` returns the SQL text of the statement that failed (`Option<&str>`; the binds stay on the statement event). `loco_orm::sql::null::<T>()` is a typed `NULL` for a select list. A raw read that Rails would run through `exec_query` clears the query cache with `raw::select_all(..).dirties_cache()`; plain `raw::select_all` stays cached.

## 155. Protected environments (SR, D408)

`DatabaseTasks::protected_environments(&["staging", "production"])` sets the environments a destructive task refuses
(default `["production"]`); `protected_environment_names()` reads them.

## 156. A morph over a string id column (`id_text`, AH, D415)

```rust
#[morph_to(Author, AhMember, id_text)]
```

`id_text` stores the target's key as text, for a `varchar` id column (Rails' `comments.resource_id` string
column). Reads parse the text back into the key (a value that does not parse is `Error::Decode`); filters
(`eq`, `any_of`) and preloads use the same text form.

Not supported: `has_many(.., as = ..)` over an `id_text` morph.

### `primary_key = column` per target

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "qc_essays")]
# pub struct Essay {
#     pub id: Id<Essay>,
#[morph_to(Author = "Author", primary_key = name)]
pub writer: Option<EssayWriter>,
# }
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

The reference holds the target's `name` column (a `String` field), not its primary key: the
variant carries that `String` (`EssayWriter::Author(author.name.clone())`), the id column stores it as text, and a
preload looks the targets up by that column (`WHERE name IN (..)`). Rails: `belongs_to :writer,
primary_key: :name, polymorphic: true`.

Rules: give it for every target or for none; it does not combine with `id_text` (the column text is already the
reference); the column must be a `String` field of the target (anything else is a compile error). The column
must be unique in the target table: on a duplicate a preload takes the first row. Not supported: `has_many(.., as = ..)`
over such a morph, and `From` conversions of the target models into the key enum.

## 157. Preloading over rows that already carry the relation (`Row`, AH, D431)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Row;
# async fn run(db: &Db) -> Result<()> {
# let tx: Db = any();
# let mary_post: Post = any();
let bob_row = Post::query().with(Post::author).one(db).await?;
let rows = Preloader::spec(Post::author)
    .over(vec![Row::Loaded(bob_row), Row::Plain(mary_post)])
    .run(&tx)
    .await?;
# Ok(()) }
```

`Preloader::spec(preload)` names the relations without rows; `.over(rows)` hands in a mix of `Row::Loaded(..)`,
a row that already has exactly those relations (an earlier preloader's output), and `Row::Plain(model)`. Loaded
rows pass through with no statement; the plain rows are loaded in one batch, and the result keeps the input
order. Rails: a preload over records of which some already have the association loaded.

`OverRows` is a `Participant`, so `.also(..)` groups it with other preloads. Compile-time only: a row's loaded
state is its type, there is no runtime "is it loaded" probe. The loaded level must be the root of the
preload; a loaded middle level of a through chain is not supported.

## 164. Reporting `build` of a deprecated association (`build_on`, HP, D540)

`build` is a pure value (a create shape), so it has no database handle to report a deprecated association to.
`assoc(Rel).build_on(new, &db)` is `build` that first reports the use, as Rails' `build_deprecated_car` does:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_cars")]
# pub struct Car { pub id: Id<Car> }
# #[model(table = "qc_bulbs")]
# #[belongs_to(deprecated_car: Car, foreign_key = car_id, deprecated)]
# pub struct Bulb { pub id: Id<Bulb>, pub car_id: Option<Id<Car>> }
# async fn run(db: &Db) -> Result<()> {
# let bulb: Bulb = any();
let uses = db.on_deprecated_association(|u, _| println!("{}#{}", u.model, u.association));
// reports `Bulb#deprecated_car`, context `UseContext::Method(MethodKind::Build)`
let car = bulb.assoc(Bulb::deprecated_car).build_on(Car::new(), db)?;
# Ok(()) }
```

No statement is sent; `db` only receives the report (and, in `Raise` mode, the error). Available on `has_one` and
`belongs_to` assocs. `MethodKind::Build` renders as `build_<name>` in the warning text.

A counter column against the live related count (`related_count`, `related_count_where`, HP, D1021) is one correlated
statement, with no application-side comparison:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::cast;
# #[model(table = "qc_users")]
# #[has_many(followers: Follow, foreign_key = followee_id)]
# pub struct User { pub id: Id<User>, pub followers_count: i32 }
# #[model(table = "qc_follows")]
# pub struct Follow { pub id: Id<Follow>, pub followee_id: Id<User>, pub status: String }
# async fn run(db: &Db) -> Result<()> {
// SELECT .. FROM "users" WHERE CAST("users"."followers_count" AS BIGINT) <>
//   (SELECT COUNT(*) FROM "follows" WHERE "follows"."followee_id" = "users"."id" AND "follows"."status" = ?)
let drifted = User::filter(
    cast::<i64, _>(User::followers_count)
        .ne(User::followers.related_count_where(Follow::status.eq("accepted"))),
)
.count(db)
.await?;
# Ok(()) }
```

The first `n` rows of each group (`limit_per`, HP, D1022): `ROW_NUMBER() OVER (PARTITION BY ..)` in a derived table, so
the rows are still the model's and preloads still apply:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_users")]
# pub struct User { pub id: Id<User>, pub name: String }
# #[model(table = "qc_posts")]
# pub struct Post { pub id: Id<Post> }
# #[model(table = "qc_likes")]
# #[belongs_to(user: User)]
# pub struct Like { pub id: Id<Like>, pub post_id: Id<Post>, pub user_id: Id<User>, pub created_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
# let post_ids: Vec<Id<Post>> = any();
// the three newest likes of each of three posts, newest first, with their users
let likes = Like::filter(Like::post_id.in_list(post_ids))
    .with(Like::user)
    .limit_per(Like::post_id, (Like::created_at.desc(), Like::id.desc()), 3)
    .all(db)
    .await?;
# Ok(()) }
```

Grouped preloads share one statement when they read the same table: `Preloader::on(favorites).with(AuthorFavorite::author)
.with(AuthorFavorite::favorite_author)` sends one `authors` read for both `belongs_to`, and both accessors then read the
loaded rows without a statement (`inverse-of`, D541).

A through preload reads hop by hop, in the order the includes were written, as Rails' `Preloader` does:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_pirates")]
# #[has_many(treasures: Treasure, foreign_key = pirate_id)]
# #[has_many(treasures_with_annotation: Treasure, foreign_key = pirate_id, scope = |q| q.annotate("yarrr"))]
# #[has_many(treasure_estimates_with_annotation: PriceEstimate, through = treasures_with_annotation, source = price_estimates)]
# pub struct SpacePirate { pub id: Id<SpacePirate> }
# #[model(table = "qc_treasures")]
# #[has_many(price_estimates: PriceEstimate, foreign_key = treasure_id)]
# pub struct Treasure { pub id: Id<Treasure>, pub pirate_id: Option<Id<SpacePirate>> }
# #[model(table = "qc_price_estimates")]
# pub struct PriceEstimate { pub id: Id<PriceEstimate>, pub treasure_id: Option<Id<Treasure>> }
# async fn run(db: &Db) -> Result<()> {
// 1. SELECT pirates.* ... LIMIT 1
// 2. SELECT treasures.* WHERE looter_type = ? AND looter_id = ? /* yarrr */   (the through scope's `annotate`)
// 3. SELECT treasures.* WHERE looter_type = ? AND looter_id = ?               (the plain include)
// no `price_estimates` read: the first hop found no treasure
let pirate = SpacePirate::query()
    .with(SpacePirate::treasure_estimates_with_annotation)
    .with(SpacePirate::treasures)
    .first(db)
    .await?;
# Ok(()) }
```

One owner binds `= ?`, several bind `IN (..)`. A polymorphic link tests its type column on the table it reads, and
the relation's `annotate` comment rides every statement of the chain. The through hop's middle table is read as
`t.*` and its keys are found by column name (`through-annotation-sql`, D542).

### A client deadline for a silent server (`ConnectOptions::client_timeout`, HP, D629)

PostgreSQL only; off by default. When the server stops answering (a dropped route, a stalled proxy), a statement
otherwise waits for the OS. With a deadline each statement round-trip, commit and rollback ends in `ConnectionLost`
and the connection is discarded, so the pool serves the next query:

```rust,ignore
let db = Db::connect_with(
    ConnectOptions::new("postgres://app@db/app").client_timeout(Duration::from_secs(5)),
)
.await?;
// a read: ConnectionLost { phase: BeforeSend }, retryable
// an autocommit write: ConnectionLost { phase: AutocommitWrite }, outcome unknown, not retryable
// in a transaction: ConnectionLost { phase: InTransaction }, retryable, nothing applied
```

### Savepoint names (D621)

```rust,ignore
db.transaction::<_, _, Error>(async |tx| {
    tx.transaction(async |sp| {
        assert_eq!(sp.savepoint_name(), "active_record_1");
        sp.transaction(async |inner| {
            assert_eq!(inner.savepoint_name(), "active_record_2");
            Ok(())
        })
        .await
    })
    .await
})
.await?;
```

Rails: `connection.current_transaction.savepoint_name`. A block savepoint reports `active_record_<depth>`; a named one
(`tx.savepoint("first")`) keeps its name. The outer transaction has no savepoint, so it has no such method.


### Transaction state (D622)

`commit` and `rollback` consume the transaction, so keep a handle to read how it ended:

```rust,ignore
let tx = db.begin().await?;
let handle = tx.handle();
assert_eq!(handle.state(), TransactionState::Open);
tx.rollback().await?;
assert_eq!(handle.state(), TransactionState::RolledBack);
```

## 159. Reading a built row (`Built::read`, CW, D459)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_tags")]
# pub struct Tag {
#     pub id: Id<Tag>,
#     pub name: Option<String>,
#     #[column(default)] pub uses: i32,
#     #[column(default)] pub label: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
let built = Tag::query().filter(Tag::name.eq("a")).build(Tag::new());
built.read(Tag::name);   // Some("a"): the value the relation pins
built.read(Tag::uses);   // Some(0): a NOT NULL column with a database default
built.read(Tag::label);  // None
# Ok(()) }
```

`relation.build` answers a `Built`; `read` gives an attribute the way Rails reads it from the unsaved record. A
column the shape sets reads that value; a `NOT NULL` column with a database default reads the zero of its type;
anything else reads `None`. The schema's literal default is not carried, so a non-zero default reads `None` until
the row is inserted. `get` answers only what the shape set.

## 158. Nested attributes through `create_with` (`Query::create_with_nested`, CW, D495)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_crews", params)]
# #[has_many(sailors: Sailor, foreign_key = crew_id, nested)]
# pub struct Crew { pub id: Id<Crew>, pub name: Option<String> }
# #[model(table = "qc_sailors", params)]
# pub struct Sailor { pub id: Id<Sailor>, pub name: Option<String>, pub crew_id: Option<Id<Crew>> }
# async fn run(db: &Db) -> Result<()> {
# let params: Vec<SailorParams> = any();
let crew = Crew::query()
    .filter(Crew::name.eq("Red"))
    .create_with_nested(Crew::sailors, vec![SailorParams::new().name("Ann")])
    .create(Crew::new(), db)
    .await?;
let (crew, created) = Crew::query()
    .create_with_nested(Crew::sailors, params)
    .find_or_create_by(Crew::name.eq("Blue"), Crew::new().name("Blue"), db)
    .await?;
# Ok(()) }
```

Rails `Parent.create_with(children_attributes: [..])` carries nested params on the relation's create shape. A
relation holds columns, not a graph, so `create_with_nested` answers a `ScopedGraph`: `.nested(..)` adds more
relations, `.create(new, db)` merges the pinned values (`filter(..)` equalities and `create_with`) under `new` and
saves the parent and children in one `Graph` save, and `.find_or_create_by(cond, new, db)` runs the lookup first, so
a hit saves nothing and returns `(row, false)`.

## 160. Association callbacks on built records, and `after_initialize` with the key (CB, D460)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Member, Owner};
# fn log_add(_: Owner<'_, Post>, _m: Member<'_, Person>) -> Result<()> { Ok(()) }
# fn log_added(_: Owner<'_, Post>, _m: Member<'_, Person>) -> Result<()> { Ok(()) }
# fn log_remove(_: Owner<'_, Post>, _m: Member<'_, Person>) -> Result<()> { Ok(()) }
# fn log_removed(_: Owner<'_, Post>, _m: Member<'_, Person>) -> Result<()> { Ok(()) }
# #[model(table = "qc_people")]
# pub struct Person { pub id: Id<Person>, pub first_name: Option<String> }
# #[model(table = "qc_readers")]
# #[belongs_to(person: Person)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Id<Post>, pub person_id: Id<Person> }
# #[model(table = "qc_cars")]
# pub struct Car { pub id: Id<Car> }
# #[model(table = "qc_bulbs", callbacks)]
# pub struct Bulb { pub id: Id<Bulb>, pub car_id: Option<Id<Car>> }
# #[model(table = "qc_posts")]
# #[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person,
           before_add = log_add, after_add = log_added,
           before_remove = log_remove, after_remove = log_removed)]
# pub struct Post { pub id: Id<Post> }
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
let built = post.assoc(Post::people).build_added(Person::new().first_name("Ted"))?;  // callbacks, no write
post.assoc(Post::people).discard_built(&built)?;                                     // remove callbacks

impl Callbacks for Bulb {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_build(|values| { let car_id = values.get(Self::car_id); /* .. */ });
    }
}
# Ok(()) }
```

`build_added` (`HasManyOf`, `HabtmOf`, `ThroughManyOf`) runs `before_add` / `after_add` for a record that is
not stored, as `Member::New(NewValues)`; nothing is written. `discard_built` is the matching
`before_remove` / `after_remove`. Rails: `collection.build` fires the add callbacks and `collection.delete` of a
built record fires the remove ones.

A `through` association's `create` / `linked` also fires the callbacks of the **join** association
(`R::JoinRel`) around the join insert, with the join's values, so a callback on the join relation sees the
target already stored (Rails: the child is visible to the join model's add callbacks).

`Chain::after_build` is `after_initialize` for a record an association builds (`car.build_bulb`,
`car.create_bulb`, `post.comments.build`): it runs after the owner's key and the scope defaults are set, and
reads them from `NewValues`. Rails: `attributes_after_initialize["car_id"]` is the owner's id. `after_initialize`
itself still runs, without the key, when the builder is created.

## 163. Through relations: a link-table filter and `inverse_of`

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "sx_companies")]
# #[has_many(special_contracts: SpecialContract, foreign_key = company_id)]
# #[has_many(special_developers: SpecialDeveloper, through = special_contracts, source = developer)]
# pub struct Company { pub id: Id<Company>, pub name: Option<String> }
# #[model(table = "sx_special_developers")]
# pub struct SpecialDeveloper { pub id: Id<SpecialDeveloper>, pub name: Option<String> }
# #[model(table = "sx_special_contracts")]
# #[belongs_to(company: Company)]
# #[belongs_to(developer: SpecialDeveloper)]
# pub struct SpecialContract {
#     pub id: Id<SpecialContract>,
#     pub company_id: Id<Company>,
#     pub developer_id: Id<SpecialDeveloper>,
# }
# async fn run(db: &Db) -> Result<()> {
# let company: Company = any();
# let tx: Db = any();
let rows = company
    .related(Company::special_developers)
    .filter_link(SpecialContract::id.is_not_null())
    .all(&tx)
    .await?;
# Ok(()) }
```

`filter_link(cond)` adds a condition on a model that one link of the relation joins (the through table of a
`has_many :through`). It panics if no link joins that model. Rails: `where` on the through table.

A through relation may declare `inverse_of = ..`; `inverse_of(Relation)` then reports it. Loaded rows are not
back-filled through a through. Rails: `inverse_of` on a through reflection.

## 161. Naming the second visit of an eager-loaded table (`reads_alias`, EA, D525)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "author_addresses")]
# pub struct AuthorAddress { pub id: Id<AuthorAddress> }
# #[model(table = "authors")]
# #[belongs_to(author_address: AuthorAddress)]
# pub struct Author {
#     pub id: Id<Author>,
#     pub author_address_id: Option<Id<AuthorAddress>>,
#     pub post_id: Option<Id<Post>>,
# }
# #[model(table = "posts")]
# #[belongs_to(author: Author)]
# #[has_many(authors: Author, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>> }
# async fn run(db: &Db) -> Result<()> {
# let tx: Db = any();
alias!(pub AuthorAddressesAuthors = AuthorAddress as "author_addresses_authors");

let posts = Post::query()
    .eager_load(Post::author.eager_load(Author::author_address))
    .eager_load(Post::authors.eager_load(Author::author_address))
    .reads_alias::<AuthorAddressesAuthors>()
    .filter(AuthorAddressesAuthors::col(AuthorAddress::id).is_not_null())
    .order_by(AuthorAddressesAuthors::col(AuthorAddress::id).desc())
    .limit(3)
    .all(&tx)
    .await?;
# Ok(()) }
```

### Reading a result as row hashes (EA, D680)

```rust,ignore
let result = raw::select_all("SELECT id, title FROM posts ORDER BY id").run(&tx).await?;
assert!(result.includes_column("title"));
let first = result.first().unwrap();            // ResultRow: column name -> Cast
assert_eq!(first.keys(), ["id", "title"]);
let last_two = result.last_n(2);                // Vec<ResultRow>, in row order
let n = result.iter().len();                    // each without a block is a sized iterator
```

## 169. A scope that narrows the select list, `reselect` and `merge_select` (MG, D458)

Rails `default_scope { select(:name) }` narrows every query of the model. In Loco a scope is still
`fn(Query<Shop>) -> Query<Shop>`; it narrows with `narrow_select`:

```rust,ignore
fn names_only(q: Query<Shop>) -> Query<Shop> {
    q.narrow_select(Shop::name)
}
// `names_only(Shop::query()).all(db)` is an error: the query no longer reads whole records.
let rows = names_only(Shop::query()).select(Shop::id).all(db).await?; // name, id
let ids = names_only(Shop::query()).reselect(Shop::id).all(db).await?; // id only
let n = names_only(Shop::query()).count(db).await?; // counts the name column
```

`select` adds to a narrowed list, `reselect` replaces it, and a merge or a join ignores it. **merge_select**
(`posts.merge(comments.select(:body))`) merges another projection's conditions and appends its columns:
`Shop::query().join(Shop::items).select(Shop::name).merge_select(Item::query().select(Item::name))` reads
`(String, String)` rows. `tests/mg_query_features.rs` runs this page (`guide_narrowed_scope`).

A projected select can also carry loads: `Post::query().select(upper(Post::title)).eager_load(Post::comments)`
joins the relation (rows stay the projected value), while `.with(Post::comments)` is a no-op there, as in Rails.

## 162. A polymorphic reference's changes (PY, D530)

`change.morph_changed(Comment::author)` is `comment.author_changed?` of a `belongs_to :author,
polymorphic: true`: true when the changeset sets the reference's key column(s) or its kind column.
`saved.morph_previously_changed(Comment::author)` is `author_previously_changed?` of the `Saved` a
write answers. Moving from an `Author` to a `Company` with the same id still changes the kind column,
so both answer true.

```rust,ignore
let assigned = comment.change().author(Some(CommentAuthor::Company(id)));
assert!(assigned.morph_changed(Comment::author));
let saved = assigned.update_saved(&db).await?;
assert!(saved.morph_previously_changed(Comment::author));
```

### A value the column type refuses (D531)

A custom `AttributeType` may refuse to serialise a value (`try_serialize` returns `Err`, Rails'
`serialize` raising). Rails serialises at save, not at assignment, so the value is the model's
value until then: it can be assigned again and read back, and only the write fails, with
`Error::Configuration`, before anything is sent.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::types::{Attr, AttributeInput, AttributeType};
# pub struct Picky;
# impl AttributeType for Picky {
#     type Value = String;
#     type Db = String;
#     fn cast(input: AttributeInput) -> Result<Option<String>> {
#         Ok(match input {
#             AttributeInput::Text(text) => Some(text),
#             _ => None,
#         })
#     }
#     fn deserialize(db: String) -> String {
#         db
#     }
#     fn serialize(value: &String) -> String {
#         value.clone()
#     }
#     fn try_serialize(value: &String) -> std::result::Result<String, String> {
#         if value.starts_with('!') {
#             Err(format!("{value} is invalid for the database"))
#         } else {
#             Ok(value.clone())
#         }
#     }
# }
# #[model(table = "held_notes")]
# pub struct Note {
#     pub id: Id<Note>,
#     pub body: Option<Attr<Picky>>,
# }
# async fn run(db: &Db) -> Result<()> {
let note = Note::new().body(Attr::<Picky>("!first".into())).body(Attr::<Picky>("!second".into()));
assert_eq!(note.attribute(Note::body).map(|a| a.0), Some("!second".to_owned()));
assert!(note.create(db).await.is_err());
# Ok(()) }
```

When one eager tree reaches a table twice, the first visit keeps the table name and the second is joined under
`<plural_name>_<parent table>` (Rails' alias, here `author_addresses_authors`). `reads_alias::<A>()` says the
statement filters or orders on that second visit: `A` is a declared `alias!` over the same table, and afterwards
`A::col(..)` is a legal term. It adds no join; it fails the query (an `Error`, not a silent string) when the
statement has no eager join of that table under that alias. A limit over the joined collection reads the
distinct parent keys first (SQLite: the key alone; PostgreSQL: the order expression `AS alias_0`, then the key).

### Group by an association (D526)

Rails `Item.group(:shop).count` answers the *shop records* with their counts. `group_by_relation` does the same
for a `belongs_to`: one grouped `COUNT(*)` over the foreign key (every column of a composite key), then the
records those keys name, in the order of the groups.

```rust,ignore
let counts: Vec<(Shop, i64)> = Item::query()
    .group_by_relation(Item::shop, &tx)
    .await?;
```

Conditions on the query narrow the rows counted. A group whose key is `NULL` or names no record is left out. The
relation's key must be the target's key; a `through` relation is an `Unsupported` error.

## 167. `CUBE`, `ROLLUP` and `GROUPING SETS` (AR, D566)

PostgreSQL can group by several dimensions in one pass. `cube`, `rollup` and `grouping_sets` take a tuple of
columns and go to `group_by`; `together` makes one parenthesised dimension out of several columns. SQLite has none
of these and answers `Error::Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::*;

// GROUP BY ROLLUP ("users"."name", "users"."active")
let totals = User::query()
    .group_by(rollup((User::name, User::active)))
    .select(count_of(User::id));

// GROUP BY CUBE (("users"."name"), ("users"."active", "users"."created_at"))
let cells = User::query()
    .group_by(cube((together((User::name,)), together((User::active, User::created_at)))))
    .select(count_of(User::id));
# Ok(()) }
```

Rails: `Arel::Nodes::Cube`, `RollUp` and `GroupingSet` over an array of attributes or `Grouping` nodes.

## 165. `alias_attribute`, `has_attribute` and a table alias for `from` (CB, D556, D700)

`#[model(alias_attribute(new_name = "column"))]` names a second spelling of a column. `Model::has_attribute(name)` is
true for a column, a `#[transient]` field or an alias, and false for anything else (Rails `has_attribute?`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "companies", alias_attribute(new_name = "name"))]
# pub struct Company { pub id: Id<Company>, pub name: String, #[transient] pub metadata: String }
# async fn run(db: &Db) -> Result<()> {
// #[model(table = "companies", alias_attribute(new_name = "name"))]
// pub struct Company { /* .. */ #[transient] pub metadata: String }

assert!(Company::has_attribute("name"));
assert!(Company::has_attribute("new_name"));
assert!(!Company::has_attribute("nope"));
# Ok(()) }
```

`Query::from_alias::<A>()` reads the model's rows under a declared table alias (`FROM "t" "a"`), so a `from_query`
subselect or a self-join can name its own table.

Rails: `alias_attribute`, `has_attribute?`, `Model.from("t", :a)`.

## 197. Preloading a scope that reads the owner (AH, D448)

```rust
#[has_many(posts_mentioning_author: Post, foreign_key = author_id,
    scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
#[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
```

`Preloader::on(authors).with(Author::posts_mentioning_author).run(&tx)` reads **one statement per distinct
scope**: authors whose scope renders the same share a statement (`... LIKE '%david%' AND author_id IN (1, 4)`),
each other author has its own. A `through` over such a link does the same for the link and then reads the rest of
the chain in one statement (3 statements for two scopes). Rails does the same count.

The scope may add a filter and an order; a scope that joins or limits is read per owner. `eager_load`, `join`
and `exists` refuse a relation whose scope reads the owner, as Rails raises ArgumentError ("The association scope
'..' is instance dependent .. Eager loading instance dependent scopes is not supported"). Use `with` / `Preloader`.

### Self-joined links under a limit (D527)

Rails `Shop.includes(:items, :parent).where("parents.name = 'North'").limit(1)` reads the table through itself.
`eager_load_as::<A, _, _>(relation)` joins the self-joined link under the alias `A` (one call per link); a limit over
the `has_many` first reads the distinct parent keys with the joins and the condition, then the rows of those keys.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "pa_shops")]
# #[has_many(items: Item)]
# #[belongs_to(parent: Shop, foreign_key = parent_id)]
# pub struct Shop { pub id: Id<Shop>, pub name: String, pub parent_id: Option<Id<Shop>> }
# #[model(table = "pa_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# loco_orm::alias!(pub ParentShops = Shop as "parent_shops");
# async fn run(db: &Db) -> Result<()> {
let shops = Shop::query()
    .eager_load(Shop::items)
    .eager_load_as::<ParentShops, _, _>(Shop::parent)
    .filter(ParentShops::col(Shop::name).eq("North"))
    .order_by(Shop::id)
    .limit(1)
    .all(db)
    .await?;
# Ok(()) }
```

## 166. Date parts, `extract` (CW, D561)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::{cast, extract, DatePart};
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{cast, extract, DatePart};

let years = Event::query()
    .select(cast::<i64, _>(extract(DatePart::Year, Event::occurred_at)))
    .all(db)
    .await?;
# Ok(()) }
```

Rails' Arel `Arel::Nodes::Extract` (`attr.extract("year")`, `.as("y")`). `extract(DatePart::Year, col)` renders
`EXTRACT(YEAR FROM "events"."at")` on PostgreSQL, the text Arel's ToSql writes. SQLite has no `EXTRACT`, so there the
part is read with `strftime` (see "Portable date parts, SQLite extract (SA, D956)"). The part is a closed enum (`Year`, `Month`,
`Day`, `Hour`, `Minute`, `Second`, `DayOfWeek`, `DayOfYear`, `Epoch`, `Date`), never a string. The expression is `i64`
and nullable, as sent: PostgreSQL 14+ answers `numeric`, so wrap it in `cast::<i64, _>(..)` when you read it into an
integer.

## 170. Lateral joins, `join_lateral` (CW, D562)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_owners")]
# pub struct Owner { pub id: Id<Owner>, pub name: String }
# #[model(table = "qc_bar", key = none)]
# pub struct Bar { pub id: Id<Owner> }
# async fn run(db: &Db) -> Result<()> {
let sub = Owner::filter(Owner::name.like("a%")).select(Owner::id);
let names = Owner::query()
    .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(Owner::id))
    .select(Owner::name)
    .all(db)
    .await?;
# Ok(()) }
```

Rails' Arel `Arel::Nodes::Lateral` (`LATERAL (select) alias`). `join_lateral` is `join_derived` with the `LATERAL`
keyword: `INNER JOIN LATERAL (select) AS "bar" ON ..`, the alias being the table name of the shape `Bar`;
`left_join_lateral` is the `LEFT JOIN` form and makes the shape optional. It renders the same text on every dialect, as
Arel's ToSql does: PostgreSQL runs it, SQLite rejects it when the statement runs. `tests/cw_lateral.rs` runs this page
(`guide_lateral`).

## 168. An extra value beside each record, with `eager_load` (AR, D567)

`Query::all_with(projection, db)` leads the select list with the projection, reads the records and their
`eager_load`ed targets after it, and answers each loaded record paired with the projected value of its first
joined row. A window (`limit`, `offset`) cuts parents, not joined rows.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_sl_shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String, pub rank: i64 }
# #[model(table = "qc_sl_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
// Shop.select("shops.rank * 10 AS ten").eager_load(:items)
let rows = Shop::query()
    .eager_load(Shop::items)
    .order_by(Shop::id.asc())
    .all_with(Shop::rank * 10_i64, db)
    .await?;
for (shop, ten) in &rows {
    println!("{} {} {}", shop.name, shop.items().len(), ten);
}
# Ok(()) }
```

Rails: `Post.select("posts.id * 1.1 AS foo").eager_load(:comments)`, where each record carries the attribute `foo`.
A typed record cannot hold a column its struct does not declare, so the value comes beside the record.

## 171. Named windows

```rust,ignore
let rows = Order::query()
    .select((Order::id, count_of(Order::id).over(Window::named("w"))))
    .window("w", Window::new().partition_by(Order::customer_id).order_by(Order::id))
    .all(&tx)
    .await?;
// SELECT .., COUNT("orders"."id") OVER "w" FROM "orders" WINDOW "w" AS (PARTITION BY .. ORDER BY ..)
```

`window(name, def)` defines a window once for the whole select; `Window::named(name)` refers to it. A frame with
only a start (`Frame::rows_from(Bound::Preceding(5))`) renders `ROWS 5 PRECEDING`. Rails: `Arel` `window`, `over`.

## 172. Refusing writes, `preventing_writes()` (ST, D1000)

Rails' `while_preventing_writes { .. }` is a thread-local switch. Here it is a value: wrap an
executor and a write through the wrapper is `Error::ReadOnly` before it reaches the database.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_subscribers")]
# pub struct Subscriber { pub id: Id<Subscriber>, pub nick: String }
# async fn run(db: &Db) -> Result<()> {
let ro = db.preventing_writes();
assert!(ro.is_preventing_writes());
Subscriber::query().count(&ro).await?;                       // reads go through
let err = Subscriber::new().nick("a").create(&ro).await;     // Err(Error::ReadOnly)
# Ok(()) }
```

A statement is a read when its first keyword (after whitespace, `(` and `--` / `/* */`
comments) is `SELECT`, `WITH`, `EXPLAIN`, `SHOW`, `PRAGMA`, a transaction word (`BEGIN`,
`COMMIT`, `ROLLBACK`, `SAVEPOINT`, `RELEASE`) or `SET`; anything else is refused.
`is_read_statement(sql)` is public. The guard composes with `no_touch()` and `suppress()`. It is a
value, so a task that holds `db` still writes; hand `&ro` to code that must not.

## 173. Connection URLs as values, `DatabaseUrl` (ST, D1001)

`DATABASE_URL` and `url:` keys are parsed into typed parts. The adapter is an enum, so an
unknown scheme is an `Error::Configuration` at parse time; nothing reads the environment.

```rust,ignore
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};

let u = DatabaseUrl::parse("postgres://app:p%40ss@db:5433/shop?sslmode=require")?;
assert_eq!(u.password.as_deref(), Some("p@ss"));           // percent-decoded
assert_eq!(u.param("sslmode"), Some("require"));

// The URL beats explicit keys part by part; what it leaves out keeps the explicit value.
let configs = DatabaseConfigs::new().env("production", DatabaseUrl::parse("postgres://prod/app")?);
let found = std::env::var("DATABASE_URL").ok();             // the caller reads it, once
let effective = configs.resolve("production", found.as_deref())?;
```

SQLite forms: `sqlite3:///abs` and `sqlite3:/abs` are absolute, `sqlite3:rel` is relative,
`sqlite3::memory:` is in memory. `user`, `password` and `dbname` query keys set those fields.

A `jdbc:` or `http(s)://` URL is not interpreted: it stays as given in `DatabaseUrl::verbatim` (Rails keeps it under `url`) and every other part is empty. Any other unknown scheme is an `Error::Configuration`.

A bracketed IPv6 host (`postgres://[::1]:5432/db`, with or without a port) is read as host `::1`, brackets dropped. A hyphenated scheme is read as a scheme, then refused as an unknown adapter named with underscores (`postgres-extended://` is the `postgres_extended` adapter). `sqlite3://localhost/foo.db` has host `localhost` and database `/foo.db`. `u.param_as::<u32>("pool")?` reads a query parameter as a typed value: `Ok(None)` when absent, an `Error::Configuration` naming the key when it does not parse.

A custom scheme can be an alias of a built-in adapter: `let adapters = Adapters::new().alias("postgres-extended", Dialect::Postgres);` then `DatabaseUrl::parse_with(url, &adapters)?` reads `postgres-extended://…` as PostgreSQL (`DatabaseUrl::parse` uses an empty registry).

An environment given as a URL (Rails `url:` sub-key) is `DatabaseConfigs::new().env_url("production", "postgres://prod/app")?`. Such an entry is already the whole answer: a `DATABASE_URL` passed to `resolve` is not laid over it, whereas over an `env(..)` entry it is. `configs.resolve_all("production", found.as_deref())?` returns every environment's settings with `DATABASE_URL` applied to the current one only, so another environment (including a `url:` one) is never trampled.

## 174. Pool keys as values, `PoolSettings` (ST, D1002)

A configuration's pool keys become a typed struct with Rails' defaults. `nil`, `false`, `0` and
`-1` keep their per-key meaning; an absent key takes its default.

```rust,ignore
use loco_orm::pool_settings::PoolSettings;

let pool = PoolSettings::from_pairs(&[("max_connections", Some("10")), ("keepalive", Some("false"))])?;
assert_eq!(pool.keepalive, None);                      // false or 0 disables it
let db = Db::connect_with(pool.apply(ConnectOptions::new(url))).await?;
```

`max_connections` default 5 (`nil` / `-1` unlimited); `min_connections` 0; `max_age` forever;
`keepalive` 600 s; `checkout_timeout` 5 s; `reaping_frequency` 20 s, lowered to `keepalive`;
`idle_timeout` 300 s (`<= 0` is none). `pool` is the legacy name of `max_connections`; setting it to
a different value, or beside `min_connections`, is an `Error::Configuration`. `max_threads()` and
`max_queue()` (four per thread) are derived. The driver has no timer keepalive, so a `keepalive`
turns on `test_before_acquire`, which validates an idle connection when it is handed out.

## 175. Case arms, grouping elements, row comparison and the rest of the expression kit

`case_of(operand)` starts a `CASE operand` (a `CaseOfStart`, with no arm yet); adding an arm gives a `CaseOf`, which has at
least one arm and is typed by what the arms return. `coalesce_of(a, b)` is `COALESCE(a, b)`: `a` unless it is NULL, else
`b` (the fallback is an expression, possibly of another table).

A `GROUP BY` that groups by several dimensions at once takes a `GroupingElement`, built by `cube`, `rollup` and
`grouping_sets` (PostgreSQL's `CUBE`, `ROLLUP` and `GROUPING SETS`). Each is a `Dimension`: a column or expression, or a
parenthesised group built by `together` (`Together`: several columns that form one dimension, `CUBE ((a, b), c)` rather than
`CUBE (a, b, c)`).

A tuple of two to four expressions is a `RowCompare` (Rails `where([:a, :b] => [[1, 2], [3, 4]])`), compared as one row:
`(a, b) IN ((1, 2), (3, 4))`.

`Text` gains the PostgreSQL regexp family: `regexp_ci` is `~*`, `not_regexp` is `!~` and `not_regexp_ci` is `!~*`. The
operators of a `Json<T>` expression (`JsonDoc`) are PostgreSQL only (`jsonb`); on SQLite each is `Error::Unsupported`.

Window frames: `Frame::range_from(start)` is `RANGE start` and `Frame::groups_from(start)` is `GROUPS start`, each running
from `start` to the current row. `Window::named_unquoted(name)` is `Window::named` with the name written as given instead of
quoted: `OVER name` (Arel's `over(Arel.sql("name"))`).

`set_default` returns a `DefaultFilters` guard: dropping it restores the default filters set before.

`Model::insert_select` builds an `InsertSelect`, an `INSERT … SELECT` waiting to run.

## 176. Reference: batches, loaded rows, aliased joins and query flags

**Batch walks.** `Query::in_batches` gives an `InBatches`: a walk in cursor order, `of` rows at a time. The `Cursor` is the
column or columns it is ordered and bounded by (Rails' `cursor:`): the model's key by default (`PrimaryKey`), a typed column
(`Post::id`) or a tuple of two to four. `start_at` and `finish_at` are `start:` and `finish:` (inclusive); `use_ranges`
forces range batches (`key > a AND key <= b`) on a constrained query, or `false` forces `key IN (..)` on an unconstrained
one; `touch_all` is one `UPDATE` of the timestamp columns per batch, answering the rows written. `Loaded::in_batches` is the
same walk over rows already in memory (`LoadedBatches`): no executor is taken, so no statement can be sent.

**Loaded rows.** `Loaded::into_records` takes the rows out, leaving the handle reset; `one_of`, `many_of` and `none_of` are
Rails' `one? { }`, `many? { }` and `none? { }`. `Loading::is_background` says whether a query runs in the background
rather than on first read, and `Query::exists_async` starts asking whether any row matches (`async_exists?`).

**Attribute types decide changes and read expressions (D1909).** `AttributeType::changed(old, new)` is Rails' `Type#changed?`: a changeset that sets an `Attr<T>` column asks it (default `old != new`), so a case-blind type sees `"ABC"` over `"abc"` as no change. Rails reads a plucked column or select alias by the attribute named like it; here `sql::typed_as::<CentsAttr, _>(expr)` reads an expression of the stored type as the attribute, and `sql::as_db(Item::price)` is the stored value to do arithmetic on: `Item::query().select(typed_as::<CentsAttr, _>(as_db::<CentsAttr, _>(Item::price) * 2))`. Rails' `Type.register` has no Rust form: the type is the `AttributeType` type.

**Ranges and lists with nil (D1905).** Rails' `where(a: range)` is `Compare::in_range(range)` with any Rust range: `2..=5` is `BETWEEN 2 AND 5`, `2..5` is `>= 2 AND < 5`, `3..` is `>= 3`, `..=3` is `<= 3`, `..3` is `< 3`, and `..` (write `in_range::<_, i32>(..)`) has no bound. `where(a: [1, nil])` is `in_list_nullable([Some(1), None])`: `IN (1) OR a IS NULL`. `!cond` is `where.not`: `!(a.is_null() & b.eq(1))` is `NOT (a IS NULL AND b = 1)`, and a NULL row is neither in a range nor out of it, so `!a.in_range(..)` leaves NULL rows out.

**Async inside a transaction (D1886).** `count_async`, `sum_async`, `minimum_async`, `maximum_async`, `average_async`, `ids_async`, `exists_async` and `Select::{load,first}_async` return `Result<Loading>`. On a pool that runs statements concurrently they fail at the call with `Error::AsynchronousQueryInsideTransaction` ("Asynchronous queries are not allowed inside transactions") when the executor is a joinable transaction or savepoint, as Rails' `select(.., async: true)` raises `AsynchronousQueryInsideTransactionError` (`database_statements.rb:701`). A harness's fixture transaction (not joinable) and an in-memory SQLite pool (not async-enabled) allow them. `Query::load_async` is the exception, as in Rails (`relation.rb:1171`): in a transaction it runs in the foreground and never fails at the call.

**Aliased joins.** `Query::left_join_alias` is a `LEFT JOIN` along a relation under an alias (the alias's columns become
nullable); `left_join_alias_from` and `join_alias_from` start from a table already joined under an alias. `full_join_as` and
`right_join_as` are `FULL JOIN <table> AS <alias> ON <condition>` and `RIGHT JOIN ..`: the unmatched rows are kept, so the
columns of the optional side are nullable in a projection. A `TableAlias` is a second name for a model's table, declared with
`alias!`. `merge_joined_loading` is `merge_joined` that keeps the other query's loads, nested under the relation that joins it.

**CTEs and select shape.** `cte_materialized` is `cte` with `AS MATERIALIZED (..)` (computed once) and `cte_not_materialized`
is `AS NOT MATERIALIZED (..)` (the planner may inline it). `bare_select` renders the select with no projection at all
(`SELECT FROM ..`, as Arel does); it is compile-only, databases reject it.

**Conditions and defaults.** `invert_where` negates every condition as one, `NOT (a AND b)`; a query with no condition stays
as it is. `first_or_create_many` is `first_or_create([{..}, {..}])`: the first matching row alone, else every shape created
through the query. A `ScopeForCreate` is the column values a new row of a query starts with (`scope_for_create`): the
equality conditions, then the `create_with` values over them; `without_create_with` forgets every one (`create_with(nil)`).

**Flags.** `readonly_value` (on `Query` and `ReadonlyQuery`) is Rails' `readonly_value`: `None` for a query that never said
`readonly`, `Some(false)` after `writable`. `skips_query_cache` is `skip_query_cache_value`. `AggregateInfo` is Rails'
`AggregateReflection` of one `composed_of`: `Customer.reflect_on_aggregation(:address)`. A `ReadonlyQuery` is a query whose
rows are `Readonly`; its terminals are `Query`'s, wrapped.

## 177. The date of a timestamp, `date` (SA, D941)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use chrono::{NaiveDate, NaiveDateTime};
# #[model(table = "qc_issues")]
# pub struct Issue { pub id: Id<Issue>, pub closed_at: Option<NaiveDateTime> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{count, date};

// Issue.group("date(closed_at)").order("date(closed_at)").pluck("date(closed_at)", "count(*)")
let per_day: Vec<(Option<NaiveDate>, i64)> = Issue::query()
    .group_by(date(Issue::closed_at))
    .select((date(Issue::closed_at), count()))
    .order_by(date(Issue::closed_at))
    .all(db)
    .await?;
# Ok(()) }
```

`date(expr)` is the calendar date of a timestamp or date: `date(x)` on SQLite, `CAST(x AS DATE)` on PostgreSQL. It is a
`Date` (`NaiveDate`), NULL for a NULL argument, and works in `select`, `filter`, `group_by` and `order_by`.

## 178. A bulk expression update without the `updated_at` stamp (SA, D941)

```rust,ignore
// User.where(id: 1).update_all("sign_in_count = sign_in_count + 1")  (no updated_at, like update_columns)
User::filter(User::id.eq(Id::new(1)))
    .change()
    .sign_in_count(User::sign_in_count + 1)
    .no_touch()
    .update_all(db)
    .await?;
```

`no_touch()` on a change builder skips every `#[timestamp(updated)]` stamp; setters take expressions, so a counter bump
needs no raw SQL. Without `.no_touch()` the stamp moves, as in `update_all` with a timestamp.

## 179. Left join a subquery, read its column without `Option` (SA, D942)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_variants")]
# pub struct Variant { pub id: Id<Variant>, pub sku: String }
# #[model(table = "qc_warehouses")]
# pub struct Warehouse { pub id: Id<Warehouse>, pub active: bool }
# #[model(table = "qc_levels")]
# #[belongs_to(warehouse: Warehouse)]
# pub struct Level { pub id: Id<Level>, pub variant_id: Id<Variant>, pub warehouse_id: Id<Warehouse>, pub on_hand: i64, pub reserved: i64 }
# #[model(table = "qc_stock")]
# pub struct Stock { #[key] pub variant: Id<Variant>, pub available: i64 }
# async fn run(db: &Db) -> Result<()> {
// Variant.joins("LEFT JOIN (SELECT variant_id, SUM(on_hand - reserved) AS available
//                           FROM levels JOIN warehouses .. WHERE active GROUP BY variant_id) stock
//                ON stock.variant_id = variants.id")
//        .select("sku, COALESCE(stock.available, 0)")
use loco_orm::sql::{coalesce, coalesce_joined, sum};

let stock = Level::query()
    .join(Level::warehouse)
    .filter(Warehouse::active.eq(true))
    .group_by(Level::variant_id)
    .select((Level::variant_id.as_(Stock::variant), coalesce(sum(Level::on_hand - Level::reserved), 0).as_(Stock::available)));
let rows: Vec<(String, i64)> = Variant::query()
    .left_join_derived::<Stock, _, _, _>(stock, Stock::variant.eq(Variant::id))
    .order_by(Variant::id.asc())
    .select((Variant::sku, coalesce_joined(Stock::available, 0)))
    .all(db)
    .await?;
# Ok(()) }
```

`left_join_derived` joins a select under the shape model `Stock` with an ON condition. A column of a left-joined table
projects as `Option`, and `coalesce` keeps that scope, so `coalesce(Stock::available, 0)` still reads `Option<i64>`.
`coalesce_joined(col, fallback)` is the same `COALESCE`, and the projection is the column's own type (`i64`). Declare the
shape's `SUM` column as the nullable type the select gives (`Option<i64>`), or coalesce inside the subquery as well.

## 180. Cast to a decimal (SA, D943)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use rust_decimal::Decimal;
# #[model(table = "qc_products")]
# pub struct Product { pub id: Id<Product>, pub handle: String, pub price: Decimal, pub compare_at_price_cents: i64 }
# async fn run(db: &Db) -> Result<()> {
// Product.where("compare_at_price_cents > price * 100")   # integer cents against a decimal
use loco_orm::sql::cast;
use rust_decimal::Decimal;

let handles: Vec<String> = Product::filter(
    cast::<Decimal, _>(Product::compare_at_price_cents).gt(Product::price * Decimal::from(100)),
)
.order_by(Product::handle)
.select(Product::handle)
.all(db)
.await?;
# Ok(()) }
```

`cast::<Decimal, _>(expr)` renders `CAST(x AS NUMERIC)` on PostgreSQL and `CAST(x AS REAL)` on SQLite, and the value
decodes as a `Decimal` on both (SQLite reads a `REAL` back as its shortest decimal form, as `decimal` columns do).

**SQLite's precision limit.** SQLite has no exact decimal type: `REAL` is a 64-bit double, about 15-17 significant
digits, and decimal columns are stored the same way. Arithmetic is float arithmetic, so a comparison that is exact on
PostgreSQL can differ in the last bit: `1999 > 19.99 * 100` is true on SQLite (`19.99 * 100` is `1998.9999999999998`)
and false on PostgreSQL. Compare in integer cents (cast the decimal side down, or round) where equality matters.

## 188. Days between two dates, `days_between` (SR, D1963)

```rust,ignore
use loco_orm::sql::days_between;

let late = Job::query()
    .filter(days_between(Job::due, Job::started).gt(7))
    .count(db)
    .await?;
let days: Vec<Option<i64>> = Job::query().select(days_between(Job::due, Job::started)).all(db).await?;
```

Rails writes the date subtraction by hand, per adapter (`julianday(date(a)) - julianday(date(b))` on SQLite, `a - b` on PostgreSQL).
`days_between(later, earlier)` is `later - earlier` in whole days, the same number on both: SQLite renders
`CAST(julianday(date(a)) - julianday(date(b)) AS INTEGER)`, PostgreSQL `(CAST(a AS DATE) - CAST(b AS DATE))`. The result is
`i64`, nullable, and NULL when either side is NULL. Both sides are cut to the calendar date first (on both
databases), so timestamps that straddle midnight count as one day apart however few hours separate them. Test: `tests/sr_days_between.rs` (`guide_days_between`).

## 189. Trees, `descendants_of` and `ancestors_of` (SR, D1964)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_groups")]
# pub struct Group { #[key] pub code: String, pub parent: Option<String>, pub label: String }
# #[model(table = "qc_gitems")]
# pub struct Item { pub id: Id<Item>, pub group_code: String }
# async fn run(db: &Db) -> Result<()> {
let below = Query::<Group>::descendants_of(Group::code, Group::parent, "HARDWARE")
    .order_by(Group::code)
    .all(db)
    .await?;
let path = Query::<Group>::ancestors_of(Group::code, Group::parent, "BOLTM6").all(db).await?;
// As a subquery: the items in a subtree.
let items = Item::filter(Item::group_code.in_query(
    Query::<Group>::descendants_of(Group::code, Group::parent, "HARDWARE").select(Group::code),
));
# Ok(()) }
```

Rails reaches for `acts_as_tree` or `closure_tree` (`self_and_descendants`, `self_and_ancestors`), which write a
`WITH RECURSIVE` by hand. `descendants_of(key, parent, root)` is the row with key `root` and every row below it;
`ancestors_of` walks up through `parent`. `key` is the single-column key and `parent` the column holding the parent's
key (same type). The statement is `WITH RECURSIVE loco_tree(key, parent) AS (.. UNION ..) SELECT .. WHERE key IN
(SELECT key FROM loco_tree)`; a `UNION`, so a cycle in the data ends the walk. The result is an ordinary `Query`:
filter, order, count, or use it as a subquery. Depth is not returned; read it off the parent links. SQLite and
PostgreSQL. Test: `tests/sr_tree.rs` (`guide_tree`).

## 190. Blank-padded `char` columns, `char = N` (SR, D1965)

```rust,ignore
#[model(table = "parts")]
pub struct Part {
    #[key]
    #[column(char = 6)]
    pub code: String,
    #[column(char = 4)]
    pub bin: Option<String>,
}
Part::new().code("AB").create(db).await?;        // stored "AB    "
let part = Part::find("AB", db).await?;           // part.code == "AB"
let same = Part::query().filter(Part::code.eq("AB")).one(db).await?;
```

A legacy `CHAR(n)` key holds its text right-padded with spaces, and SQLite and PostgreSQL (`varchar`/`text` holding
padded text) compare it byte for byte, so `"AB"` does not match `"AB    "`. Rails leaves the padding to the app.
`#[column(char = N)]` on a `String` / `Option<String>` field does it: writes and every comparison
(`eq`, `in_list`, `find`, `find_many`, ranges) pad the value to `N` characters, and a record read trims the
trailing blanks, so the app only ever sees `"AB"`. It is a normalizer of its own and does not combine with
`normalize = ..` or `precision`. A native PostgreSQL `char(n)` pads and compares by itself; use it there without the
attribute. `find` now runs the key through a model's normalizers like the other finders do. Test:
`tests/sr_char.rs` (`guide_char`).

## 191. A deadlock victim retried, `TxOptions::retry` (SR, D789)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_stocks")]
# pub struct Stock { pub id: Id<Stock>, pub qty: i64 }
# async fn run(db: &Db) -> Result<()> {
# let from: Id<Stock> = any();
# let to: Id<Stock> = any();
let retry = Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20));
db.transaction_with(TxOptions::new().retry(retry), async |tx| {
    Stock::filter(Stock::id.eq(from)).change().qty(Stock::qty - 1).update_all(tx).await?;
    Stock::filter(Stock::id.eq(to)).change().qty(Stock::qty + 1).update_all(tx).await?;
    Ok::<_, Error>(())
})
.await?;
# Ok(()) }
```

Rails writes `rescue ActiveRecord::Deadlocked; retry`. Two transfers that touch the same two rows in opposite order
deadlock on PostgreSQL: the server aborts one, the driver reports it as `Error::Deadlock` (`is_retryable()`), and
`TxOptions::retry` runs the whole closure again in a new transaction, so both transfers commit and the totals are
unchanged. The closure may run more than once; keep side effects outside it. SQLite takes one database-wide write
lock, so opposite-order writers queue and never deadlock: the SQLite run of the test is a dialect skip.
Test: `tests/sr_deadlock.rs` (`guide_stock_transfer`).

## 192. Generated columns, `#[column(generated)]` (SR, D790)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# fn migrate(t: &mut loco_orm::migrate::TableBuilder) {
// migration: price * qty is computed by the database
t.big_integer("total").generated("price * qty");        // STORED, both dialects
t.big_integer("total").virtual_as("price * qty"); // VIRTUAL, SQLite
# }

#[model(table = "lines")]
pub struct Line {
    pub id: i32,
    pub price: i64,
    pub qty: i64,
    #[column(generated)]
    pub total: i64,
}
# async fn run(db: &Db) -> Result<()> {
let line = Line::new().id(1).price(3).qty(4).create(db).await?;
assert_eq!(line.total, 12);
Line::filter(Line::id.eq(1)).change().qty(10).update_all(db).await?;
assert_eq!(Line::find(1, db).await?.total, 30);
# Ok(()) }
```

A generated column is read, never written. `#[column(generated)]` gives the field no setter on the create shape
or the changeset (so `Line::new().total(..)` does not compile), leaves it out of every INSERT and UPDATE, and
`new_from` does not copy it; a create does not ask for it, and the row that comes back carries the computed value.
`generated` is a stored column on both databases; `generated_virtual` is computed on read and exists on SQLite only,
so a migration that asks for it on PostgreSQL 16 fails with `Error::Unsupported` instead of storing it silently.
Test: `tests/sr_generated.rs` (`guide_generated`).

## 193. Collation inside a query, `sql::collate` (SR, D791)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql;
# #[model(table = "qc_names")]
# pub struct Name { pub id: Id<Name>, pub word: String }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::migrate::Collation;

let words = Name::query()
    .order_by(sql::collate(Name::word, Collation::NoCase).asc())
    .all(db)
    .await?;
let one = Name::query()
    .filter(sql::collate(Name::word, Collation::NoCase).eq("a"))
    .count(db)
    .await?;
# Ok(()) }
```

`sql::collate(expr, collation)` is `expr COLLATE ..` for one statement, in a filter, an order or a group. The column
form is the migration's `.collation(Collation)`. `Binary` is `BINARY` on SQLite and `"C"` on PostgreSQL, `Named` is the
quoted collation name on both. PostgreSQL has no `NOCASE`, so `Collation::NoCase` there is `Error::Unsupported`
(compare `lower(col)` instead), the same answer the column form gives.
Test: `tests/sr_generated.rs` (`guide_collate`).

## PostgreSQL value types (RF, D960)
## 188. Days between two dates, `days_between` (SR, D786)
## 189. Trees, `descendants_of` and `ancestors_of` (SR, D787)
## 190. Blank-padded `char` columns, `char = N` (SR, D788)
## 191. A deadlock victim retried, `TxOptions::retry` (SR, D789)
## 192. Generated columns, `#[column(generated)]` (SR, D790)
## 193. Collation inside a query, `sql::collate` (SR, D791)
## 179. PostgreSQL value types (RF, D960)
## 188. Structure dump, load and purge (ST, D1003)
## 195. SQLite connection options: directories, `database_exists`, shared cache (PY, D664)

A file database whose parent directories are missing is still opened: they are created first
(`Error::Configuration` if that fails), as Rails does for `sqlite3_create_folder`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let opts = ConnectOptions::new("sqlite://tmp/data/app.sqlite3");
assert!(!opts.database_exists()?);          // true for sqlite::memory:, Unsupported on PostgreSQL
let db = Db::connect_with(opts.shared_cache(true)).await?;
assert!(db.shared_cache());
# Ok(()) }
```

Pragmas stay `.pragma("cache_size", "1000")`, `.journal_mode(..)`, `.synchronous(..)`; a file database starts
from Rails 8's defaults and each option overrides one. A name or value that is not a plain word is an
`Error::Configuration`. `shared_cache` and `database_exists` are `Error::Unsupported` on PostgreSQL.

## 196. Filtered binds in the SQL log (ST, D1010)

The SQL log line (`loco_orm::sql=debug`, `StatementEvent::log_line`) shows each bind under the column it
feeds, `[["id", 10]]`, or under `nil` when no column owns it, `[[nil, "abcd"]]`. A bind whose column the
process-wide default filter hides is shown as `[FILTERED]`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let _filters = loco_orm::filter::set_default([AttrFilter::name_contains("auth")]);
// select id from users where "auth_token" = ?   [["auth_token", "[FILTERED]"]]
# Ok(()) }
```

Only name-based entries (`name_contains`, `name_where`) apply; a log bind knows its column, not its model.

## 197. Preloading a scope that reads the owner (AH, D448)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "pm_authors")]
# #[has_many(posts_mentioning_author: Post, foreign_key = author_id,
#     scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
# #[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table = "pm_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub body: String }
# #[model(table = "pm_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
// On `Author`:
// #[has_many(posts_mentioning_author: Post, foreign_key = author_id,
//     scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
// #[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
let authors: Vec<Author> = any();
let loaded = Preloader::on(authors).with(Author::posts_mentioning_author).run(db).await?;
# Ok(()) }
```

`Preloader::on(authors).with(Author::posts_mentioning_author).run(&tx)` reads **one statement per distinct
scope**: authors whose scope renders the same share a statement (`... LIKE '%david%' AND author_id IN (1, 4)`),
each other author has its own. A `through` over such a link does the same for the link and then reads the rest of
the chain in one statement (3 statements for two scopes). Rails does the same count.

The scope may add a filter and an order; a scope that joins or limits is read per owner. `eager_load`, `join`
and `exists` refuse a relation whose scope reads the owner, as Rails raises ArgumentError ("The association scope
'..' is instance dependent .. Eager loading instance dependent scopes is not supported"). Use `with` / `Preloader`.

### Self-joined links under a limit (D527)

Rails `Shop.includes(:items, :parent).where("parents.name = 'North'").limit(1)` reads the table through itself.
`eager_load_as::<A, _, _>(relation)` joins the self-joined link under the alias `A` (one call per link); a limit over
the `has_many` first reads the distinct parent keys with the joins and the condition, then the rows of those keys.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "pa_shops")]
# #[has_many(items: Item)]
# #[belongs_to(parent: Shop, foreign_key = parent_id)]
# pub struct Shop { pub id: Id<Shop>, pub name: String, pub parent_id: Option<Id<Shop>> }
# #[model(table = "pa_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# loco_orm::alias!(pub ParentShops = Shop as "parent_shops");
# async fn run(db: &Db) -> Result<()> {
let shops = Shop::query()
    .eager_load(Shop::items)
    .eager_load_as::<ParentShops, _, _>(Shop::parent)
    .filter(ParentShops::col(Shop::name).eq("North"))
    .order_by(Shop::id)
    .limit(1)
    .all(db)
    .await?;
# Ok(()) }
```

## 198. `Isolation::ReadUncommitted` on SQLite (PY, D666)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let url: &str = any();
# let tx: Db = any();
let db = Db::connect_with(ConnectOptions::new(url).shared_cache(true).max_connections(2)).await?;
db.transaction_with(TxOptions::new().isolation(Isolation::ReadUncommitted), async |tx| {
    // sees rows another connection has written but not committed
    Ok(())
}).await?;
# Ok(()) }
```

SQLite offers only this level, as Rails' `transaction_isolation_levels` does; it sets `PRAGMA read_uncommitted = 1`
for the transaction and resets it to 0 before the `COMMIT` or `ROLLBACK`, so the pooled connection is clean afterwards.
Without `shared_cache(true)` the call is `Error::TransactionIsolation` ("enable shared_cache .."), and any other level
is `Error::TransactionIsolation` too. `default_isolation` stays PostgreSQL only.

## 199. Range functions and set operators (RF, D963)

Range columns already take the containment operators (`contains`, `overlaps`, `adjacent_to`, ...). D963 adds the functions and set operators PostgreSQL has over ranges, as typed methods on `RangeOps`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table = "pg_spans")]
# pub struct Span { pub id: Id<Span>, pub r: Option<PgRange<i32>> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::{PgRange, RangeOps};

// Rows whose range is empty, or starts at 5, or never ends.
Span::query().filter(Span::r.is_empty());
Span::query().filter(Span::r.lower_bound().eq(5));
Span::query().filter(Span::r.upper_bound().is_null());

// Set operators return a range expression you can compare or merge further.
Span::query().filter(Span::r.union(PgRange::from(5..9)).eq(PgRange::from(1..9)));
Span::query().filter(Span::r.intersection(PgRange::from(3..7)).eq(PgRange::from(3..5)));
Span::query().filter(Span::r.merge(PgRange::from(30..40)).lower_bound().eq(1));
# Ok(()) }
```

`lower_bound` and `upper_bound` are nullable (unbounded and empty ranges give NULL). `union` and `difference` are PostgreSQL's `+` and `-`: it raises an error when the result would not be one contiguous range, so filter first. `merge` is `range_merge`, which always succeeds. All of it is PostgreSQL only; on SQLite the statement fails with `Unsupported`.
`sql::collate(expr, collation)` is `expr COLLATE ..` for one statement, in a filter, an order or a group. The column
form is the migration's `.collation(Collation)`. `Binary` is `BINARY` on SQLite and `"C"` on PostgreSQL, `Named` is the
quoted collation name on both. PostgreSQL has no `NOCASE`, so `Collation::NoCase` there is `Error::Unsupported`
(compare `lower(col)` instead), the same answer the column form gives.
Test: `tests/sr_generated.rs` (`guide_collate`).

## 200. Connection and driver settings

`ConnectOptions` carries the pool and driver settings. The defaults suit most apps; these
are the ones worth knowing.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
let db = Db::connect_with(
    ConnectOptions::new("sqlite://db/app.sqlite3")
        .synchronous(Synchronous::Full)       // durability of every commit, not just the WAL's
        .pragma("cache_size", "10000")        // any other pragma, run last on every connection
        .test_before_acquire(true)            // see below
        .statement_cache_capacity(200),
).await?;
// ... on shutdown:
db.close().await;                             // waits for borrowed connections, then closes the pool
# Ok(()) }
```

- **`test_before_acquire` (default `false`).** sqlx pings a pooled connection before every
  acquire, one extra round trip per query on a pool (a find by key is about 30% faster
  without it on PostgreSQL and SQLite). loco-orm instead pings only a connection that sat
  idle for more than a second (Rails' `verify!`), so a busy pool pays nothing and a
  connection that died while the app was quiet is replaced before use. What remains: a
  connection that dies within that second of idleness, or mid-use, fails its statement with
  `Error::ConnectionLost` (`BeforeSend`, safe to retry, for a read or a server shutdown;
  `AutocommitWrite` for a write whose outcome is unknown). `idle_timeout` (10 minutes) and
  `max_lifetime` (30 minutes) bound how long a dead connection can sit in the pool. Set
  `test_before_acquire(true)` to ping on every acquire.
- **SQLite file databases** follow Rails 8: `journal_mode = WAL`, `synchronous = NORMAL`
  (with WAL a power loss can lose the last commits but never corrupts the file; a crash of the
  process loses nothing), `busy_timeout = lock_timeout` (5 s), `mmap_size`, `journal_size_limit`
  and `cache_size`. WAL leaves `-wal` and `-shm` files beside the database. In-memory databases
  keep SQLite's own defaults. **WAL is unsafe on a network filesystem** (it needs shared
  memory between processes on one host); and the `-wal` and `-shm` files are part of the
  database: copy or move them with the `.sqlite3` file, or run `PRAGMA wal_checkpoint(TRUNCATE)`
  first. Single-row writes are about 3 to 5 times faster than with
  `synchronous = FULL`.
- **`statement_cache_capacity` (default 100)** is per connection. Every statement is prepared
  once and reused; a query shape that varies (an `IN` list of changing length) takes a slot per
  shape, so raise it if the app has more distinct statements than that.
- **`row_buffer_size`** (SQLite, default 50) is how many rows a connection's worker thread may
  run ahead of the caller. A larger buffer measured no faster, so there is little reason to
  change it.
- **`copy_threshold`** (PostgreSQL, default 1000 rows). `insert_many(..).run(tx)` of that many
  rows, with no `RETURNING` and no `on_conflict_ignore`, is sent with `COPY FROM STDIN`: 1.4 to
  1.7 times faster and the same stored rows, row count and constraint errors. `COPY` is refused
  by tables with row-level security and does not run `INSERT` rules; pass `None` for such tables.
  It is used only when every value's type matches its column's (an `f64` into a `numeric` or
  `integer` column, a `json` value, anything the server would cast, falls back to `INSERT`),
  and it runs to its end even if the calling future is dropped, so the connection is never
  left half way through a `COPY`.
- **Options of the other dialect** (`journal_mode`, `synchronous`, `pragma`, `row_buffer_size`
  on PostgreSQL; `copy_threshold` on SQLite) are `Error::Unsupported` at connect time.

## 201. PostgreSQL value types (RF, D960)

Columns of PostgreSQL's own types are ordinary typed fields; they live in `loco_orm::pg` and are
`Error::Unsupported` on SQLite.


```rust,ignore
#[model(table = "bookings")]
pub struct Booking {
    pub id: Id<Booking>,
    pub stay: Option<PgRange<Date>>,       // daterange
    pub price: Option<Money>,              // money
    pub from_ip: Option<Inet>,             // inet (Cidr, MacAddr likewise)
    pub spot: Option<Point>,               // point (Line, LSeg, Box2D, Path, Polygon, Circle)
    pub expires: Option<Infinitable<Date>>, // date that may be 'infinity'
    pub tags: Option<Hstore>,              // hstore (needs `CREATE EXTENSION hstore`)
}

Booking::new().stay(PgRange::from(d1..d2)).expires(Infinitable::Infinity).create(&db).await?;
Booking::query().filter(Booking::stay.contains_value(d)).all(&db).await?;   // stay @> $1
Booking::query().filter(Booking::from_ip.within(Inet { addr, prefix: 8 })).all(&db).await?; // <<=
Booking::query().filter(Booking::tags.has_key("color")).all(&db).await?;    // tags ? $1
Booking::new().stay(PgRange::from(d1..d2)).expires(Infinitable::Infinity).create(db).await?;
Booking::query().filter(Booking::stay.contains_value(d)).all(db).await?;   // stay @> $1
Booking::query().filter(Booking::from_ip.within(Inet { addr, prefix: 8 })).all(db).await?; // <<=
Booking::query().filter(Booking::tags.has_key("color")).all(db).await?;    // tags ? $1
# Ok(()) }
```

Ranges are `PgRange::new(Bound, Bound)`, `PgRange::empty()` or built `From` a std range; PostgreSQL
canonicalises discrete ranges to `[lower, upper)`, so `10..=20` reads back as `10..21`. Operators:
`RangeOps` (`contains`, `contains_value`, `contained_by`, `overlaps`, `strictly_left_of`,
`strictly_right_of`, `adjacent_to`), `HstoreOps` (`contains`, `contained_by`, `has_key`, `value`),
`GeometricOps` (`distance`, `contains`, `contains_point`, `contained_by`, `overlaps`) and `NetOps`
(`within`, `holds`, `overlaps`). `Money` binds through `CAST(CAST($n AS numeric) AS money)`, so
the session's `lc_monetary` never changes the value.

Migration columns: `t.int4range("c")`, `int8range`, `numrange`, `daterange`, `tsrange`, `tstzrange`,
`hstore`, `point`, `line`, `lseg`, `box_`, `path`, `polygon`, `circle`, `money`, `inet`, `cidr`,
`macaddr`. Serial/identity keys (`t.id()`), `.collation(..)` and `.generated("expr")` behave the
same way on both dialects, except that `Collation::NoCase` has no PostgreSQL spelling (use
`Collation::Named("C")`). Rails: `t.int4range`, `t.hstore`, `t.point`, `t.money`, `t.inet`.

## 202. Structure dump, load and purge (ST, D1003)

`structure::dump(url, path, &StructureDump::default())` writes the schema as SQL (`db:structure:dump`),
`structure::load(url, path)` replays it, and `structure::purge(url)` drops and recreates the database.
`StructureDump` takes `ignore_tables` (`IgnoreTable::Named` / `IgnoreTable::Prefix`), `schemas` and
`extra_flags`. PostgreSQL shells out to `pg_dump -s -x -O` / `psql -v ON_ERROR_STOP=1`; the dump has
the header comments and `\restrict` lines stripped (`clean_pg_dump`). SQLite reads `sqlite_master`.
`db.charset()` and `db.collation()` report the database's encoding and collation. The URL is always an
argument: nothing reads `DATABASE_URL` from the environment.

Rails' `schema_search_path` / `dump_schemas` strings are `StructureDump::default().schemas_from("foo,bar")`
(`"all"` or an empty string dumps every schema, which is also what an empty `schemas` does), and the
per-driver `structure_dump_flags` hash is `.flags_by_driver(url, [("postgresql", flags), ("mysql2", other)])`:
only the entry for the URL's driver is used (`StructureLoad` has the same method).
`Db::create_database_options(url, &CreateOptions { encoding, collation, ctype, locale_provider, locale, template, owner })`
is `create_database` with typed options; a collation, ctype or locale makes the template `template0`
unless you set one.

## 203. SQLite connection config (ST, D1004)

A file database gets its missing parent directories on connect (`sqlite3_create_folder_test`).
`ConnectOptions::journal_mode`, `synchronous` and `pragma(name, value)` override the Rails 8 defaults
(WAL, `synchronous=NORMAL`, `mmap_size`, `journal_size_limit`, `cache_size`); a pragma that is not
plain words is `Error::Configuration`. `ConnectOptions::read_only(true)` opens the file read only (no
create, no WAL switch), so any write fails inside SQLite; PostgreSQL gets `Error::Unsupported`, use
`preventing_writes()` there. `Db::database_exists(url)` answers without creating anything.

## 182. Database tasks, create and drop (ST, D1005)
## 191. Truncate a timestamp (SA, D944)
## 204. Truncate a timestamp (SA, D944)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "hour_events")]
# pub struct Event { pub id: Id<Event>, pub occurred_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
// Event.group("date_trunc('hour', occurred_at)").count   # per-hour buckets
use loco_orm::sql::{count, date_trunc, TruncUnit};

let buckets: Vec<(Timestamp, i64)> = Event::query()
    .group_by(date_trunc(TruncUnit::Hour, Event::occurred_at))
    .select((date_trunc(TruncUnit::Hour, Event::occurred_at), count()))
    .order_by(date_trunc(TruncUnit::Hour, Event::occurred_at))
    .all(db)
    .await?;
# Ok(()) }
```

`date_trunc(unit, expr)` cuts a timestamp to the start of its `Hour`, `Day`, `Month` or `Year` and reads back as a
`Timestamp`. It renders `date_trunc('hour', x)` on PostgreSQL and `strftime('%Y-%m-%d %H:00:00', x)` on SQLite. The
cut is made on the stored (UTC) value, so a local-time bucket needs the bounds computed in the application. NULL in,
NULL out. (`extract` is Arel's `EXTRACT` and SQLite rejects it; use `date_trunc` or `date` for SQLite buckets.)
NULL out. (`extract` reads one part as an integer on both dialects; see "Portable date parts, SQLite extract (SA, D956)".)

## 205. Read a JSON key (SA, D945)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_events")]
# pub struct Event { pub id: Id<Event>, pub properties: Json<serde_json::Value> }
# async fn run(db: &Db) -> Result<()> {
// Event.where("properties->>'plan' = ?", "pro").count
use loco_orm::sql::json_text;

let pro: i64 = Event::filter(json_text(Event::properties, "plan").eq("pro")).count(db).await?;
let dotted: i64 = Event::filter(json_text(Event::properties, "a.b").eq("x")).count(db).await?;
# Ok(()) }
```

`json_text(doc, key)` is the text of one top-level key of a JSON column: `doc ->> 'key'` on PostgreSQL,
`json_extract(doc, '$."key"')` on SQLite. The key is a literal, not a path, so `a.b` names one key (the SQLite path
is quoted for you). It is NULL when the key is absent, the value is JSON null, or the document is NULL. A key that
holds a double quote is `Error::Configuration` on SQLite. It returns the text of a scalar; a nested object comes back
as its JSON text.

## 187. A table with an optimizer hint, `from_raw` (IN, D768)

`from_raw(text)` writes `text` after `FROM` as it is (Rails `Model.from("edges /*! USE INDEX (..) */")`). Use it for a
hint after the table name. The text is a literal of the program, never request data, and it must read the model's own
table, because conditions and columns still name that table. A `DELETE` or `UPDATE` has no `FROM` to hint, so it leaves
the text out and still applies the filter. `from_table` is the quoted-name form (`FROM "name" AS "table"`).

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g172_edges")]
# pub struct Edge { pub id: Id<Edge>, pub sink_id: i32 }
# async fn run(tx: &Transaction<'_>) -> Result<()> {
// SELECT COUNT(*) FROM g172_edges /*! USE INDEX (PRIMARY) */ WHERE g172_edges.sink_id < ?
let n = Edge::query()
    .from_raw("g172_edges /*! USE INDEX (PRIMARY) */")
    .filter(Edge::sink_id.lt(5))
    .count(tx)
    .await?;
# let _ = n;
# Ok(()) }
```

## 188. `tsvector` and domain columns (AH, D1250)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Tsvector;
# #[model(table = "tsv_docs")]
# pub struct Doc { pub id: Id<Doc>, pub body_tsv: Option<Tsvector> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::Tsvector;

// A `tsvector` column is a typed field; migration spelling is `t.tsvector("body_tsv")`.
Doc::new().body_tsv(Tsvector::new("'a':1A,3 'b':2")).create(db).await?;
# Ok(()) }
```

A column of a `CREATE DOMAIN` type reads and writes as its base type (a `text` domain is a `String`).

## 206. PostgreSQL intervals (RF, D961)

`PgInterval` is PostgreSQL's three-part `interval`: months, days and microseconds, kept apart
because a month or a day has no fixed length (`days(1)` is not `hours(24)`).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgInterval;
#[model(table = "spans")]
pub struct Span {
    pub id: Id<Span>,
    pub len: Option<PgInterval>,           // interval
}
# async fn run(db: &Db) -> Result<()> {
Span::new().len(PgInterval::new(14, 3, 5_500_000)).create(db).await?;
Span::query().filter(Span::len.gt(PgInterval::days(1))).all(db).await?;
# Ok(()) }
```

Builders: `years`, `months`, `days`, `hours`, `minutes`, `seconds`, `plus`, `From<chrono::Duration>`
(time only). Migration column `t.interval("c")`. PostgreSQL only; `Error::Unsupported` on SQLite.
Rails: `t.interval`.

## 207. Schema-qualified enum types (RF, D962)

Enum DDL takes `"schema.type"` names everywhere a type name goes, as Rails does:

```rust,ignore
s.create_schema("app");
s.create_enum("app.mood", ["sad", "ok"]);
s.create_table("app.people", |t| { t.id(); t.enum_native("feel", "app.mood"); });
s.add_enum_value("app.mood", "happy");
s.rename_enum_value("app.mood", "ok", "fine");
s.rename_enum("app.mood", "feeling");      // stays in `app`
```

`create_enum` / `drop_enum` / `add_enum_value` / `rename_enum` / `rename_enum_value` and the
`enum_native` column render `"app"."mood"`. SQLite has no types, so it emits nothing and keeps the
column's `CHECK`. Rails: `create_enum "app.mood"`, `rename_enum`, `add_enum_value`.

## 208. Set a column from a subquery (SA, D947)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_visits")]
# pub struct Visit { pub id: Id<Visit>, pub started_at: Timestamp, pub ended_at: Option<Timestamp>, pub duration_s: Option<i64> }
# #[model(table = "qc_v_events")]
# pub struct Event { pub id: Id<Event>, pub visit_id: Id<Visit>, pub occurred_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
// Visit.where(ended_at: nil).update_all("ended_at = (SELECT MAX(at) FROM events WHERE visit_id = visits.id),
//                                        duration_s = <seconds between>")
use loco_orm::sql::{max, seconds_between};

let last_event = || {
    Event::query()
        .correlate::<Visit>()
        .filter(Event::visit_id.eq(Visit::id))
        .scalar(max(Event::occurred_at))
};
Visit::filter(Visit::ended_at.is_null())
    .change()
    .ended_at(last_event())
    .duration_s(seconds_between(last_event(), Visit::started_at))
    .update_all(db)
    .await?;
# Ok(()) }
```

`Query::correlate::<Outer>()` opens a subquery that may read the outer table; `.scalar(expr)` closes it as one value,
`(SELECT expr FROM child WHERE ..)`, of the expression's type and always nullable (NULL when no row matches). Call
`correlate` before `filter`, since the filter is what reads the outer table. `seconds_between(later, earlier)` is whole
seconds: `CAST((julianday(later) - julianday(earlier)) * 86400 AS INTEGER)` on SQLite (floating, truncating toward
zero) and `CAST(FLOOR(EXTRACT(EPOCH FROM later - earlier)) AS BIGINT)` on PostgreSQL. NULL when either side is NULL.

## 195. SQLite connection options: directories, `database_exists`, shared cache (PY, D664)

A file database whose parent directories are missing is still opened: they are created first
(`Error::Configuration` if that fails), as Rails does for `sqlite3_create_folder`.

```rust,ignore
let opts = ConnectOptions::new("sqlite://tmp/data/app.sqlite3");
assert!(!opts.database_exists()?);          // true for sqlite::memory:, Unsupported on PostgreSQL
let db = Db::connect_with(opts.shared_cache(true)).await?;
assert!(db.shared_cache());
```

Pragmas stay `.pragma("cache_size", "1000")`, `.journal_mode(..)`, `.synchronous(..)`; a file database starts
from Rails 8's defaults and each option overrides one. A name or value that is not a plain word is an
`Error::Configuration`. `shared_cache` and `database_exists` are `Error::Unsupported` on PostgreSQL.

## 196. Filtered binds in the SQL log (ST, D1010)

The SQL log line (`loco_orm::sql=debug`, `StatementEvent::log_line`) shows each bind under the column it
feeds, `[["id", 10]]`, or under `nil` when no column owns it, `[[nil, "abcd"]]`. A bind whose column the
process-wide default filter hides is shown as `[FILTERED]`:

```rust,ignore
let _filters = loco_orm::filter::set_default([AttrFilter::name_contains("auth")]);
// select id from users where "auth_token" = ?   [["auth_token", "[FILTERED]"]]
```

Only name-based entries (`name_contains`, `name_where`) apply; a log bind knows its column, not its model.

## 209. Generate a day series with a recursive CTE (SA, D948)

A report that shows every day, including days with no rows, needs the days themselves. Build them with a recursive CTE
over a one-column shape and `add_days`, then LEFT JOIN the facts on the day. Put the fact filters in the ON clause, so a
day with no matching row stays in the result with zero counts.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::{add_days, count_distinct, count_of, date, select, val};
# #[model(table = "ds_hits")]
# pub struct Hit { pub id: Id<Hit>, pub visitor: i64, pub at: Timestamp }
#[model(table = "days", key = none)]
pub struct Day {
    pub day: Date,
}
# async fn run(db: &Db) -> Result<()> {
# let first: Date = any();
# let last: Date = any();
let days = Query::<Day>::recursive_cte(select(val(first)), |days| {
    days.filter(Day::day.lt(last)).select(add_days(Day::day, 1))
});
let rows: Vec<(Date, i64, i64)> = days
    .left_join_on::<Hit, _, _>(date(Hit::at).eq(Day::day))
    .order_by(Day::day)
    .group_by(Day::day)
    .select((Day::day, count_of(Hit::id), count_distinct(Hit::visitor)))
    .all(db)
    .await?;
# Ok(()) }
```

`select(expr)` is a table-less `SELECT` used as the base case. `add_days(date, n)` moves a date by a whole number of days
(negative moves back): `date(x, '+1 day')` on SQLite, `CAST(x + INTERVAL '1 day' AS DATE)` on PostgreSQL. Use
`count_of(col)` rather than `count()` on the joined side, so an empty day counts 0. On a grouped query `order_by` comes
before `group_by`.

## Range functions and set operators (RF, D963)

Range columns already take the containment operators (`contains`, `overlaps`, `adjacent_to`, ...). D963 adds the functions and set operators PostgreSQL has over ranges, as typed methods on `RangeOps`:

## 198. `Isolation::ReadUncommitted` on SQLite (PY, D666)

```rust,ignore
let db = Db::connect_with(ConnectOptions::new(url).shared_cache(true).max_connections(2)).await?;
db.transaction_with(TxOptions::new().isolation(Isolation::ReadUncommitted), async |tx| {
    // sees rows another connection has written but not committed
    Ok(())
}).await?;
```

SQLite offers only this level, as Rails' `transaction_isolation_levels` does; it sets `PRAGMA read_uncommitted = 1`
for the transaction and resets it to 0 before the `COMMIT` or `ROLLBACK`, so the pooled connection is clean afterwards.
Without `shared_cache(true)` the call is `Error::TransactionIsolation` ("enable shared_cache .."), and any other level
is `Error::TransactionIsolation` too. `default_isolation` stays PostgreSQL only.

## 199. Range functions and set operators (RF, D963)

Range columns already take the containment operators (`contains`, `overlaps`, `adjacent_to`, ...). D963 adds the functions and set operators PostgreSQL has over ranges, as typed methods on `RangeOps`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table = "pg_spans")]
# pub struct Span { pub id: Id<Span>, pub r: Option<PgRange<i32>> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::{PgRange, RangeOps};

// Rows whose range is empty, or starts at 5, or never ends.
Span::query().filter(Span::r.is_empty());
Span::query().filter(Span::r.lower_bound().eq(5));
Span::query().filter(Span::r.upper_bound().is_null());

// Set operators return a range expression you can compare or merge further.
Span::query().filter(Span::r.union(PgRange::from(5..9)).eq(PgRange::from(1..9)));
Span::query().filter(Span::r.intersection(PgRange::from(3..7)).eq(PgRange::from(3..5)));
Span::query().filter(Span::r.merge(PgRange::from(30..40)).lower_bound().eq(1));
# Ok(()) }
```

`lower_bound` and `upper_bound` are nullable (unbounded and empty ranges give NULL). `union` and `difference` are PostgreSQL's `+` and `-`: it raises an error when the result would not be one contiguous range, so filter first. `merge` is `range_merge`, which always succeeds. All of it is PostgreSQL only; on SQLite the statement fails with `Unsupported`.

## Infinity and BC dates (RF, D965)

`float8` columns hold `f64::INFINITY`, `f64::NEG_INFINITY` and NaN as plain `f64`. Date and timestamp columns that may be `infinity` use `Infinitable<T>` (`Finite`, `Infinity`, `NegInfinity`); it works in `eq`, `between` and `update_all` like any other value:

`sql::collate(expr, collation)` is `expr COLLATE ..` for one statement, in a filter, an order or a group. The column
form is the migration's `.collation(Collation)`. `Binary` is `BINARY` on SQLite and `"C"` on PostgreSQL, `Named` is the
quoted collation name on both. PostgreSQL has no `NOCASE`, so `Collation::NoCase` there is `Error::Unsupported`
(compare `lower(col)` instead), the same answer the column form gives.
Test: `tests/sr_generated.rs` (`guide_collate`).

## 185. Geometric and network values, text forms and arrays (SR, D792, D793)

The `loco_orm::pg` value types (`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon`, `Circle`,
`Inet`, `Cidr`, `MacAddr`) parse and print PostgreSQL's text forms, so a value typed in a form or
copied out of `psql` is a Rust value:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> std::result::Result<(), Box<dyn std::error::Error>> {
# use loco_orm::pg::{Box2D, Cidr, Inet, Line, MacAddr, Point};
let p: Point = "(1.5, 2)".parse()?;
let b: Box2D = "(0,0),(2,2)".parse()?;      // corners are put in order, as PostgreSQL does
let l = Line::through(Point::new(0.0, 0.0), Point::new(1.0, 1.0))?;   // {1,-1,0}
let host: Inet = "10.0.0.1".parse()?;        // /32 (or /128) unless a prefix is written
let net: Cidr = "10.1.2.0/24".parse()?;      // bits right of the prefix must be zero
let net = Cidr::masked("10.1.2.9".parse()?, 24);   // or clear them
let nic: MacAddr = "08-00-2b-01-02-03".parse()?;   // ':' '-' '.' or none, any case
# Ok(()) }
```

A bad value is a `pg::ParseError` (`invalid input syntax for type point: "x"`). `parse_blank_as_none`
is for a form field: a blank string is `None`, anything else must parse.

These types, and `PgInterval`, also make array columns: `Vec<Point>`, `Vec<Inet>`, `Vec<Polygon>`...
(`point[]`, `inet[]`) bind and read like any array, as `Option<Vec<T>>` when null is allowed.
There is no migration method for them; add the column with `s.execute("ALTER TABLE .. ADD COLUMN ..
point[]")`. `dump_schema` writes a `point`, `polygon`, `inet`, `macaddr`, range, `money`, `interval`
or `hstore` column as its migration method with its default (`t.point("spot").default_sql("'(1,2)'")`)
instead of an `ALTER TABLE`. Arrays of these types are still written as `s.execute`. PostgreSQL only;
`Error::Unsupported` on SQLite. Rails: `t.point`, `t.inet`, `t.macaddr` and `array: true`.

## 186. Bit strings: text forms and the dump (SR, D794)

On top of BE's `BitString` and `t.bit` / `t.bit_varying` (§182, D1030): `BitString` parses `"0101"`,
`"0xF"` and `"xF"` (hex, four bits a digit) with `str::parse`, a character that is not a bit is a
`ParseError`, and the schema dump keeps `t.bit(..).limit(n)` and `t.bit_varying(..).limit(n)`.

## Schema-qualified enum types (RF, D962)

## 210. Infinity and BC dates (RF, D965)

`float8` columns hold `f64::INFINITY`, `f64::NEG_INFINITY` and NaN as plain `f64`. Date and timestamp columns that may be `infinity` use `Infinitable<T>` (`Finite`, `Infinity`, `NegInfinity`); it works in `eq`, `between` and `update_all` like any other value:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Infinitable;
# #[model(table = "qc_things")]
# pub struct Thing { pub id: Id<Thing>, pub name: String, pub day: Option<Infinitable<Date>> }
# async fn run(db: &Db) -> Result<()> {
Thing::query().filter(Thing::day.between(Infinitable::NegInfinity, Infinitable::Infinity));
Thing::query().filter(Thing::name.eq("a")).change().day(Infinitable::Infinity).update_all(db).await?;
# Ok(()) }
```

Dates before the common era are written the way PostgreSQL wants them: chrono year 0 is 1 BC, year -1 is 2 BC, and the bound text carries ` BC`. PostgreSQL only.

## Money sums and defaults (RF, D966)

`Money` columns aggregate and default like any other typed column. `sum` over money is money (`None` for no rows), and a migration default is a typed `Money`, not a string.

## 211. Money sums and defaults (RF, D966)

`Money` columns aggregate and default like any other typed column. `sum` over money is money (`None` for no rows), and a migration default is a typed `Money`, not a string.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Money;
# #[model(table = "prices")]
# pub struct Price { pub id: Id<Price>, pub cost: Option<Money> }
# async fn run(db: &Db) -> Result<()> {
# let t: &mut loco_orm::migrate::TableBuilder = any();
t.money("cost").default(Money("9.99".parse().unwrap())).null();
let total: Option<Money> = Price::query().sum(Price::cost, db).await?;
# Ok(()) }
```

PostgreSQL only.

## Serial and identity columns (RF, D967)

`t.id()` makes a `bigint` identity key. Any other column can be an identity column too, and reflection says whether a column came from `serial` (a sequence default) or `IDENTITY`.

## 212. Serial and identity columns (RF, D967)

`t.id()` makes a `bigint` identity key. Any other column can be an identity column too, and reflection says whether a column came from `serial` (a sequence default) or `IDENTITY`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let mut t: loco_orm::migrate::TableBuilder = any();
t.integer("seq").identity();                 // GENERATED BY DEFAULT AS IDENTITY
let col = db.schema().table("orders").await?.unwrap().columns[1].clone();
assert!(col.identity && !col.serial);        // `serial` is true only for serial/bigserial
# Ok(()) }
```

PostgreSQL only; SQLite errors on a non-key identity column.

## 182. hstore arrays, citext and bit strings (BE, D1030)

Three more PostgreSQL types in `loco_orm::pg`, all `Error::Unsupported` on SQLite (value and migration column alike).

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::*;
#[model(table = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub payload: Option<HstoreArray>,   // hstore[]: Vec<Option<Hstore>>
    pub label: Option<Citext>,          // citext (needs `CREATE EXTENSION citext`)
    pub flags: Option<BitString>,       // bit(8) / bit varying(4)
}
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
s.enable_extension("citext");
s.create_table("things", |t| {
    t.id();
    t.hstore_array("payload").null();
    t.citext("label").null();
    t.bit("flags", 8).default_sql("B'00000011'");   // t.bit_varying("v", 4); t.bit_unsized("b")
});

Thing::new().label(Citext::new("Cased Text")).create(db).await?;
Thing::query().filter(Thing::label.eq(Citext::new("cased text"))).all(db).await?; // matches; no lower()
BitString::parse("0101");                                  // None unless every char is 0 or 1
# Ok(()) }
```

`Hstore` cycles every awkward string (quotes, commas, `=>`, backslashes, newlines, `NULL`, unicode)
unchanged, and an `hstore[]` keeps `NULL` elements and the empty array. A `Citext` reads back in the
case it was written; the database compares it case-insensitively, `eq_ignore_case` does the same in
Rust. A bit string binds as `varbit`, so the column decides the type, and PostgreSQL rejects a value
whose length a `bit(n)` column does not take (Rails: `PostgresqlBitStringTest`, `CitextTest`,
`HstoreTest`).

## 183. Pool counters, flush, prepopulate and keepalive (BE, D1031, D1033)

`db.pool_status()` reports `size`, `idle`, `busy()` and `waiting`: the callers blocked in
`Db::acquire` or a transaction's `BEGIN` for a free connection (Rails `pool.stat`; an autocommit
statement queued behind a saturated pool is not counted). `db.flush_idle(keep).await` closes idle
connections down to `keep` open ones and `db.prepopulate().await?` opens connections up to
`min_connections`. `PoolSettings` maps `max_age`, `idle_timeout`, `checkout_timeout` and
`min_connections`; a `keepalive` also starts a timer (`ConnectOptions::keepalive_interval`) that pings
every idle connection each `reaping_frequency` and closes the dead ones, so a connection a firewall or
`pg_terminate_backend` dropped is replaced before a statement meets it. The task ends with the pool.
## 213. Database tasks, create and drop (ST, D1005)

`Db::create_database(url, options)` / `Db::drop_database(url)` answer `true` when they acted and
`false` when the database was already there / already gone. On Postgres `options` is the
`CREATE DATABASE .. WITH` clause, e.g. `ENCODING='UTF8' TEMPLATE=template0 LC_COLLATE='C' LC_CTYPE='C'`
(default `ENCODING='UTF8'`); read the result back with `db.charset()` and `db.collation()`. With
`Db::database_exists(url)` this is the `db:create`/`db:drop`/`db:exists` set; the URL is always an argument.
The stored case is kept on read. PostgreSQL only.

## 214. Generated columns, stored and virtual (SA, D951)
## Collections of an unsaved owner (SA, D950)

Rails lets `Firm.new.clients` hold records before the firm exists. Here the draft owner is a `Graph::create(..)`: the collection lives in the graph and nothing is sent until `save`.

- `.has_many(Firm::clients, child)` is `push`/`<<`/`concat`, `attached(Firm::clients)` is `size`, `detach(Firm::clients, shape)` is `destroy` of a built child, and rebuilding the graph is `= [..]`. None of these sends a statement.
- `graph.includes(Firm::clients, &stored)` is `include?`: false until `stored` is attached, true after. It compares keys in the graph and sends no statement.
- A draft that already holds the key a relation links by reads by that key with one statement: `Firm::new().name("David").related(Firm::essays)` (a custom `primary_key`). A blank key reads nothing and sends none, and `Client::new().related(Client::firm)` is `None` without a statement.

## Generated columns, stored and virtual (SA, D951)

`t.integer("total").generated("qty * price")` is a stored generated column; `t.string("lower_name").virtual_as("LOWER(name)")` is a virtual one (Rails `t.virtual .., as: .., stored: false`), computed when read. Both work in `create_table` and `change_table`. SQLite has both; PostgreSQL has stored columns, and virtual ones from PostgreSQL 18.

`db.schema().table(..)` reports each generated column's expression (read back from the table's SQL on SQLite, where the pragma gives none) and whether it is virtual (`DbColumn::generated_virtual`), and `dump_schema` writes it back as `.generated(..)` or `.virtual_as(..)`.

Mark the model field `#[column(generated)]`: it is read, but the create shape, the changeset and `new_from` have no way to write it, and it never counts as a required column. A raw write to it is refused by the database.

```rust,ignore
#[model(table = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub qty: i32,
    #[column(generated)]
    pub total: Option<i32>, // qty * price, filled by the database
}
```

## 215. hstore keys and edits (RF, D969)

On top of `contains`, `contained_by`, `has_key` and `value`, an `hstore` column has `has_all_keys(&[..])`
(`?&`), `has_any_key(&[..])` (`?|`), `merge(other)` (`||`) and `without_key(k)` (`- k`). The last two give
an hstore expression, so `update_all` edits keys in place; both key tests are typed `Cond`s, an empty
list is true for `has_all_keys` and false for `has_any_key`. `Hstore` also has `contains_key`, `len`,
`is_empty`, `without`, `merge` and `FromIterator<(K, V)>`. SQLite refuses with `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Hstore, HstoreEdit, HstoreOps};
# #[model(table = "qc_stores")]
# pub struct Store { pub id: Id<Store>, pub name: String, pub attrs: Option<Hstore> }
# async fn run(db: &Db) -> Result<()> {
Store::filter(Store::attrs.has_all_keys(&["a", "b"])).all(db).await?;
Store::filter(Store::name.eq("a")).change()
    .attrs(Store::attrs.merge(Hstore::new().with("z", "9")))
    .update_all(db).await?;
# Ok(()) }
```

## SQLite connection settings (RF, D970)
## PostgreSQL foreign tables (SA, D954)

A foreign table (`CREATE FOREIGN TABLE`, for example over `postgres_fdw`) is a data source but not a table. `db.schema()` reports it that way, and a model over it reads and writes like any other. The wrapper, server, user mapping and the foreign table itself are DDL you run (`raw::execute`); there is no typed form for them.

```rust,no_run
# use loco_orm::prelude::*;
#[model(table = "foreign_professors", key = none)]          // Rails: primary_key is nil
pub struct ForeignProfessor { pub id: i32, pub name: String }

#[model(table = "foreign_professors")]                      // Rails: self.primary_key = "id"
pub struct ForeignProfessorWithPk { #[key] pub id: i32, pub name: String }

# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let schema = db.schema();
schema.table_exists("foreign_professors").await?;          // false
schema.data_source_exists("foreign_professors").await?;     // true
schema.foreign_tables().await?;                             // ["foreign_professors"]
schema.foreign_table_exists("foreign_professors").await?;   // true
# Ok(())
# }
```

`tables()` leaves foreign tables out; `data_sources()` lists tables, views, then foreign tables. A model with a declared key can `find`, `create` (with an explicit `id`, since the remote default is not reachable through the wrapper), `change().update` and `delete`. On SQLite `foreign_tables()` is empty and `foreign_table_exists` is `false`. Rails: `foreign_tables`, `foreign_table_exists?`, `data_source_exists?`.
## SQLite shared cache and read uncommitted (RF, D970)

`ConnectOptions` carries the SQLite settings Rails' `database.yml` has: `shared_cache`, `read_only`,
`journal_mode`, `synchronous`, `pragma`, `lock_timeout` (SQLite `busy_timeout`) and `strict_strings`
(sections 183 to 185 above). The pool always uses UTF-8. `Isolation::ReadUncommitted` runs only on a
shared-cache pool; each is `Error::Unsupported` on PostgreSQL.

## Truncate a timestamp (SA, D944)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let url: &str = any();
let db = Db::connect_with(ConnectOptions::new(url)
    .keepalive_interval(Some(Duration::from_secs(20)))).await?;
let queued = db.pool_status().waiting;
db.flush_idle(1).await; // keep one
# Ok(()) }
```

## Read a JSON key (SA, D945)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "json_events")]
# pub struct Event { pub id: Id<Event>, pub properties: Option<Json<serde_json::Value>> }
# async fn run(db: &Db) -> Result<()> {
// Event.where("properties->>'plan' = ?", "pro").count
use loco_orm::sql::json_text;

let pro: i64 = Event::filter(json_text(Event::properties, "plan").eq("pro")).count(db).await?;
let dotted: i64 = Event::filter(json_text(Event::properties, "a.b").eq("x")).count(db).await?;
# Ok(()) }
```

`json_text(doc, key)` is the text of one top-level key of a JSON column: `doc ->> 'key'` on PostgreSQL,
`json_extract(doc, '$."key"')` on SQLite. The key is a literal, not a path, so `a.b` names one key (the SQLite path
is quoted for you). It is NULL when the key is absent, the value is JSON null, or the document is NULL. A key that
holds a double quote is `Error::Configuration` on SQLite. It returns the text of a scalar; a nested object comes back
as its JSON text.

## 193. Set a column from a subquery (SA, D947)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "visits")]
# pub struct Visit {
#     pub id: Id<Visit>,
#     pub started_at: Timestamp,
#     pub ended_at: Option<Timestamp>,
#     pub duration_s: Option<i64>,
# }
# #[model(table = "visit_events")]
# pub struct Event { pub id: Id<Event>, pub visit_id: Id<Visit>, pub occurred_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
// Visit.where(ended_at: nil).update_all("ended_at = (SELECT MAX(at) FROM events WHERE visit_id = visits.id),
//                                        duration_s = <seconds between>")
use loco_orm::sql::{max, seconds_between};

let last_event = || {
    Event::query()
        .correlate::<Visit>()
        .filter(Event::visit_id.eq(Visit::id))
        .scalar(max(Event::occurred_at))
};
Visit::filter(Visit::ended_at.is_null())
    .change()
    .ended_at(last_event())
    .duration_s(seconds_between(last_event(), Visit::started_at))
    .update_all(db)
    .await?;
# Ok(()) }
```

`Query::correlate::<Outer>()` opens a subquery that may read the outer table; `.scalar(expr)` closes it as one value,
`(SELECT expr FROM child WHERE ..)`, of the expression's type and always nullable (NULL when no row matches). Call
`correlate` before `filter`, since the filter is what reads the outer table. `seconds_between(later, earlier)` is whole
seconds: `CAST((julianday(later) - julianday(earlier)) * 86400 AS INTEGER)` on SQLite (floating, truncating toward
zero) and `CAST(FLOOR(EXTRACT(EPOCH FROM later - earlier)) AS BIGINT)` on PostgreSQL. NULL when either side is NULL.

## 185. `strict_strings`: SQLite without double-quoted string literals (PY, D668)
## 194. Generate a day series with a recursive CTE (SA, D948)
## 216. `strict_strings`: SQLite without double-quoted string literals (PY, D668)

```rust,ignore
let db = Db::connect_with(ConnectOptions::new("sqlite://app.db").strict_strings(true)).await?;
// SELECT "nosuchcolumn"  -> Error (no such column), not the string 'nosuchcolumn'
```

Rails' `strict: true` for SQLite. It turns off `SQLITE_DBCONFIG_DQS_DML` and `_DDL` on every pooled connection as it
is opened, so a misspelt double-quoted identifier is an error instead of a silent string. Quoted identifiers that name a
real column and single-quoted literals are untouched. The default is off, as in Rails. On PostgreSQL the option is a
documented no-op. The only `unsafe` is one `sqlite3_db_config` call in the tiny `loco-orm-sqlite-ffi` crate; `loco-orm`
itself keeps `forbid(unsafe_code)`.
SQLite has no row locks or serializable conflicts; a busy database is `StatementTimeout`, as Rails maps `SQLite3::BusyException` (D1838).

## 217. PostgreSQL extensions (SA, D953)

In a migration, `s.enable_extension("hstore")` is `CREATE EXTENSION IF NOT EXISTS`, `s.disable_extension("hstore")` is `DROP EXTENSION IF EXISTS`, and `s.disable_extension_cascade("hstore")` adds `CASCADE` (Rails `force: :cascade`). Without the cascade, an extension that a column depends on cannot be dropped and the migration fails with PostgreSQL's message. A name with a schema, `s.enable_extension("other_schema.hstore")`, installs it into that schema.

```rust,ignore
let schema = db.schema();
schema.extension_enabled("hstore").await?;      // true / false
schema.extensions().await?;                     // ["hstore", "other_schema.citext"]
```

`extensions()` lists every installed extension but `plpgsql`; one outside the current schema is named `schema.name`, and `dump_schema` writes it that way. On SQLite the list is empty and `enable_extension` is `Error::Unsupported`. Rails: `enable_extension`, `disable_extension`, `extensions`, `extension_enabled?`.
## 218. PostgreSQL foreign tables (SA, D954)

A foreign table (`CREATE FOREIGN TABLE`, for example over `postgres_fdw`) is a data source but not a table. `db.schema()` reports it that way, and a model over it reads and writes like any other. The wrapper, server, user mapping and the foreign table itself are DDL you run (`raw::execute`); there is no typed form for them.

```rust,ignore
let schema = db.schema();
schema.table_exists("foreign_professors").await?;          // false
schema.data_source_exists("foreign_professors").await?;     // true
schema.foreign_tables().await?;                             // ["foreign_professors"]
schema.foreign_table_exists("foreign_professors").await?;   // true

#[model(table = "foreign_professors", key = none)]          // Rails: primary_key is nil
pub struct ForeignProfessor { pub id: i32, pub name: String }

#[model(table = "foreign_professors")]                      // Rails: self.primary_key = "id"
pub struct ForeignProfessorWithPk { #[key] pub id: i32, pub name: String }
```

`tables()` leaves foreign tables out; `data_sources()` lists tables, views, then foreign tables. A model with a declared key can `find`, `create` (with an explicit `id`, since the remote default is not reachable through the wrapper), `change().update` and `delete`. On SQLite `foreign_tables()` is empty and `foreign_table_exists` is `false`. Rails: `foreign_tables`, `foreign_table_exists?`, `data_source_exists?`.
## 219. PostgreSQL enum type DDL (SA, D955)

`create_enum`, `drop_enum` and `rename_enum_value` are reversible migration steps, and the type name may carry a schema. `drop_enum_if_exists` does nothing when the type is gone; plain `drop_enum` of a missing type is an error. An empty value list is allowed. On SQLite no enum type exists, so these steps send nothing.

```rust,ignore
s.create_enum("color", ["blue", "green"]);
s.create_table("enums", |t| { t.id(); t.enum_native("best_color", "color").default("blue"); });
s.rename_enum_value("color", "blue", "red");          // reverts to "blue"
s.drop_enum_if_exists("color", ["blue", "green"]);    // reverts to create_enum
s.create_enum("other.mood", ["sad", "ok"]);           // schema-qualified; so is the column type
db.schema().enums().await?;                           // [("color", ["blue", "green"])]
db.schema().table_exists("other.moods").await?;       // schema-qualified table names work
```

`enums()` lists the current schema's types. Rails: `create_enum`, `drop_enum(.., if_exists:)`, `rename_enum_value`, `enum_types`, `table_exists?("schema.table")`.

## 220. Collections of an unsaved owner (SA, D950)

Rails lets `Firm.new.clients` hold records before the firm exists. Here the draft owner is a `Graph::create(..)`: the collection lives in the graph and nothing is sent until `save`.

- `.has_many(Firm::clients, child)` is `push`/`<<`/`concat`, `attached(Firm::clients)` is `size`, `detach(Firm::clients, shape)` is `destroy` of a built child, and rebuilding the graph is `= [..]`. None of these sends a statement.
- `graph.includes(Firm::clients, &stored)` is `include?`: false until `stored` is attached, true after. It compares keys in the graph and sends no statement.
- A draft that already holds the key a relation links by reads by that key with one statement: `Firm::new().name("David").related(Firm::essays)` (a custom `primary_key`). A blank key reads nothing and sends none, and `Client::new().related(Client::firm)` is `None` without a statement.

## 221. Geometric operators, NULLs and reflecting PostgreSQL types (RF, D971)

`distance`, `contains`, `contained_by` and `overlaps` work on `box`; `distance` also on `lseg`, `line` and
`path`. A box-to-box distance is between the centres; a shape and a NULL column never match an operator.
`DbColumn::pg_kind()` reports which PostgreSQL-only type a reflected column is (`PgKind::Point`,
`Inet`, `Int4Range`, `Hstore`, ..), with `column.array` saying whether it is an array of it:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::migrate::reflect::PgKind;
# async fn run(db: &Db) -> Result<()> {
for column in db.schema().columns("places").await? {
    if column.pg_kind() == Some(PgKind::Point) && column.array { /* point[] */ }
}
# Ok(()) }
```

## 222. A JSON column that may hold invalid text, `LenientJson` (IN, D773)

`Json<T>` fails the load when the stored text is not a `T`. `LenientJson<T>` reads the way Rails
does: the document is `value: None` and the stored text stays in `raw` (`payload` is `nil`,
`payload_before_type_cast` is the text). Writing a new document replaces the text. It matters on
SQLite, where a `json` column is text and anything can be stored; PostgreSQL's `json`/`jsonb`
reject invalid text on write, so there `value` is only `None` for a document that is not a `T`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table = "g183_items")]
# pub struct Item { pub id: Id<Item>, pub payload: Option<LenientJson<serde_json::Value>> }
# async fn run(db: &Db, id: Id<Item>) -> Result<()> {
let item = Item::find(id, db).await?;
if let Some(p) = &item.payload {
    // p.raw == "---", p.value == None  when the column holds invalid JSON
    # let _ = (&p.raw, &p.value);
}
item.change()
    .payload(LenientJson::new(serde_json::json!("fixed")))
    .update(db)
    .await?;
# Ok(()) }
```

## 223. Pool counters, flush, prepopulate and keepalive (BE, D1031, D1033)

`db.pool_status()` reports `size`, `idle`, `busy()` and `waiting`: the callers blocked in
`Db::acquire` or a transaction's `BEGIN` for a free connection (Rails `pool.stat`; an autocommit
statement queued behind a saturated pool is not counted). `db.flush_idle(keep).await` closes idle
connections down to `keep` open ones and `db.prepopulate().await?` opens connections up to
`min_connections`. `PoolSettings` maps `max_age`, `idle_timeout`, `checkout_timeout` and
`min_connections`; a `keepalive` also starts a timer (`ConnectOptions::keepalive_interval`) that pings
every idle connection each `reaping_frequency` and closes the dead ones, so a connection a firewall or
`pg_terminate_backend` dropped is replaced before a statement meets it. The task ends with the pool.

```rust,ignore
let db = Db::connect_with(ConnectOptions::new(url)
    .keepalive_interval(Some(Duration::from_secs(20)))).await?;
let queued = db.pool_status().waiting;
db.flush_idle(1).await; // keep one
```


## 224. `ltree` columns and collation in the schema dump (ST, D1013)

PostgreSQL's `ltree` label path is a typed value, `Ltree`, with a migration column `t.ltree("path")` and two operators on `LtreeOps`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::*;
# #[model(table = "qc_trees")]
# pub struct Tree { pub id: Id<Tree>, pub path: Option<Ltree> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::{Ltree, LtreeOps};

// s.enable_extension("ltree"); t.ltree("path").null();
let path = |t: &str| Ltree::parse(t).unwrap();
Tree::new().path(path("1.2.3.4")).create(db).await?;

Tree::query().filter(Tree::path.descendant_of(path("1.2"))); // path <@ '1.2'
Tree::query().filter(Tree::path.ancestor_of(path("1.2.3.4"))); // path @> '1.2.3.4'
# Ok(()) }
```

`Ltree::parse` accepts labels of `A-Z a-z 0-9 _` joined by dots (the empty path too) and returns `None` otherwise, so a bad path never reaches the database. Reading uses the binary form (a version byte, then the text). PostgreSQL only; on SQLite the statement fails with `Unsupported`.


## 225. Encrypted attributes: the model-level API (BE, D1034)
The schema dump now reports a column's collation when it is not the type's default, and writes it back as `.collation(..)`: `"C"` and SQLite `BINARY` are `Collation::Binary`, `NOCASE` is `Collation::NoCase`, anything else is `Collation::Named("..")`. `DbColumn::collation` carries it (PostgreSQL from `pg_attribute.attcollation`; SQLite from the `CREATE TABLE` text, which its pragmas do not report).

## Encrypted attributes: the model-level API

An `Option<Encrypted<S>>` field is an encrypted column (Rails `encrypts`). The model knows which:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct Det;
# impl Scheme for Det { const DETERMINISTIC: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# pub struct Rand;
# impl Scheme for Rand { const DETERMINISTIC: bool = false; fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table = "qc_enc_people")]
# pub struct Person {
#     pub id: Id<Person>,
#     pub name: String,
#     pub email: Option<Encrypted<Det>>,
#     pub note: Option<Encrypted<Rand>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let person: Person = any();
Person::encrypted_attributes();                 // ["email", "note"]
Person::deterministic_encrypted_attributes();   // ["email"]
person.ciphertext_for("email");                 // Some(stored text) for the current value
person.encrypt(db).await?;                     // Rails `encrypt`: rewrite the row's encrypted columns as ciphertext
person.decrypt(db).await?;                     // Rails `decrypt`: rewrite them as plaintext
# Ok(()) }
```

`encrypt` and `decrypt` write by key with no callbacks, validation or timestamps (Rails
`update_columns`), and can be repeated. `decrypt` leaves plaintext in the column, so reading the row
back needs `support_unencrypted_data: true`, as in Rails. `ciphertext_for` on a non-deterministic
column seals the current value afresh; it does not return the ciphertext already stored.
`EncryptedRecord` is in the prelude.


**Binary columns.** `Option<EncryptedBytes<S>>` on a `bytea`/`blob` column encrypts raw bytes (the
stored value is the JSON message as bytes, as in Rails). `Option<EncryptedJson<T, S>>` encrypts a
serialized value (`serialize :logo, coder: JSON` + `encrypts :logo`): `T` is written as JSON and the
JSON is encrypted. Both honour `previous` schemes and `support_unencrypted_data`; neither appears in
`encrypted_attributes()` or `encrypt`/`decrypt` (those read text columns).

**Defaults.** `#[column(default)]` is the database's default, so it is stored as plain text and read
back through `support_unencrypted_data`. For Rails' app-side default (the default is encrypted on
insert) use `#[column(generate = untitled)]` with `fn untitled() -> Encrypted<Det>`.

**Changes.** Dirty tracking compares encrypted columns by plaintext: writing the value a column
already holds is no change (`saved_change_to_attribute` is false), though a fresh seal of it differs.

## 226. Typed JSON reads, trimming, pinned values, raw conditions

A `Json<T>` expression has `JsonPath` reads on both dialects: `text_at(path)`, `number_at(path)` and
`bool_at`. `ltrim(expr)` and `rtrim(expr)` drop leading or trailing spaces; a `char(n)` column is
blank-padded, so `rtrim(city).eq("SPRINGFIELD")` ignores the padding. `Query::where_values_hash()`
returns the column values the conditions pin down (each top-level `AND`ed `column = value` or
`IS NULL`; `IN`, ranges and `OR` pin nothing). A `RawCond`, built by `condition`, is a raw SQL
fragment usable as a condition; each `?` outside a quoted string takes the next bound value.



## 227. Aliased correlated subqueries, hstore edits, portable raw text

`correlate_alias::<A, Outer>()` starts a correlated subquery over the table of alias `A` that can
also read the outer table `Outer`, for a subquery over the same table as the outer query: inner
columns are `A::col(Post::author_id)`, outer ones `Post::id`.

`HstoreEdit` is the hstore trait with `has_all_keys(&[..])` and `has_any_key(&[..])` beside the
`HstoreOps` reads (PostgreSQL only).

`portable_sql(text, dialect)` is the text a portable raw statement runs as: SQLite keeps it, PostgreSQL
numbers each `?` as `$1`, `$2`, and `??` is a literal `?`.

## 228. Full-text documents and advisory locks (HP, D1151, D1153)

`Tsvector` (`loco_orm::pg`) is a `tsvector` column value, held in PostgreSQL's text form. Declare the
column with `t.tsvector("text_vector")` and the field as `Option<Tsvector>`:

```text
Doc::new().text_vector(Tsvector::new("'text' 'vector'")).create(&db).await?;
// reads back as Tsvector("'text' 'vector'"); positions and weights (`'cat':3A,5`) are kept and
// the lexemes come back sorted, as the server stores them. SQLite: `Unsupported`.
```

`raw::try_advisory_lock(&conn, key)` takes a session-level advisory lock without waiting and returns
whether this connection now holds it; `raw::advisory_unlock(&conn, key)` releases it and returns `false`
when it was not held. Both take a pinned `Connection` (`db.acquire().await?`), because the lock belongs to
one session, and are `Unsupported` on SQLite.
Advisory locks are `Connection::advisory_lock(key)` and `release_advisory_lock(key)` (another unit's API; D1153 only adds their test).

## 400. Typed full-text search (PY, D679)

`loco_orm::pg` has the PostgreSQL full-text functions as typed expressions. The first argument of each is the
text-search configuration (a name such as `"english"`).

```text
use loco_orm::pg::{to_tsvector, websearch_to_tsquery, TsvectorOps, Weight};

let doc = to_tsvector("english", Article::title).set_weight(Weight::A)
    .concat_vector(to_tsvector("english", Article::body).set_weight(Weight::B));
let query = websearch_to_tsquery("english", "rust -java");
let hits: Vec<(Id<Article>, f64)> = Article::query()
    .filter(Article::status.eq("published") & doc.clone().matches(query.clone()))   // doc @@ query
    .select((Article::id, doc.clone().rank(query.clone())))                         // ts_rank
    .order_by(doc.rank(query).desc())
    .order_by(Article::id)
    .all(&db).await?;
```

Query builders: `to_tsquery`, `plainto_tsquery`, `phraseto_tsquery`, `websearch_to_tsquery`. On a document:
`matches`, `rank`, `rank_cd` (both `f64`), `set_weight`, `concat_vector`; `ts_headline(config, text, query, options)`
marks matches in a text. Every one is `Unsupported` on SQLite; use `ilike` there. A query value has no readable
form, so use it in a condition or a rank, not as a selected column.

## 401. Event-sourced projections: windows, causation chains, buckets (PY, D1550)

An append-only `events` table (`stream_id`, `seq`, `payload` json, `caused_by` self-reference) is
read four ways, all typed; the `auditlog` corpus app runs each against ActiveRecord.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
use loco_orm::expr::{Window, first_value, last_value, lag_by, lag_or, lead_or, ntile, row_number};

// every window helper takes a Window; build one per use with a macro (Window is generic)
macro_rules! per_stream { () => { Window::new().partition_by(Event::stream_id).order_by(Event::seq.asc()) } }

let n   = row_number().over(per_stream!());          // 1, 2, 3 .. per stream
let prv = lag_by(Event::kind, 2).over(per_stream!()); // Nullable: NULL for the first two rows
let nxt = lead_or(Event::seq, 1, -1).over(per_stream!()); // NotNull: -1 past the last row
let q   = ntile(4).over(Window::new().order_by(Event::id.asc())); // quartile 1..4
let _ = Event::query().select((n, prv, nxt, q));
# Ok(()) }
```

`lag_by`/`lead_by` take an offset and return a nullable column; `lag_or`/`lead_or` add a default and
return a not-null one. `first_value`/`last_value` need an explicit frame, because the default
frame ends at the current row and `last_value` would just echo it:
`.frame(Frame::rows(Bound::UnboundedPreceding, Bound::UnboundedFollowing))`.

**Projection rebuild.** "Newest event per stream" is a derived table over `row_number` (a window
cannot sit in `WHERE`): `Query::<Ranked>::derived(select)` with `.as_(Ranked::rn)`, then filter
`rn = 1`. Fold the sums with `group_by`, upsert into `snapshots`, and rerun: the rebuild is idempotent.

**Causation chains.** `Query::<Chain>::recursive_cte(base, |q| q.join_on::<Event, _, _>(..).select(..))`
walks `caused_by` upward (ancestors of one event) or downward (descendants per root, then
`group_by(root).having(count > 1)`). Carry a `depth` column so the result is orderable.

**Time buckets.** `date_trunc(TruncUnit::Day, Event::occurred_at)` (unit first) with `FILTER`
sums; the same code renders `date_trunc` on PostgreSQL and a `strftime` form on SQLite.

**Append-only.** A trigger refusing UPDATE/DELETE surfaces through `Error`; match on the message
or label, not on a driver code. `seconds_between` on SQLite rounds to the millisecond before
truncating, so a whole 5 s gap is 5, not 4 (negative fractions still truncate toward zero, PG floors).

## 402. Money: Decimal columns, rounding modes, FX tables (PY, D1551)

Amounts are `Decimal` columns (`decimal(18,4)`), rates `decimal(18,8)`. Arithmetic stays in SQL and
stays exact on PostgreSQL; the `payments` corpus app runs every pattern below against ActiveRecord.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "qc_payments")]
# pub struct Payment { pub id: Id<Payment>, pub reference: String, pub currency: String, pub amount: Decimal }
# #[model(table = "qc_fx_rates")]
# pub struct FxRate { pub id: Id<FxRate>, pub currency: String, pub as_of: Date, pub usd_per_unit: Decimal }
# async fn run(db: &Db) -> Result<()> {
# let day: Date = any();
use loco_orm::expr::{round, round_mode, sum};
use loco_orm::sql::RoundMode;

// a join on the currency and one rate date, then Payment::amount * FxRate::usd_per_unit
let usd = Payment::amount * FxRate::usd_per_unit;
let rows: Vec<(String, Decimal, Decimal)> = Payment::query()
    .join_on::<FxRate, _, _>(FxRate::currency.eq(Payment::currency) & FxRate::as_of.eq(day))
    .select((Payment::reference, round(usd.clone(), 2),
             round_mode(usd, 2, RoundMode::HalfEven)))
    .all(db).await?;
# Ok(()) }
```

`round` is half away from zero (Rails' `:half_up`). `round_mode(expr, digits, mode)` adds
`HalfDown`, `HalfEven` (banker's), `TowardZero`, `Floor` and `Ceiling`, built in `render/` for both
dialects and checked against `rust_decimal`'s strategies on SQLite and PostgreSQL. On SQLite a
decimal is a double, so a tie that is not exact in binary (12.345) is not seen as a tie: keep
rates and test amounts binary-exact there, or compare on PostgreSQL.

**Rate at a date with gaps.** "The newest rate on or before the day" is `row_number()` over
`(partition by currency order by as_of desc)` in a derived table, filtered to `rn = 1`; a weekend
gets Friday's rate and a day before any rate gets nothing. A currency with no rate at all is a
`left_join_on` whose conversion is NULL (`Option<Decimal>`), never zero.

**Idempotent capture.** Look up the `idem_key` first (a failed INSERT burns a PostgreSQL sequence
value), insert on a miss, and answer a `unique_violation` with the winner's row. Rebuild
`payments.captured` from `sum(captures.amount)` in the same transaction; a CHECK
(`captured <= amount`) refuses an over-capture, the transaction rolls back whole, and the label is
`check_violation`. Drift between `sum(round(x))` and `round(sum(x))` is real money: decide which
one the ledger books, and round once.

Advisory locks are `Connection::advisory_lock(key)` and `release_advisory_lock(key)` (another unit's API; D1153 only adds their test).
## 229. Encrypted attributes that ignore case (RF, D972)
## Geometric operators, NULLs and reflecting PostgreSQL types (RF, D971)

`distance`, `contains`, `contained_by` and `overlaps` work on `box`; `distance` also on `lseg`, `line` and
`path`. A box-to-box distance is between the centres; a shape and a NULL column never match an operator.
`DbColumn::pg_kind()` reports which PostgreSQL-only type a reflected column is (`PgKind::Point`,
`Inet`, `Int4Range`, `Hstore`, ..), with `column.array` saying whether it is an array of it:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# use loco_orm::migrate::reflect::PgKind;
for column in db.schema().columns("places").await? {
    if column.pg_kind() == Some(PgKind::Point) && column.array { /* point[] */ }
}
# Ok(()) }
```

## Encrypted attributes that ignore case (RF, D972)

Rails' `encrypts :name, deterministic: true, ignore_case: true` keeps a downcased, queryable column
and an `original_name` column that keeps the case. Here that is two typed fields tied by
`IgnoreCase<Folded, Original>`: `Folded` is a deterministic scheme with `DOWNCASE = true`
(checked at compile time), `Original` a plain scheme.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Encrypted, EncryptionConfig, Encryptor, IgnoreCase, Scheme};
# fn keys() -> &'static Encryptor {
#     static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
#     KEYS.get_or_init(|| {
#         let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
#             "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "salt", "support_unencrypted_data": true,
#         })).unwrap();
#         Encryptor::new(&cfg).unwrap()
#     })
# }
# pub struct NameFolded;
# impl Scheme for NameFolded { const DETERMINISTIC: bool = true; const DOWNCASE: bool = true; fn encryptor() -> &'static Encryptor { keys() } }
# pub struct NameOriginal;
# impl Scheme for NameOriginal { fn encryptor() -> &'static Encryptor { keys() } }
# #[model(table = "qc_ic_people")]
# pub struct Person {
#     pub id: Id<Person>,
#     pub name: Option<Encrypted<NameFolded>>,
#     pub original_name: Option<Encrypted<NameOriginal>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let p: Person = any();
type Name = IgnoreCase<NameFolded, NameOriginal>;
let (name, original) = Name::pair("Alice Smith");
Person::new().name(Some(name)).original_name(Some(original)).create(db).await?;
Person::filter(Person::name.eq(Name::query("ALICE SMITH"))).all(db).await?; // finds it
Name::read(p.name.as_ref(), p.original_name.as_ref()); // Some("Alice Smith")
# Ok(()) }
```

`read` falls back to the folded value for a row that has no `original_name`. `Name::queries(..)`
gives the `in_list` candidates over previous schemes and unencrypted data.

## 230. Encryption row tests: messages, properties, serializer, unencrypted data (RF, D973)
## Encryption row tests: messages, properties, serializer, unencrypted data (RF, D973)

`tests/crypto_messages.rs` pins the `crypto` wire format: `Message` headers are add-only, `Properties` behave like a
typed map with reserved keys, and `JsonSerializer::load` turns any malformed JSON, non-base64 payload or second level
of nesting into `ErrorKind::Decryption`. `tests/d973_unencrypted.rs` shows `EncryptionConfig::support_unencrypted_data`:
off, a plain stored value is refused; on, it is read as is and encrypted on the next write.

## 350. Composite `through`: `dependent = nullify` and a singular `set` (AR, D1314)

§133 builds the join row of a `has_many … through` over composite links. Two writers named one column of a link and
were `Error::Unsupported` for a link of several; both now use every component:

- `dependent = nullify` sets every column of the link to the target NULL (`SET tag_shop = NULL, tag_code = NULL`).
  A column the link to the owner also names (a sharded join row's `blog_id`) is left alone, so the row stays the
  owner's. `delete`, `replace` and `clear` take this path.
- `set` on a `has_one … through` updates the one join row by all the columns of the link to the target, again leaving
  a column both links name at the owner's value (the owner's value wins, as it does on insert); with no join row it
  inserts one. `clear` destroys it.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table = "memos", key = (blog_id, id))]
#[has_many(memo_tags: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_many(tags: Tag, through = memo_tags, source = tag, dependent = nullify)]
#[has_one(first_link: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_one(main_tag: Tag, through = first_link, source = tag)]
pub struct Memo { pub blog_id: i32, #[column(default)] pub id: i64, pub title: String }

#[model(table = "memo_tags")]
#[belongs_to(tag: Tag, foreign_key = (tag_shop, tag_code))]
pub struct MemoTag {
    pub id: Id<MemoTag>,
    pub blog_id: i32,
    pub memo_id: i64,
    pub tag_shop: Option<i32>,
    pub tag_code: Option<i64>,
}

#[model(table = "memo_tag_names", key = (shop_id, code))]
pub struct Tag { pub shop_id: i32, pub code: i64, pub name: String }

# async fn run(db: &Db, memo: Memo, a: Tag, b: Tag) -> Result<()> {
memo.assoc(Memo::tags).push(&a, db).await?;
memo.assoc(Memo::tags).delete(&a, db).await?;   // UPDATE memo_tags SET tag_shop = ?, tag_code = ? (both NULL)
memo.assoc(Memo::main_tag).set(&a, db).await?;  // INSERT: blog_id, memo_id, tag_shop, tag_code
memo.assoc(Memo::main_tag).set(&b, db).await?;  // UPDATE of that row: tag_shop, tag_code
memo.assoc(Memo::main_tag).clear(db).await?;    // DELETE of the join row
# Ok(()) }
```

`tests/ck_through_more.rs` runs this page's behaviour and statements on SQLite and Postgres.

## 330. A row stream over a driver cursor, `stream(db)` (CM, D927)

`Query::stream(db)` is the typed cursor: one statement, rows decoded as they arrive, no `LIMIT` batching
(Rails' `find_each` without the batches). It returns a `RowStream<M>` with `next()` (`Result<Option<M>>`) and
`each(async |row| ..)` (rows seen). Soft-delete scopes, `readonly` narrowing and in-memory overlays apply as for `all`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "stream_notes")]
# pub struct Note { pub id: Id<Note>, pub owner: String, pub qty: i32 }
# async fn run(db: &Db) -> Result<()> {
let mut rows = Note::filter(Note::owner.eq("ann")).order_by(Note::qty).stream(db).await?;
while let Some(note) = rows.next().await? {
    // another statement on `db` is fine while the stream is open
    let again = Note::find(note.id, db).await?;
}
# Ok(()) }
```

- On a `Db` or `Replica` the stream owns one pooled connection until it is drained or dropped; a driver task
  reads ahead at most 16 rows. Dropping the stream half read cancels the task and returns the connection.
- With a pool of one connection, a second pool call while the stream is open (and the read-ahead is full) fails
  `Error::PoolTimeout`; it does not hang. A second `stream` fails at the call.
- On a `Transaction` or `Savepoint` one connection cannot serve two statements, so the rows are read first and then
  iterated; writes made on the transaction inside the loop work.

## 331. Row locks and optimistic locking across contexts (CM, D928)

`for_update()`, `for_share()`, `.skip_locked()` and `.nowait()` run the same on a `Db`, a transaction, a savepoint and a
pool of one connection. On PostgreSQL a second session that meets a held row gets `Error::LockTimeout` from
`nowait`, steps over it with `skip_locked`, and two claimers using `skip_locked` never take the same row. SQLite has
no row locks: it renders no lock clause (as Rails does), so the same reads answer the same rows, and the write
transaction itself serialises writers. `#[lock_version]` behaves alike on both dialects: the loser of a race on one
row gets `Error::Stale` from `update` and from `delete`.

## 332. Nested, filtered and counted preloads across contexts (CM, D929)

`.with(Shop::items.order_by(Item::name).with(Item::notes))` loads two levels in one batch per level, and the same
call gives the same rows on a `Db`, a transaction, a savepoint, a pool of one connection and a current-thread runtime.
`Shop::items.filter(..)` and `.order_by(..)` shape the loaded rows of each parent; a parent with no match gets an
empty list, and a missing `has_one` gives `None`. A soft-deleted target is left out unless the preload says
`with_deleted()` or `only_deleted()`. When the parents are paged with `limit`, the preload follows that page.
A count per parent is `Shop::items.related_count()` in a filter: it counts live rows only, as the preload does.

## 333. Migrations and the runner across contexts (CM, D930)

A `Migrations` set of reversible steps (create/drop table, add/rename/remove column, add/remove index and reference,
enum create/drop, `execute_with_down`) runs the same way on SQLite and PG: `up`, `up_to`, `down`, `down_to`, `redo`
and `reset` return the steps they applied, `status()` shows each step Pending or Applied, and `down_to(0)` leaves no
table behind. `Migrations::check_reversible()` fails before anything runs when a step cannot invert; plain
`remove_column`, `drop_table` and `execute` are irreversible, the `_with` forms are not. A failing step stops the run,
leaves the version where it was and applies nothing of itself. A NOT NULL column without a default over rows, a
unique index over duplicates and a drop of a referenced table all fail with a typed error and a schema unchanged.
Two runners started together apply every step once between them; on PG a runner that cannot take the advisory lock
within `lock_timeout` returns `Error::MigrationLocked`.

## 334. Filters, ordering and paging across contexts (CM, D931)

The comparison filters (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `between`), the set filters (`in_list`, `not_in_list`, with
an empty list matching nothing and everything), `is_null` / `is_not_null`, the pattern filters (`like`, `not_like`,
`ilike`, `starts_with`, `ends_with`, `contains`) and the boolean operators `&`, `|`, `!` return the same rows on a `Db`,
a transaction, any savepoint depth, a one-connection pool, a current-thread runtime, a reader, in-memory and WAL SQLite
and a non-default PG schema. A comparison never matches a NULL column, and `starts_with("%")` matches a literal percent
sign, not a wildcard. Ordering by `asc()` / `desc()` with `nulls_first()` / `nulls_last()`, `reverse_order()`, `limit`,
`offset`, `paginate(page, size, ex)` (a page past the end is empty and keeps the total) and `select(..).distinct()`
agree on both dialects.

## 335. Column types across contexts (CM, D932)

A row of every scalar type (`i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `String` in `varchar` and in `text`, `Vec<u8>`,
`Date`, `Time`, `Timestamp`, `Decimal`, `Uuid`, `serde_json::Value`, a `#[db_enum]`, `Option<_>` of each, and the `Id<M>`
key) is written and read back equal on a `Db`, a transaction, a savepoint and a one-connection pool, on SQLite and PG:
integer extremes, a leap day, a time with microseconds, a timestamp with microseconds, a decimal with six places that
never goes through a float, quotes, backslashes and non-ASCII text, bytes containing 0 and 255, nested JSON, and an
absent optional. An equality filter on a uuid, decimal, timestamp, enum or date column finds the row. A `#[db_enum]`
binds as text, so on PG the column is `text` with a `CHECK`; a native PG enum type is not bound by the model yet.

## 336. Joins across contexts (CM, D1700)

`join` and `left_join` along a declared `belongs_to` or `has_many`, and `join_alias` / `left_join_alias` for a self-join
(a player and their coach), return the same rows on a `Db`, a transaction, a savepoint, a one-connection pool, a
current-thread runtime, a reader and a non-default PG schema. An inner join drops a parent with no children, a left join
keeps it with an absent (`Option`) right side, a filter on the joined table narrows the join, and an aliased left join
keeps the root with no coach.


## 480. Nested `while_preventing_writes(false)` (SR, D1650)

Inside a `preventing_writes()` guard, Rails lets a nested `while_preventing_writes(false)` write again.
Here the guard hands back the executor it wraps:

```rust,no_run
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn guide_prevent_nested(db: &Db) -> Result<()> {
let guard = db.preventing_writes();
let _ = Note::new().title("a").archived(false).score(1).body("a").create(&guard).await; // Err(Error::ReadOnly)
Note::new().title("b").archived(false).score(1).body("b").create(guard.allowing_writes()).await?; // lands
# Ok(())
# }
```

```rust,ignore
let guard = db.preventing_writes();
Note::new().body("a").create(&guard).await;                  // Err(Error::ReadOnly)
Note::new().body("b").create(guard.allowing_writes()).await?; // lands
```

`allowing_writes()` returns `&E`, the executor under the guard, so the guard itself still refuses
everything sent through it. Test: `loco-orm/tests/sr_prevent_writes_nested.rs` (SQLite, Postgres).
Rails has no built-in `with_count` (it is `left_joins(:reviews).group(:id).select("COUNT(..)")`, or a counter
cache); Laravel's `withCount` is the model. A count over a filtered subset of the children
(`withCount(['reviews as x' => ..])`) is `with_count(rel.filter(cond))`, and a count loaded for the rows of a
preload is `with(rel.with_count(..))` (§357). `tests/ar_with_count.rs` runs the behaviour, the statement count and the serialized form on
SQLite and Postgres.

## 352. `limit_per_parent`: the first `n` rows of each parent in one preload (AR, D1325)

`Author::books.order_by(..).limit_per_parent(n)` inside `with(..)` loads at most `n` target rows for each
parent (Rails 7.2 `limit_per_parent`, the "latest three comments of each post" preload). It stays one
statement for the whole page of parents: the rows are numbered
`ROW_NUMBER() OVER (PARTITION BY <owner key> ORDER BY <the include's order>)` in a derived table and the
numbers `<= n` are kept, which is portable to SQLite 3.25+ and Postgres. The order decides which `n` are the
first; without an `order_by` the database picks.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let authors = Author::query()
    .with(Author::books.order_by(Book::id.desc()).limit_per_parent(3)) // the newest three of each
    .all(db).await?;                                                    // 2 statements

for author in &authors {
    println!("{}: {} recent books", author.last_name, author.books().len());
}
# Ok(()) }
```

It composes with the rest of the include: a `filter` is applied before the numbering, a `through` relation is
numbered in its one joined statement (the owner key rides out of the derived table), and `.with(..)` under it
loads the kept rows only. `with_count` beside it is not limited. A limited include is read, not joined: it is
not available to `eager_load`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let books = Book::query()
    .with(Book::reviews.order_by(Review::id.desc()).limit_per_parent(2).with(Review::customer))
    .with_count(Book::reviews)          // the whole count, beside the last two reviews
    .all(db).await?;
# Ok(()) }
```

`Query::limit_per(partition, order, n)` (D1022) is the same window on a query of the child model itself.
`tests/ar_limit_per_parent.rs` runs the behaviour and asserts the `ROW_NUMBER() OVER (PARTITION BY` statement on
SQLite and Postgres.

## 353. `strict_loading`: rows that refuse a lazy association query (AR, D1326)

`Book::query().strict_loading()` marks every row of the query, `book.strict_loading()` marks
one row (Rails `strict_loading!`), and `is_strict_loading()` reads the mark (Rails
`strict_loading?`). On a strict row an explicit `related(..)`, `related_unscoped(..)` or
`related_through(..)` returns `Error::StrictLoading` and sends no statement; an association
preloaded with `with(..)` reads as usual.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
let books = Book::query().strict_loading().all(db).await?;
let book = &books[0];
assert!(book.is_strict_loading());
match book.related(Book::author).one(db).await {
    Err(Error::StrictLoading { .. }) => {}
    _ => panic!("lazy access on a strict row must fail"),
}
# Ok(()) }
```

The mark on one row, and on one association only (Rails' `strict_loading` option on a
preload): `with(Book::author.strict_loading())` marks the loaded authors, the books stay
plain.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db, book: Book) -> Result<(), Error> {
let book = book.strict_loading();
assert!(book.is_strict_loading());
let books = Book::query().with(Book::author.strict_loading()).all(db).await?;
assert!(!books[0].is_strict_loading());
# Ok(()) }
```

The `mode: :n_plus_one_only` form and the propagation of the query mark into nested includes are
section 358.

Declared on the model (`self.strict_loading_by_default = true`), every row of the model is strict, however it was
loaded. Declared on one association (Rails `has_many :books, strict_loading: true`, D1345, corrected in D1841), it
is the association that is strict, not the rows: reading it lazily, `author.related(Author::books)`, is refused with
`Error::StrictLoading` and sends no statement, whatever the owner says (Rails' `Association#violates_strict_loading?`
answers `reflection.strict_loading?` when the option is given). A preload still reads it, and the rows it reads are
not marked.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table = "sd_doc_authors")]
#[has_many(books: Book, strict_loading)]
pub struct Author { pub id: Id<Author>, pub name: String }

#[model(table = "sd_doc_books")]
#[belongs_to(author: Author)]
pub struct Book { pub id: Id<Book>, pub author_id: Id<Author>, pub title: String }

#[model(table = "sd_doc_tags", strict_loading_by_default)]
pub struct Tag { pub id: Id<Tag>, pub label: String }

# async fn f(db: &Db, author: Author) -> Result<(), Error> {
assert!(matches!(
    author.related(Author::books).all(db).await,
    Err(Error::StrictLoading { .. })
));
let authors = Author::query().with(Author::books).all(db).await?;
assert!(!authors[0].books()[0].is_strict_loading());
let tags = Tag::query().all(db).await?;
assert!(tags.iter().all(|t| t.is_strict_loading()));
# Ok(()) }
```


## 354. Named rows: `#[derive(Row)]` for raw SQL and `#[projection]` with `select_as` (AR, D1336)

A tuple names nothing. `#[derive(Row)]` reads a raw statement's rows into a struct by column
**name**, so the select list can be in any order and can return more columns than the struct
reads. A field of type `Option<T>` reads a column that can be NULL; `#[row(rename = "..")]`
names the column when it is not the field's name. Any type a tuple entry can be works as a
field. `raw::query::<T>(..)` then ends in `all`, `first` (an `Option`) or `one` as ever (Rails
`find_by_sql`, whose rows carry the extra columns as attributes).

```rust
# use loco_orm::{prelude::*, raw, guide::bookstore::*};
#[derive(Row, Debug)]
pub struct Bestseller {
    pub title: String,
    #[row(rename = "sold")]
    pub copies: i64,
    pub isbn: Option<String>,
}

# async fn guide_derive_row(db: &Db) -> Result<()> {
let rows: Vec<Bestseller> = raw::query::<Bestseller>(
    "SELECT b.title, SUM(li.quantity) AS sold, NULL AS isbn
       FROM books b JOIN line_items li ON li.book_id = b.id
      GROUP BY b.title ORDER BY sold DESC LIMIT ?")
    .portable()
    .bind(10_i64)
    .all(db)
    .await?;
# let _ = rows;
# Ok(()) }
```

A column the statement does not return is an `Error::Decode` that names the struct and the
column; a NULL in a field that is not an `Option` is the same error.

`#[projection(Book)]` is the typed counterpart: a struct whose fields are columns of `Book` of
the same name and exactly the same type (checked when it compiles; `Option<T>` for a nullable
column). `select_as::<BookLine>()` selects those columns, in field order, and returns
`Vec<BookLine>`. It takes the place of `select((..))` in a chain, so filters, order, limit,
`first` and the other terminals read as they do there.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
#[projection(Book)]
#[derive(Debug)]
pub struct BookLine {
    pub id: Id<Book>,
    pub title: String,
    pub price: Decimal,
}

# async fn guide_select_as(db: &Db) -> Result<()> {
let lines: Vec<BookLine> = Book::query().order_by(Book::title).select_as::<BookLine>().all(db).await?;
let cheap: Option<BookLine> = Book::filter(Book::price.lt(Decimal::from(10)))
    .select_as::<BookLine>()
    .first(db)
    .await?;
# let _ = (lines, cheap);
# Ok(()) }
```

Rails `select(:id, :title)` returns partially filled `Book`s whose other attributes raise
when read; a projection is a different type that has only what was selected. A field that
is not the column of its name, or is an expression, carries `#[select(..)]` with the
expression; its type must be the expression's own (`i64` for `count()`, `Option<i64>` for
`max` of a column). A grouped query takes `select_as` as well:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
#[projection(Book)]
#[derive(Debug)]
pub struct YearStat {
    #[select(Book::year_published)]
    pub year: i32,
    #[select(count())]
    pub books: i64,
    #[select(max(Book::views))]
    pub most_viewed: Option<i32>,
}

# async fn guide_select_as_grouped(db: &Db) -> Result<()> {
let stats: Vec<YearStat> = Book::query()
    .group_by(Book::year_published)
    .order_by(Book::year_published)
    .select_as::<YearStat>()
    .all(db)
    .await?;
# let _ = stats;
# Ok(()) }
```

Not built: `select_as` over a column of a joined model (a projection names the columns of the
one model it is declared for; select a tuple across a join), a `#[cte]` struct (`derive(Row)`
does not make one), `stream` for a named row, and `#[derive(Row)]` on a tuple struct or enum.


## 232. Ordering groups, and the model-level shortcuts

A grouped query orders its groups by a grouped column or by an aggregate, with the same
`order_by` a plain query has (Rails `group(..).order(Arel.sql("COUNT(*) DESC"))`). It comes
before or after `having`, and its terms add to the ones already there:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_order_groups(db: &Db) -> Result<()> {
let busiest: Vec<(Id<Customer>, i64)> = Order::query()
    .group_by(Order::customer_id)
    .order_by((count().desc(), Order::customer_id.asc()))
    .select((Order::customer_id, count()))
    .limit(5)
    .all(db)
    .await?;
# let _ = busiest;
# Ok(()) }
```

`join`, `left_join`, `group_by` and the one-number calculations (`sum`, `minimum`, `maximum`,
`average`) are methods of a query, and a model type has the same names as shortcuts for
`Model::query().<name>(..)` (Rails `Order.joins(..)`, `Order.group(..)`, `Order.sum(..)`).
A query narrowed by `filter(..)` is still a query, so everything chains after it:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_scoped(db: &Db) -> Result<()> {
let revenue: Option<Decimal> = Order::sum(Order::total, db).await?;
let shipped: Option<Decimal> = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .sum(Order::total, db)
    .await?;
let per_customer = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .group_by(Order::customer_id)
    .select((Order::customer_id, sum(Order::total)))
    .all(db)
    .await?;
# let _ = (revenue, shipped, per_customer);
# Ok(()) }
```

## 233. Date arithmetic

`Date` is `chrono::NaiveDate`: a calendar day with no time zone. Subtracting two dates gives a
duration whose `num_days()` is the count of days between them, with the end excluded (a stay
from the 1st to the 4th is three nights). Add days with `+ Duration::days(n)` (chrono's
`Duration` is `chrono::TimeDelta`), and bucket by month with `format`, which needs no trait
import:

```rust
# use loco_orm::prelude::*;
# fn main() {
let check_in = Date::from_ymd_opt(2025, 6, 28).unwrap();
let check_out = Date::from_ymd_opt(2025, 7, 3).unwrap();
let nights = (check_out - check_in).num_days();
let month = check_in.format("%Y-%m").to_string();
# assert_eq!((nights, month.as_str()), (5, "2025-06"));
# }
```

Keep date ranges half-open (`check_in <= day AND day < check_out`), so the day one stay ends
and the next begins belongs to one of them. A `Timestamp` is the same with a time of day;
`.date()` takes the day out of it.

## 234. Rounding a `Decimal`

`Decimal::round_dp(n)` rounds half to even (banker's rounding): `2.345` is `2.34`. Rails'
`round(2)` rounds half away from zero, `2.345` is `2.35`. To get Rails' answer, name the
strategy:

```rust
# use loco_orm::prelude::*;
# fn main() {
use rust_decimal::RoundingStrategy::MidpointAwayFromZero;
let amount = Decimal::new(2345, 3); // 2.345
let bankers = amount.round_dp(2);
let rails = amount.round_dp_with_strategy(2, MidpointAwayFromZero);
# assert_eq!((bankers.to_string(), rails.to_string()), ("2.34".into(), "2.35".into()));
# }
```

Round once, at the end: summing rounded values is not the rounded sum. A `decimal(10, 2)`
column stores the value as the database rounds it on write (PostgreSQL rounds half away from
zero), so round in Rust first when the stored number must match what was shown.

## 235. Joining back to the table you started from

`Author.joins(books: :author)` and `Employee.joins(:manager)` read a table twice. Rails names
the second read for you; so does `join`: it is read under an alias (`<table>_1`), so the statement
is valid and the join still narrows the rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::Dialect;
# fn main() -> Result<()> {
let sql = Employee::join(Employee::manager).to_sql(Dialect::Sqlite)?;
# assert!(sql.contains(r#"INNER JOIN "employees" AS "employees_1""#), "{sql}");
let back = Author::join(Author::books).join(Book::author).to_sql(Dialect::Sqlite)?;
# assert!(back.contains(r#"AS "authors_1""#), "{back}");
# Ok(())
# }
```

Typed columns name the table the query started from, so a condition on `Employee::name` reads the
employee, not the manager. To filter on the aliased read, join it under an alias you choose with
`join_alias` (§5.1).

## 420. `unscope(:group)` on a grouped query, and a relation scope that groups (EA, D704)

`unscope(Clause::Group)` takes the grouping off, as Rails' `unscope(:group)`; on a `Grouped` query it
keeps the grouping and works on the rest, so `unscope(Clause::Having)` drops the `HAVING` only.
`unscope_group()` (§95) still turns a grouped query back into plain rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::{Clause, Dialect};
# fn main() -> Result<()> {
let plain = Supplier::query().group_by(Supplier::name).unscope(Clause::Group).records().to_sql(Dialect::Sqlite)?;
# assert!(!plain.contains("GROUP BY"), "{plain}");
# Ok(())
# }
```

A relation scope may group: end it with `records()`, as Rails' `-> { group(:id).having("..") }`.
`related` and a preload write the `GROUP BY` and `HAVING`; a `join`, `with` or `exists` refuses such a
scope, because a join cannot hold a grouped read.

```rust,ignore
#[has_many(big_birds: Bird, foreign_key = nest_id,
           scope = |q| q.group_by(Bird::id).having(Bird::weight.gt(1)).records())]
let heavy = nest.related(Nest::big_birds).all(db).await?;
```

`tests/ea_scope_group.rs` and `tests/sc_features.rs` run this on SQLite and, with `ORM_PG_URL`, PostgreSQL.

## 421. A scoped link read twice by a `through` chain (EA, D705)

`related` of a `has_many … through` that reads a scoped table twice (Rails'
`test_has_many_through_with_scope_should_respect_table_alias`) writes the scope on both reads: the
earlier read is the alias `<table>_1` and its scope names the alias. `tests/ea_through_alias.rs` runs
`users[0].family_members` on SQLite and PostgreSQL.

## 422. `hstore` columns: stores, arrays and store accessors (EA, D706)

An `hstore` column is a typed `Hstore` (a map of text keys to optional text), an `hstore[]` column an
`HstoreArray`. A migration declares them with `t.hstore("tags")` / `t.hstore_array("payload")` after
`s.enable_extension("hstore")`. A column default is `.default_sql("''")` or a text store such as
`'"users"=>"read"'`. A store is compared by its entries, so the same keys in another order is not a change.

Rails' `store_accessor :settings, :language` over an `hstore` is a typed key projection, `Key::hstore`:

```rust,ignore
const LANGUAGE: Key<Row, Hstore, Option<String>> =
    Key::hstore(Row::settings, |h| h.get("language").map(str::to_owned));
let change = row.change().settings(doc);
change.will_save_change_to_key(LANGUAGE);        // Rails will_save_change_to_language?
change.attribute_change_key(LANGUAGE);           // Rails language_change
```

`tests/ea_pg_hstore.rs` runs the 40 ported `hstore_test.rb` rows on PostgreSQL (and the SQLite refusal);
no oracle trace is recorded for hstore, so they are native tests like `py_pg_xml` (D669).

## 423. Geometric columns read as Rails reads them (EA, D707)

`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon` and `Circle` parse every text form Rails accepts
(`"(1, 2)"`, `"2.0, 3, 5.5, 7.0"`, `"<(5.3, 10.4), 2>"`, `"{2, 3, 5.5}"`) with `str::parse`, and
`Point::from([x, y])` is the array form. A blank string is no value (`parse_blank_as_none`). PostgreSQL
stores its own canonical text: a box is reordered to its upper-right corner first, a line given by two
points becomes `{a,b,c}`. A column default is `.default_sql("'(12.2,13.3)'")` and the schema dump keeps
the type and the default. `tests/ea_pg_geometric.rs` runs this on PostgreSQL.

## 424. Hstore values cast, serialize and take a coder (EA, D708)

`Hstore::from_iter` stringifies keys and values (`[("bool", true)]`, `[("number", 5)]` read back `"true"`,
`"5"`), as Rails casts a hash on assignment. `Hstore` is `Serialize`/`Deserialize`, so a record snapshot
round-trips through serde and the `Key::hstore` accessors keep working on the restored store. For a
typed value over an hstore column, implement `HstoreCodec` (`dump`/`load`) and declare the column as
`CodedHstore<MyCoder>`; the value is `.0` and the column is `Clone`. A point column also takes a
`Point { x, y }` literal or `Point::from((x, y))`. `tests/ea_pg_hstore.rs` and `ea_pg_geometric.rs` run this.

## 236. A JSON array column, `Vec<Json<T>>` (IN, D774)

Rails' `t.json :objects, array: true` is a `json[]` (or `jsonb[]`) column. Here it is `Vec<Json<T>>`
(`Option<..>` when it may be NULL), the same way `Vec<String>` is a `text[]`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use serde_json::json;
#[model(table = "events")]
pub struct Event {
    pub id: Id<Event>,
    pub objects: Option<Vec<Json<serde_json::Value>>>,
}
# async fn run(db: &Db) -> Result<()> {
Event::new().objects(Some(vec![Json(json!({"foo": "bar"}))])).create(db).await?;
# Ok(()) }
```

Both `json[]` and `jsonb[]` columns read and take it (PostgreSQL casts the bound `jsonb[]` on assignment).
SQLite has no arrays: reading or binding one is `Unsupported`.

## 231. Names added by other units, as the guide now states them (HP, D1154)

**Encryption** (`loco_orm::crypto`, `loco_orm::encryption`). `Cipher` is AES-256-GCM, whose `iv_length()`
is its nonce size. A `Compressor` turns a payload into bytes with `deflate` and back with `inflate`;
`Zlib` is the default. `Digest` names the hash of a key derivation, `Key::derive_from(password, salt)`
derives a `Key`, and a `KeyGenerator` makes keys: `random_key(len)` bytes, `random_hex_key(len)` as hex,
`derive_key_from(password, len)` from a password. A `ContentEncryptor` encrypts with `encrypt_message`
and reads with `decrypt_message`; `NullEncryptor` passes data through, `EncryptingOnly` encrypts and
returns data to decrypt as it is, and `ReadOnlyNull` returns data as it is and refuses to encrypt. A
`TextEncryptor` is what `encrypts` calls, with `is_encrypted(stored)`. A `Message` takes headers with
`add_header` and `add_headers`; `Header` is one header value, and `Properties` reads them back (`iv`,
`auth_tag`, `encrypted_data_key`, `encrypted_data_key_id`, `compressed`) and merges with `add_all`.
`EncryptionError` is the error and `Res<T>` the result of the module. In `loco_orm::encryption`, an
`Encryptor` is a built key set, a `Scheme` says which keys a column uses (`Scheme::encryptor` builds
its `Encryptor`), `OneOrMany` is one key or several, `Previous` is a scheme data may still be stored
under, `Encrypted::is_encrypted` and `Encrypted::decrypt_text` read a stored value, and
`Encryptor::supports_unencrypted` says whether plain stored values are accepted. `EncryptedColumn`
describes how a column is encrypted (deterministic, downcased).

**Connections and queries.** `ConnectOptions::schema_search_path(&["a", "b"])` sets `search_path` on
every new connection, `Db::prepared_statements_enabled()` reads whether the pool prepares statements,
`Connection::advisory_lock(key)` and `release_advisory_lock(key)` take and release a session advisory
lock (PostgreSQL). `avg_interval(expr)` averages an interval column. `Query::with_owner(Inverse::rel,
&owner)` hands the rows the record they were read through, so the inverse needs no statement.
`IntoBind` is what `raw::query(..).bind(..)` accepts: any `SqlType`, and `&str` as text.
`Fixtures::with_template(hook)` expands `<%= expr %>` tags in a fixture file before it is read.

**Migrations.** `t.oid(name)` (`TableBuilder::oid`, `ColumnBuilder::oid`) is a PostgreSQL `oid` column.
Schemas: `schema.create_schema_if_not_exists(name)`, `create_schema_force(name)` (drop then create),
`create_schema_with(name, force, if_not_exists)`, `drop_schema_if_exists(name)` and
`set_schema_search_path(&[..])`. `SchemaReader::schema_names()` lists schemas,
`pk_and_sequence_for(table)` returns a `PkSequence` (the key column and its sequence), and
`set_pk_sequence(table, value)` sets that sequence so the next key is `value + 1`.

## 410. Row-value ordering, the keyset predicate (HP, D1155)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let cursor_at: Timestamp = any();
# let cursor_id: Id<Book> = any();
// Book.where("(created_at, id) > (?, ?)", cursor_at, cursor_id).order(:created_at, :id).limit(25)
let page = Book::filter((Book::created_at, Book::id).gt((cursor_at, cursor_id)))
    .order_by(Book::created_at)
    .order_by(Book::id)
    .limit(25)
    .all(db)
    .await?;
# Ok(()) }
```

A tuple of 2-4 columns or expressions compares as a row value. Beside `in_list` and `not_in_list` it has
`gt`, `ge`, `lt` and `le`, each taking one tuple of values typed like the columns (a `Timestamp` and an
`Id<Book>` here, so a cursor of the wrong type does not compile). The comparison is lexicographic, as SQL
defines it: `(day, seq) > (1, 2)` is true for `(2, 1)`, which a column-by-column `AND` would miss. It renders
`(a, b) > (?, ?)` on SQLite (3.15 and later) and `(a, b) > ($1, $2)` on PostgreSQL. Order by the same columns,
in the same direction, so the pages do not overlap; an index over them is what makes any page cheap. A NULL in
either side makes the comparison NULL, so the rows it reaches are left out, as with any SQL comparison.
`tests/d1155_row_compare.rs` runs it on both backends and pins the SQL. The `Keyset` cursor type of the note in
§4 is still planned; this predicate is the part of it that needs the database.

## 237. Portable date parts, SQLite extract (SA, D956)

`extract(DatePart::Month, Loan::due_on)` runs on both dialects. PostgreSQL gets `EXTRACT(MONTH FROM x)`. SQLite has no
`EXTRACT`, so it gets `CAST(strftime('%m', x) AS INTEGER)`; `Year`, `Day`, `Hour`, `Minute`, `Second`, `DayOfWeek`
(`%w`, Sunday 0, as PostgreSQL's `dow`), `DayOfYear` (`%j`) and `Epoch` (`%s`) map the same way, and `Date` is `date(x)`.
The value stays `Option<i64>` (NULL in, NULL out). Earlier text said SQLite rejects `extract`; that was wrong, and it was
the cause of a failure the first workload found ("near FROM: syntax error"). `tests/cw_extract.rs` runs the same
values on both dialects.

Maturity-round notes (a library workload found it; `loco-orm-corpus/apps/clinic`, 16 steps, 0 differences on SQLite and PG, now covers it):
one Loco defect (this one), one Ruby-side artifact (ActiveRecord `upsert_all` stamps `updated_at` from the database clock
unless it is set explicitly), no spec ambiguity. Friction, not bugs: a foreign-key column is a plain `i64` while a
primary key is `Id<Model>`, so `in_query`/`not_in_query` and joins compare against `Model::id.raw()`; and
`Model::find(key, db)` answers `NotFound` as an error, so use `Model::filter(..).first(db)` when absence is expected.

## 300. Relation-chain differential generator (ST, D1402)

`loco-orm/tests/qgen_kpi14b.rs` extends the KPI 14 random-query rounds to relations. A parent
table and a child table (with a nullable column) are seeded; each random tree is a kid predicate
(comparisons, `IS NULL`, flags, `AND`/`OR`/`NOT`). The same tree is compared with a three-valued
Rust oracle for:

```rust,ignore
let guard = db.preventing_writes();
Note::new().body("a").create(&guard).await;                  // Err(Error::ReadOnly)
Note::new().body("b").create(guard.allowing_writes()).await?; // lands
```rust,ignore
Parent::id.in_query(Kid::query().filter(cond).select(Kid::parent_id))
exists(Kid::query().correlate::<Parent>().filter(Kid::parent_id.eq(Parent::id) & cond))
Parent::kids.any(cond)
Kid::query().distinct().select(Kid::a)         // distinct + count / count_distinct
Kid::query().filter(cond).select(Kid::b).all(db) // pluck; .first(db) is pick
Parent::query().with(Parent::kids.order_by(Kid::id)) // preload; .eager_load(Parent::kids)
```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "cs_parents")]
# #[has_many(kids: Kid)]
# pub struct Parent { pub id: Id<Parent> }
# #[model(table = "cs_kids")]
# #[belongs_to(parent: Parent)]
# pub struct Kid { pub id: Id<Kid>, pub parent_id: Id<Parent>, pub a: i32, pub b: i32 }
# async fn run(db: &Db) -> Result<()> {
# use loco_orm::sql::exists;
# let cond: Cond<Kid> = any();
Parent::id.in_query(Kid::query().filter(cond.clone()).select(Kid::parent_id));
exists(Kid::query().correlate::<Parent>().filter(Kid::parent_id.eq(Parent::id) & cond.clone()));
Parent::kids.any(cond.clone());
Kid::query().distinct().select(Kid::a);         // distinct + count / count_distinct
Kid::query().filter(cond).select(Kid::b).all(db).await?; // pluck; .first(db) is pick
Parent::query().with(Parent::kids.order_by(Kid::id)); // preload; .eager_load(Parent::kids)
# Ok(()) }
```


## 481. Pool preconnect and max_age jitter (SR, D1651)

`preconnect` opens `min_connections` while connecting, so the first requests find ready connections
(Rails `preconnect: true`). `max_age_jitter` shortens `max_lifetime` by a random share, so pools
started together do not retire all their connections at once.

```rust,no_run
# use loco_orm::{prelude::*, ConnectOptions, pool_settings::PoolSettings};
# async fn run(url: &str) -> Result<()> {
let settings = PoolSettings::from_pairs(&[
    ("min_connections", Some("3")),
    ("preconnect", Some("true")),
])?;
let db = Db::connect_with(
    settings.apply(ConnectOptions::new(url)).max_age_jitter(0.1),
).await?;
assert!(db.pool_status().size >= 3);
# Ok(())
# }
```

The jitter is drawn once per pool, not per connection. Test: `loco-orm/tests/sr_pool_preconnect.rs`.

## 482. connected_to(role) (SR, D1652)

Rails `connected_to(role: :reading)` as a value: `db.connected_to(Role::Reading)` is an executor
that reads from the replica pool (the primary when none is configured) and refuses writes.
`Role::Writing` is the primary. Neither is `Primary`, so typed writes go through the plain `Db`.

```rust,no_run
# use loco_orm::{prelude::*, Role, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
let reading = db.connected_to(Role::Reading);
let n = Post::query().count(&reading).await?; // answered by the replica
# let _ = n;
# Ok(())
# }
```

Test: `loco-orm/tests/sr_connected_to.rs`.

## 483. Per-role pool sizes (SR, D1653)

The replica pool can be sized separately from the primary:

```rust,no_run
# use loco_orm::{prelude::*, ConnectOptions};
# async fn run(primary: &str, replica: &str) -> Result<()> {
let db = Db::connect_with(
    ConnectOptions::new(primary).max_connections(10)
        .replica_url(replica).replica_max_connections(4),
).await?;
let stat = db.replica_pool_status(); // Some(PoolStatus { size, idle, .. })
# let _ = stat;
# Ok(())
# }
```

Test: `loco-orm/tests/sr_role_pool_size.rs`.
## 350. Composite `through`: `dependent = nullify` and a singular `set` (AR, D1314)

§133 builds the join row of a `has_many … through` over composite links. Two writers named one column of a link and
were `Error::Unsupported` for a link of several; both now use every component:

- `dependent = nullify` sets every column of the link to the target NULL (`SET tag_shop = NULL, tag_code = NULL`).
  A column the link to the owner also names (a sharded join row's `blog_id`) is left alone, so the row stays the
  owner's. `delete`, `replace` and `clear` take this path.
- `set` on a `has_one … through` updates the one join row by all the columns of the link to the target, again leaving
  a column both links name at the owner's value (the owner's value wins, as it does on insert); with no join row it
  inserts one. `clear` destroys it.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table = "memos", key = (blog_id, id))]
#[has_many(memo_tags: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_many(tags: Tag, through = memo_tags, source = tag, dependent = nullify)]
#[has_one(first_link: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_one(main_tag: Tag, through = first_link, source = tag)]
pub struct Memo { pub blog_id: i32, #[column(default)] pub id: i64, pub title: String }

#[model(table = "memo_tags")]
#[belongs_to(tag: Tag, foreign_key = (tag_shop, tag_code))]
pub struct MemoTag {
    pub id: Id<MemoTag>,
    pub blog_id: i32,
    pub memo_id: i64,
    pub tag_shop: Option<i32>,
    pub tag_code: Option<i64>,
}

#[model(table = "memo_tag_names", key = (shop_id, code))]
pub struct Tag { pub shop_id: i32, pub code: i64, pub name: String }

# async fn run(db: &Db, memo: Memo, a: Tag, b: Tag) -> Result<()> {
memo.assoc(Memo::tags).push(&a, db).await?;
memo.assoc(Memo::tags).delete(&a, db).await?;   // UPDATE memo_tags SET tag_shop = ?, tag_code = ? (both NULL)
memo.assoc(Memo::main_tag).set(&a, db).await?;  // INSERT: blog_id, memo_id, tag_shop, tag_code
memo.assoc(Memo::main_tag).set(&b, db).await?;  // UPDATE of that row: tag_shop, tag_code
memo.assoc(Memo::main_tag).clear(db).await?;    // DELETE of the join row
# Ok(()) }
```

`tests/ck_through_more.rs` runs this page's behaviour and statements on SQLite and Postgres.
## SQLite connection settings (RF, D970)

`ConnectOptions` carries the SQLite settings Rails' `database.yml` has: `shared_cache`, `read_only`,
`journal_mode`, `synchronous`, `pragma`, `lock_timeout` (SQLite `busy_timeout`) and `strict_strings`
(sections 183 to 185 above). The pool always uses UTF-8. `Isolation::ReadUncommitted` runs only on a
shared-cache pool; each is `Error::Unsupported` on PostgreSQL.


## Reflection round trip (RF, D978)

A schema dump is a program: load it into an empty database and dumping again gives the same dump. `tests/rf_reflect_roundtrip.rs`
builds `rf_all_types`, one column of every type a dialect has, reads it with `db.dump_schema(&DumpOptions::new().only(&["rf_all_types"]))`,
checks `dump.render()` is the committed `tests/rf_reflect_roundtrip/schema_<dialect>.rs`, then runs that file's `schema` as a
migration on a second database and compares the two `SchemaDump`s and their text. `xml`, `tsvector`, `oid` and `citext` columns now
dump as `t.xml(..)`, `t.tsvector(..)`, `t.oid(..)` and `t.citext(..)` instead of a raw `ALTER TABLE`. `BLESS_RF_DUMP=1` rewrites the
committed files.

## 320. Listings: ranges, exclusion constraints, geometry and saved searches (CO, D1600-D1602)

The `listings` corpus app (`loco-orm-corpus/apps/listings`) is the worked example. A booking window is a
`PgRange<Timestamp>` (`tstzrange`); the "no two bookings of a listing overlap" rule is an exclusion constraint,
added after the table with `s.add_exclusion_constraint("availabilities", "listing_id WITH =, period WITH &&").using("gist")`
(needs `s.enable_extension("btree_gist")`; `create_table` has no `exclusion_constraint`). A clash is
`Error::ExclusionViolation` (label `exclusion_violation`); a range that only touches the next one is accepted.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table = "availabilities")]
# pub struct Availability { pub id: Id<Availability>, pub period: Option<PgRange<Timestamp>> }
# async fn run(db: &Db) -> Result<()> {
# let from: Timestamp = any();
# let to: Timestamp = any();
# let at: Timestamp = any();
# let a: Timestamp = any();
# let b: Timestamp = any();
Availability::filter(Availability::period.overlaps(PgRange::from(from..to)));   // &&
Availability::filter(Availability::period.contains_value(at));                  // @>  a point in time
Availability::filter(Availability::period.adjacent_to(PgRange::from(a..b)));    // -|-
# Ok(()) }
```

Geometry: a `point` column is searched by a viewport with `Listing::loc.lies_in(Box2D { upper_right, lower_left })`
(`point <@ box`, new in D1600), a `box` column with `area.contains_point(p)` and `area.overlaps(b)`, and nearest-first is
`order_by(loc.distance(Point::new(x, y)))` (`<->`). Prices are plain `i64` cents; price drops are
`lag(price_cents).over(Window::new().partition_by(listing_id).order_by(changed_at))`.

A saved search is a `Json<serde_json::Value>` column (jsonb on PostgreSQL). `criteria.text_at(&["city"])` and
`number_at(&["max_price"])` work on both dialects; `criteria.contains(Json(doc))` (`@>`) is PostgreSQL only and
`Error::Unsupported` on SQLite. The range, exclusion and geometry steps are PostgreSQL only: SQLite has no such types.

## 432. `quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard (IN, D778)

`loco_orm::raw::quoting` is Rails' adapter `Quoting`: `quote(&Bind, dialect)` writes a value as a SQL literal
(`'NaN'`, `'Infinity'` and `'-Infinity'` for non-finite floats; a bare decimal; a time of day pinned to
`'2000-01-01 12:30:00.999999'`; a boolean as `1`/`0` on SQLite and `TRUE`/`FALSE` on PostgreSQL),
`quote_string` doubles `'`, `quote_column_name` / `quote_table_name` quote identifiers, `quote_rational(3, 4)`
is `3/4`, and `type_cast` hands SQLite a boolean as `1`/`0` and a decimal as its float.
`quote_integer(n, dialect, raise_wider_than_64bit)` raises `ValueOutOfRange` for a PostgreSQL integer beyond
64 bits unless the switch is false.

```rust,ignore
use loco_orm::raw::quoting::{quote, quote_integer};
assert_eq!(quote(&Bind::F64(f64::NAN), Dialect::Postgres)?, "'NaN'");
assert!(quote_integer(i128::from(i64::MAX) + 1, Dialect::Postgres, true).is_err());
```

## 425. Range columns read and write as Rails' do (EA, D709)

`Option<PgRange<T>>` over `int4range`/`int8range`/`numrange`/`daterange`/`tsrange`/`tstzrange` (`i32`, `i64`,
`Decimal`, `NaiveDate`, `NaiveDateTime`, `DateTime<Utc>`) round-trips closed, half-open, endless, beginless and
empty ranges, with microseconds and BC years. PostgreSQL canonicalises discrete ranges: `1..=10` reads back as
`1..11`. An empty range is `Some(PgRange::empty())` (Rails reads `nil`), and `3..3` is written as it. Filter with
`Model::col.eq(range)` and `in_list([range])`, and assign with `change().col(range).update_all(..)`.
`tests/ea_pg_range.rs` runs this.

## 426. `#[cte]`: a common table as a type (EA, D710)

A window-ranked or recursive select is easier to read when its result has a name. `#[cte]` declares
that name: the struct's fields are the select's columns, in order, and the struct is a read-only model
you can filter, join and order like any other.

```rust,ignore
#[cte]
pub struct Ranked { pub post_id: Id<Post>, pub author: i64, pub rank: i64 }

let top: Vec<Ranked> = Ranked::from(Post::query().select((
        Post::id,
        Post::author,
        row_number().over(Window::new().partition_by(Post::author).order_by(Post::views.desc())),
    )))
    .filter(Ranked::rank.eq(1))
    .all(&db)
    .await?;
```

`Ranked::recursive(base, step)` is the `WITH RECURSIVE` form (`step` receives the table so far). The
common table is called `ranked`; `#[cte(name = "top_posts")]` renames it. A select whose columns do not
match the fields' types, in order, does not compile.

## 427. A counter cache over a composite foreign key (EA, D711)

`counter_cache = column` on a `belongs_to` whose `foreign_key = (a, b)` is composite is kept by the
writes: `create` adds one to the owner both columns name, changing either column moves the count from
the old owner to the new, and `delete` subtracts one.

```rust,ignore
#[belongs_to(order: CcOrder, foreign_key = (shop_id, order_id), counter_cache = cc_lines_count)]
pub struct CcLine { /* id, shop_id, order_id, .. */ }
```


## 321. Full-text extras: tsquery columns and operators (CO, D1603)

The typed full-text API (`to_tsvector`, the `*_tsquery` builders, `@@`, `ts_rank`, `setweight`) is
PY's, in §400. This section adds what it lacks: a `tsquery` column (`t.tsquery`) that reads back
in the server's text form (binary decode), `TsQueryOps` (`and` as `&&`, `or` as `||`, `negate` as
`!!`, `contains` as `@>`) and `TsvectorMore` (`strip`, `lexeme_count`). PostgreSQL only; SQLite
returns `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{to_tsquery, TsQuery, Tsvector};
# #[model(table = "articles")]
# pub struct Article { pub id: Id<Article>, pub doc: Option<Tsvector>, pub saved: Option<TsQuery> }
# async fn run(db: &Db) -> Result<()> {
Article::query().filter(Article::doc.matches(Article::saved.and(to_tsquery("english", "cat"))));
# Ok(()) }
```

## 322. Network addresses: `inet`, `cidr`, `macaddr` (CO, D1604)

`Inet`, `Cidr` and `MacAddr` read, write and migrate as typed values (`t.inet`, `t.cidr`,
`t.macaddr`). The predicates and functions are PostgreSQL only; SQLite returns `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Cidr, Inet, MacAddr};
# fn cidr(s: &str) -> Cidr { s.parse().unwrap() }
# #[model(table = "hosts")]
# pub struct Host { pub id: Id<Host>, pub ip: Option<Inet>, pub net: Option<Cidr>, pub mac: Option<MacAddr> }
# async fn run(db: &Db) -> Result<()> {
# let next: Inet = any();
# let vendor_prefix: MacAddr = any();
Host::query().filter(Host::ip.within(cidr("10.0.0.0/8")));        // <<=  (a cidr works on an inet column)
Host::query().filter(Host::net.strictly_within(cidr("10.0.0.0/8"))); // <<
Host::query().filter(Host::ip.family().eq(6i32));
Host::query().select((Host::ip.network(), Host::ip.broadcast(), Host::ip.set_masklen(24i32)));
Host::query().filter(Host::ip.plus(1i64).eq(next));               // address arithmetic
Host::query().filter(Host::mac.trunc().eq(vendor_prefix));        // macaddr
# Ok(()) }
```

Integer arguments are typed, so write `1i64` and `24i32`.

## 323. Interval arithmetic (CO, D1605)

`PgInterval` keeps months, days and microseconds apart (§ earlier). Arithmetic and functions are
PostgreSQL only; SQLite returns `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{IntervalOps, PgInterval, TimestampShift};
# #[model(table = "spans")]
# pub struct Span { pub id: Id<Span>, pub len: Option<PgInterval>, pub at: Option<Timestamp> }
# async fn run(db: &Db) -> Result<()> {
Span::query().select((Span::len.plus(PgInterval::days(2)), Span::len.times(2.0f64)));
Span::query().filter(Span::len.justify().gt(PgInterval::days(30)));
Span::query().select((Span::len.epoch_seconds(),));          // f64
Span::query().select((Span::at.shifted_by(PgInterval::months(1)),)); // timestamptz + interval
# Ok(()) }
```

## 324. Money arithmetic (CO, D1607)

`Money` columns get `MoneyOps` (PostgreSQL only; SQLite returns `Unsupported`). Comparison,
ordering and `SUM` work as for any column.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Money;
# #[model(table = "prices")]
# pub struct Price { pub id: Id<Price>, pub cost: Option<Money> }
# async fn run(db: &Db) -> Result<()> {
Price::query().select((Price::cost.plus(Money("1.00".parse().unwrap())), Price::cost.times(1.5f64)));
Price::query().select((Price::cost.ratio(Money("2.50".parse().unwrap())),));   // money / money -> f64
Price::query().select((Price::cost.cash_words(),));                 // "Two dollars and ..."
# Ok(()) }
```

## 325. Bit-string operators (CO, D1608)

`BitString` columns (`bit(n)`, `bit varying(n)`) get `BitOps` (PostgreSQL only; SQLite returns
`Unsupported`). `bit_and`, `bit_or` and `bit_xor` need operands of equal length, as PostgreSQL does.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::BitString;
# #[model(table = "flags")]
# pub struct Flag { pub id: Id<Flag>, pub mask: Option<BitString> }
# async fn run(db: &Db) -> Result<()> {
# let zero: BitString = any();
Flag::query().filter(Flag::mask.bit_and(BitString::parse("0011").unwrap()).ne(zero));
Flag::query().filter(Flag::mask.get_bit(2i32).eq(1i32));
Flag::query().select((Flag::mask.shift_left(1i32), Flag::mask.bit_count(), Flag::mask.bit_length()));
# Ok(()) }
```

## 326. Geometry functions and relations (CO, D1609)

Shapes beyond `point`/`box` (`lseg`, `path`, `polygon`, `circle`, `line`) keep their typed values
and DDL; the functions exist only on the shapes PostgreSQL defines them for, so `radius()` on a
`polygon` does not compile. PostgreSQL only; SQLite returns `Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Circle, LSeg, Line, Path};
# #[model(table = "shapes")]
# pub struct Shape {
#     pub id: Id<Shape>,
#     pub seg: Option<LSeg>,
#     pub trail: Option<Path>,
#     pub disc: Option<Circle>,
#     pub axis: Option<Line>,
# }
# async fn run(db: &Db) -> Result<()> {
# let other_seg: LSeg = any();
Shape::query().select((Shape::disc.area(), Shape::disc.center(), Shape::seg.shape_length()));
Shape::query().filter(Shape::trail.is_open()).filter(Shape::seg.intersects(other_seg));
Shape::query().filter(Shape::axis.parallel(Line { a: 1.0, b: 0.0, c: 0.0 }));
# Ok(()) }
```

## 327. xml queries (CO, D1610)

`Xml` columns get XPath predicates and extraction (PostgreSQL only; SQLite returns `Unsupported`).
`xml[]` now reads and writes as `Vec<Xml>`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Xml;
# #[model(table = "docs")]
# pub struct Doc { pub id: Id<Doc>, pub body: Option<Xml>, pub raw: Option<String> }
# async fn run(db: &Db) -> Result<()> {
Doc::query().filter(Doc::body.xpath_exists("/a/b"));
Doc::query().select((Doc::body.xpath("/a/b"),));        // Vec<Xml>, one per node
Doc::query().filter(Doc::raw.is_well_formed_xml());     // on a text column
# Ok(()) }
```

## 328. Multiranges (CO, D1612)

`PgMultirange<T>` models `int4multirange`, `int8multirange`, `nummultirange`, `datemultirange`,
`tsmultirange` and `tstzmultirange` columns (migration DSL `t.int4multirange("hours")` and so on).
The server normalises on write: members are sorted, overlapping and adjacent ones merge, empty ones
drop. sqlx cannot describe a multirange type, so loco-orm binds one as text under a cast and reads
one as an array of ranges; this is invisible in the typed API, but a hand-written `raw::query` that
selects a bare multirange column still fails, so use the typed form. PostgreSQL only; SQLite returns
`Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{PgMultirange, PgRange};
# use std::ops::Not;
# #[model(table = "shifts")]
# pub struct Shift { pub id: Id<Shift>, pub name: String, pub hours: Option<PgMultirange<i32>> }
# async fn run(db: &Db) -> Result<()> {
# let other: PgMultirange<i32> = any();
# let a: PgMultirange<i32> = any();
# let b: PgMultirange<i32> = any();
let hours: PgMultirange<i32> = [1..3, 2..5, 10..12].into_iter().collect();   // reads back 1..5, 10..12
Shift::new().name("a").hours(hours).create(db).await?;
Shift::query().filter(Shift::hours.contains_value(11));
Shift::query().filter(Shift::hours.overlaps(other)).filter(Shift::hours.is_empty().not());
Shift::query().select((Shift::hours.union(a), Shift::hours.intersection(b), Shift::hours.range_count()));
# Ok(()) }
```

## 231. Ordering groups, and the model-level shortcuts

A grouped query orders its groups by a grouped column or by an aggregate, with the same
`order_by` a plain query has (Rails `group(..).order(Arel.sql("COUNT(*) DESC"))`). It comes
before or after `having`, and its terms add to the ones already there:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_order_groups(db: &Db) -> Result<()> {
let busiest: Vec<(Id<Customer>, i64)> = Order::query()
    .group_by(Order::customer_id)
    .order_by((count().desc(), Order::customer_id.asc()))
    .select((Order::customer_id, count()))
    .limit(5)
    .all(db)
    .await?;
# let _ = busiest;
# Ok(()) }
```

`join`, `left_join`, `group_by` and the one-number calculations (`sum`, `minimum`, `maximum`,
`average`) are methods of a query, and a model type has the same names as shortcuts for
`Model::query().<name>(..)` (Rails `Order.joins(..)`, `Order.group(..)`, `Order.sum(..)`).
A query narrowed by `filter(..)` is still a query, so everything chains after it:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_scoped(db: &Db) -> Result<()> {
let revenue: Option<Decimal> = Order::sum(Order::total, db).await?;
let shipped: Option<Decimal> = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .sum(Order::total, db)
    .await?;
let per_customer = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .group_by(Order::customer_id)
    .select((Order::customer_id, sum(Order::total)))
    .all(db)
    .await?;
# let _ = (revenue, shipped, per_customer);
# Ok(()) }
```

## 232. Date arithmetic

`Date` is `chrono::NaiveDate`: a calendar day with no time zone. Subtracting two dates gives a
duration whose `num_days()` is the count of days between them, with the end excluded (a stay
from the 1st to the 4th is three nights). Add days with `+ Duration::days(n)` (chrono's
`Duration` is `chrono::TimeDelta`), and bucket by month with `format`, which needs no trait
import:

```rust
# use loco_orm::prelude::*;
# fn main() {
let check_in = Date::from_ymd_opt(2025, 6, 28).unwrap();
let check_out = Date::from_ymd_opt(2025, 7, 3).unwrap();
let nights = (check_out - check_in).num_days();
let month = check_in.format("%Y-%m").to_string();
# assert_eq!((nights, month.as_str()), (5, "2025-06"));
# }
```

Keep date ranges half-open (`check_in <= day AND day < check_out`), so the day one stay ends
and the next begins belongs to one of them. A `Timestamp` is the same with a time of day;
`.date()` takes the day out of it.

## 233. Rounding a `Decimal`

`Decimal::round_dp(n)` rounds half to even (banker's rounding): `2.345` is `2.34`. Rails'
`round(2)` rounds half away from zero, `2.345` is `2.35`. To get Rails' answer, name the
strategy:

```rust
# use loco_orm::prelude::*;
# fn main() {
use rust_decimal::RoundingStrategy::MidpointAwayFromZero;
let amount = Decimal::new(2345, 3); // 2.345
let bankers = amount.round_dp(2);
let rails = amount.round_dp_with_strategy(2, MidpointAwayFromZero);
# assert_eq!((bankers.to_string(), rails.to_string()), ("2.34".into(), "2.35".into()));
# }
```

Round once, at the end: summing rounded values is not the rounded sum. A `decimal(10, 2)`
column stores the value as the database rounds it on write (PostgreSQL rounds half away from
zero), so round in Rust first when the stored number must match what was shown.

## 234. Joining back to the table you started from

`Author.joins(books: :author)` and `Employee.joins(:manager)` read a table twice. Rails names
the second read for you; so does `join`: it is read under an alias (`<table>_1`), so the statement
is valid and the join still narrows the rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::Dialect;
# fn main() -> Result<()> {
let sql = Employee::join(Employee::manager).to_sql(Dialect::Sqlite)?;
# assert!(sql.contains(r#"INNER JOIN "employees" AS "employees_1""#), "{sql}");
let back = Author::join(Author::books).join(Book::author).to_sql(Dialect::Sqlite)?;
# assert!(back.contains(r#"AS "authors_1""#), "{back}");
# Ok(())
# }
```

Typed columns name the table the query started from, so a condition on `Employee::name` reads the
employee, not the manager. To filter on the aliased read, join it under an alias you choose with
`join_alias` (§5.1).

## 420. `unscope(:group)` on a grouped query, and a relation scope that groups (EA, D704)

`unscope(Clause::Group)` takes the grouping off, as Rails' `unscope(:group)`; on a `Grouped` query it
keeps the grouping and works on the rest, so `unscope(Clause::Having)` drops the `HAVING` only.
`unscope_group()` (§95) still turns a grouped query back into plain rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::{Clause, Dialect};
# fn main() -> Result<()> {
let plain = Supplier::query().group_by(Supplier::name).unscope(Clause::Group).records().to_sql(Dialect::Sqlite)?;
# assert!(!plain.contains("GROUP BY"), "{plain}");
# Ok(())
# }
```

A relation scope may group: end it with `records()`, as Rails' `-> { group(:id).having("..") }`.
`related` and a preload write the `GROUP BY` and `HAVING`; a `join`, `with` or `exists` refuses such a
scope, because a join cannot hold a grouped read.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "ea_g_nests")]
# #[has_many(big_birds: Bird, foreign_key = nest_id, scope = |q| q.group_by(Bird::id).having(Bird::weight.gt(1)).records())]
# pub struct Nest { pub id: Id<Nest>, pub name: String }
# #[model(table = "ea_g_birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub weight: i64 }
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
// #[has_many(big_birds: Bird, foreign_key = nest_id,
//            scope = |q| q.group_by(Bird::id).having(Bird::weight.gt(1)).records())]
let heavy = nest.related(Nest::big_birds).all(db).await?;
# Ok(()) }
```

`tests/ea_scope_group.rs` and `tests/sc_features.rs` run this on SQLite and, with `ORM_PG_URL`, PostgreSQL.

## 421. A scoped link read twice by a `through` chain (EA, D705)

`related` of a `has_many … through` that reads a scoped table twice (Rails'
`test_has_many_through_with_scope_should_respect_table_alias`) writes the scope on both reads: the
earlier read is the alias `<table>_1` and its scope names the alias. `tests/ea_through_alias.rs` runs
`users[0].family_members` on SQLite and PostgreSQL.

## 422. `hstore` columns: stores, arrays and store accessors (EA, D706)

An `hstore` column is a typed `Hstore` (a map of text keys to optional text), an `hstore[]` column an
`HstoreArray`. A migration declares them with `t.hstore("tags")` / `t.hstore_array("payload")` after
`s.enable_extension("hstore")`. A column default is `.default_sql("''")` or a text store such as
`'"users"=>"read"'`. A store is compared by its entries, so the same keys in another order is not a change.

Rails' `store_accessor :settings, :language` over an `hstore` is a typed key projection, `Key::hstore`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Key;
# use loco_orm::pg::Hstore;
# #[model(table = "hs_rows")]
# pub struct Row { pub id: Id<Row>, pub settings: Option<Hstore> }
# async fn run(db: &Db) -> Result<()> {
# let row: Row = any();
# let doc: Hstore = any();
const LANGUAGE: Key<Row, Hstore, Option<String>> =
    Key::hstore(Row::settings, |h| h.get("language").map(str::to_owned));
let change = row.change().settings(doc);
change.will_save_change_to_key(LANGUAGE);        // Rails will_save_change_to_language?
change.attribute_change_key(LANGUAGE);           // Rails language_change
# Ok(()) }
```

`tests/ea_pg_hstore.rs` runs the 40 ported `hstore_test.rb` rows on PostgreSQL (and the SQLite refusal);
no oracle trace is recorded for hstore, so they are native tests like `py_pg_xml` (D669).

## 423. Geometric columns read as Rails reads them (EA, D707)

`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon` and `Circle` parse every text form Rails accepts
(`"(1, 2)"`, `"2.0, 3, 5.5, 7.0"`, `"<(5.3, 10.4), 2>"`, `"{2, 3, 5.5}"`) with `str::parse`, and
`Point::from([x, y])` is the array form. A blank string is no value (`parse_blank_as_none`). PostgreSQL
stores its own canonical text: a box is reordered to its upper-right corner first, a line given by two
points becomes `{a,b,c}`. A column default is `.default_sql("'(12.2,13.3)'")` and the schema dump keeps
the type and the default. `tests/ea_pg_geometric.rs` runs this on PostgreSQL.
## SQLite connection settings (RF, D970)

## §311 Encryption rows, protected mode and custom codecs

Every Rails encryption test has a same-named test under `tests/enc_rows_*.rs`. Protected mode
refuses writes to encrypted columns:

```rust,ignore
protecting_encrypted_data(|| async {
    // setting an encrypted column here fails with a validation error
    Post::query().filter(Post::id.eq(1)).update(Post::secret.set("x")).await
}).await;
```

A schema dump is a program: load it into an empty database and dumping again gives the same dump. `tests/rf_reflect_roundtrip.rs`
builds `rf_all_types`, one column of every type a dialect has, reads it with `db.dump_schema(&DumpOptions::new().only(&["rf_all_types"]))`,
checks `dump.render()` is the committed `tests/rf_reflect_roundtrip/schema_<dialect>.rs`, then runs that file's `schema` as a
migration on a second database and compares the two `SchemaDump`s and their text. `xml`, `tsvector`, `oid` and `citext` columns now
dump as `t.xml(..)`, `t.tsvector(..)`, `t.oid(..)` and `t.citext(..)` instead of a raw `ALTER TABLE`. `BLESS_RF_DUMP=1` rewrites the
committed files.
## 236. A JSON array column, `Vec<Json<T>>` (IN, D774)

Rails' `t.json :objects, array: true` is a `json[]` (or `jsonb[]`) column. Here it is `Vec<Json<T>>`
(`Option<..>` when it may be NULL), the same way `Vec<String>` is a `text[]`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use serde_json::json;
# #[model(table = "events")]
# pub struct Event {
#     pub id: Id<Event>,
#     pub objects: Option<Vec<Json<serde_json::Value>>>,
# }
# async fn run(db: &Db) -> Result<()> {
Event::new().objects(Some(vec![Json(json!({"foo": "bar"}))])).create(db).await?;
# Ok(()) }
```

Both `json[]` and `jsonb[]` columns read and take it (PostgreSQL casts the bound `jsonb[]` on assignment).
SQLite has no arrays: reading or binding one is `Unsupported`.
Surrogate ids are left out of the digest (a Postgres sequence skips on `DO NOTHING`, SQLite's
does not); rows are keyed by the unique `code`. `.target_where(..)` needs a partial unique index
and raises `Configuration` otherwise, which both dialects do alike.
Run: `QGEN_SEED=<n> QGEN_OPS=1500 cargo test -p loco-orm --test qgen_kpi14c -- --test-threads=1`.

## 302. Schema-migration differential generator (ST, D1404)

`tests/qgen_kpi14d.rs` generates random migration sequences and applies each step to SQLite and
PostgreSQL (`ORM_PG_URL`) with rows seeded in between (inserts that violate FK / CHECK /
NOT NULL must fail on both). Steps: create / drop / rename table; add / remove / rename column;
`change_column` int -> string with a default; `change_null`; `change_default`; add / remove index
(unique, partial); add / remove foreign key (`on_delete`); add / remove check. After every step
the reflected schema (tables, columns, indexes, FKs, checks; the primary key's integer width is
normalised, SQLite's rowid alias vs PostgreSQL `bigint`) must be equal across dialects, the data
must equal a model kept by the test, then `down(1)` must give back the previous schema and data
(minus what the step destroyed) and `up()` the new ones again.

```rust,ignore
Migrations::new().add(7, "s7", Step::AddCheck(table, "gk3", "c1", "c1 >= 0"))
// down(1) -> schema and rows as before; up() -> as after
```

Rollback of `remove_column` on a NOT NULL column without a default cannot restore rows (Rails fails
the same way), so the generator only removes such a column from an empty table.
Run: `QGEN_SEED=<n> QGEN_STEPS=1500 cargo test -p loco-orm --test qgen_kpi14d -- --test-threads=1`.

## 303. Data steps in migrations: `run` and `run_with_down` (ST, D1407)

Rails does a data migration with `execute` or `reversible { |dir| dir.up { Model.update_all(..) } }`.
`Schema::run` is the typed form: a Rust closure that gets the migration's own `Connection`, so models,
`raw` and the query builder all work, and it runs **inside the migration's transaction** (on a
non-transactional migration it counts as one operation of the dirty-state progress, §10.4). If it
fails, the whole migration rolls back, schema changes included.

```rust,ignore
impl Change for Backfill {
    fn change(&self, s: &mut Schema) {
        s.add_column("posts", "slug", |c| { c.string().null(); });
        s.run_with_down(
            |db| Box::pin(async move {
                for p in Post::all(db).await? { p.set_slug_from_title(db).await?; }
                Ok(())
            }),
            |db| Box::pin(async move { raw::execute("UPDATE posts SET slug = NULL").run(db).await?; Ok(()) }),
        );
    }
}
```

`run(up)` has no down: going down (or `revert_migration`) fails with `Error::Irreversible` **before any
statement runs**, as `execute` does; wrap it in `up_only(|s| s.run(..))` for a backfill that needs no undo.
`run_with_down(up, down)` is reversible and swaps when reverted. Closures return a boxed `Send` future
(`Box::pin(async move { .. })`) because the migration is stored type-erased; `plan()` prints
`-- run <closure type>` where a step runs. A data step is opaque to the schema catalog: do DDL with
`execute`/the schema methods, not inside `run`.

## 430. Raw statements: an empty read keeps its columns, `exec_query`, `insert` (IN, D776)

`raw::exec_query(sql)` is Rails' `exec_query`: a read returns a `ResultSet` whose `column_names()`
are right even with no rows (the columns of an empty `SELECT` are probed, on SQLite and PostgreSQL);
a write returns an empty set with `affected_rows`; a statement with `RETURNING` returns its rows.
`raw::insert(sql)` returns the new id: `.returning("id")` appends `RETURNING "id"`,
`.read_back(table, "id")` is `insert_returning: false` (the connection's counter is read after the
insert, so use one pinned connection), and `.id_value(n)` passes a caller-chosen id through.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let rs = raw::exec_query("SELECT id, title FROM posts WHERE 1 = 0").run(db).await?;
assert_eq!(rs.columns(), ["id", "title"]);
let id = raw::insert("INSERT INTO posts (title) VALUES ('a')").returning("id").run(db).await?;
# Ok(()) }
```

## 431. Lenient `UuidAttr` and `ArrayAttr<T>` casts (IN, D777)

`Attr<UuidAttr>::cast(text)` is PostgreSQL's uuid cast: braces, a hyphen after any group of four
digits, any case and no hyphens all give the same `Uuid`; a blank or invalid string is `None`.
`Attr<ArrayAttr<T>>::cast("{1,2,3}")` reads an array literal and casts each element by `T`
(`""` and a non-literal give `[]`; `NULL` elements are left out). `parse_uuid_lenient` and
`parse_pg_array_literal` are the underlying parsers.

## 320. Listings: ranges, exclusion constraints, geometry and saved searches (CO, D1600-D1602)

The `listings` corpus app (`loco-orm-corpus/apps/listings`) is the worked example. A booking window is a
`PgRange<Timestamp>` (`tstzrange`); the "no two bookings of a listing overlap" rule is an exclusion constraint,
added after the table with `s.add_exclusion_constraint("availabilities", "listing_id WITH =, period WITH &&").using("gist")`
(needs `s.enable_extension("btree_gist")`; `create_table` has no `exclusion_constraint`). A clash is
`Error::ExclusionViolation` (label `exclusion_violation`); a range that only touches the next one is accepted.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{PgRange, RangeOps};
# #[model(table = "qc_availabilities")]
# pub struct Availability { pub id: Id<Availability>, pub period: PgRange<i32> }
# async fn run(db: &Db) -> Result<()> {
# let from: i32 = any();
# let to: i32 = any();
# let at: i32 = any();
# let a: i32 = any();
# let b: i32 = any();
let _ = Availability::filter(Availability::period.overlaps(PgRange::from(from..to)));   // &&
let _ = Availability::filter(Availability::period.contains_value(at));                  // @>  a point in time
let _ = Availability::filter(Availability::period.adjacent_to(PgRange::from(a..b)));    // -|-
# Ok(()) }
```

Geometry: a `point` column is searched by a viewport with `Listing::loc.lies_in(Box2D { upper_right, lower_left })`
(`point <@ box`, new in D1600), a `box` column with `area.contains_point(p)` and `area.overlaps(b)`, and nearest-first is
`order_by(loc.distance(Point::new(x, y)))` (`<->`). Prices are plain `i64` cents; price drops are
`lag(price_cents).over(Window::new().partition_by(listing_id).order_by(changed_at))`.

A saved search is a `Json<serde_json::Value>` column (jsonb on PostgreSQL). `criteria.text_at(&["city"])` and
`number_at(&["max_price"])` work on both dialects; `criteria.contains(Json(doc))` (`@>`) is PostgreSQL only and
`Error::Unsupported` on SQLite. The range, exclusion and geometry steps are PostgreSQL only: SQLite has no such types.

## 432. `quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard (IN, D778)

`loco_orm::raw::quoting` is Rails' adapter `Quoting`: `quote(&Bind, dialect)` writes a value as a SQL literal
(`'NaN'`, `'Infinity'` and `'-Infinity'` for non-finite floats; a bare decimal; a time of day pinned to
`'2000-01-01 12:30:00.999999'`; a boolean as `1`/`0` on SQLite and `TRUE`/`FALSE` on PostgreSQL),
`quote_string` doubles `'`, `quote_column_name` / `quote_table_name` quote identifiers, `quote_rational(3, 4)`
is `3/4`, and `type_cast` hands SQLite a boolean as `1`/`0` and a decimal as its float.
`quote_integer(n, dialect, raise_wider_than_64bit)` raises `ValueOutOfRange` for a PostgreSQL integer beyond
64 bits unless the switch is false.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::types::Bind;
# use loco_orm::error::Dialect;
# async fn run(db: &Db) -> Result<()> {
use loco_orm::raw::quoting::{quote, quote_integer};
assert_eq!(quote(&Bind::F64(f64::NAN), Dialect::Postgres)?, "'NaN'");
assert!(quote_integer(i128::from(i64::MAX) + 1, Dialect::Postgres, true).is_err());
# Ok(()) }
```

## 433. Timestamp, datetime and decimal arrays (D779)

PostgreSQL array columns now accept `Vec<NaiveDateTime>` (`timestamp[]`), `Vec<Timestamp>`
(`timestamptz[]`) and `Vec<Decimal>` (`numeric[]`), alongside the existing element types. They
bind, read back, render as array literals and load from YAML fixtures. SQLite has no arrays and
answers `Error::Unsupported`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "prices")]
# pub struct Price {
#     pub id: Id<Price>,
#     pub at: Vec<NaiveDateTime>,
#     pub amounts: Vec<Decimal>,
# }
# async fn run(db: &Db) -> Result<()> {

# Ok(()) }
```
## 231. Names added by other units, as the guide now states them (HP, D1154)

**Encryption** (`loco_orm::crypto`, `loco_orm::encryption`). `Cipher` is AES-256-GCM, whose `iv_length()`
is its nonce size. A `Compressor` turns a payload into bytes with `deflate` and back with `inflate`;
`Zlib` is the default. `Digest` names the hash of a key derivation, `Key::derive_from(password, salt)`
derives a `Key`, and a `KeyGenerator` makes keys: `random_key(len)` bytes, `random_hex_key(len)` as hex,
`derive_key_from(password, len)` from a password. A `ContentEncryptor` encrypts with `encrypt_message`
and reads with `decrypt_message`; `NullEncryptor` passes data through, `EncryptingOnly` encrypts and
returns data to decrypt as it is, and `ReadOnlyNull` returns data as it is and refuses to encrypt. A
`TextEncryptor` is what `encrypts` calls, with `is_encrypted(stored)`. A `Message` takes headers with
`add_header` and `add_headers`; `Header` is one header value, and `Properties` reads them back (`iv`,
`auth_tag`, `encrypted_data_key`, `encrypted_data_key_id`, `compressed`) and merges with `add_all`.
`EncryptionError` is the error and `Res<T>` the result of the module. In `loco_orm::encryption`, an
`Encryptor` is a built key set, a `Scheme` says which keys a column uses (`Scheme::encryptor` builds
its `Encryptor`), `OneOrMany` is one key or several, `Previous` is a scheme data may still be stored
under, `Encrypted::is_encrypted` and `Encrypted::decrypt_text` read a stored value, and
`Encryptor::supports_unencrypted` says whether plain stored values are accepted. `EncryptedColumn`
describes how a column is encrypted (deterministic, downcased).

**Connections and queries.** `ConnectOptions::schema_search_path(&["a", "b"])` sets `search_path` on
every new connection, `Db::prepared_statements_enabled()` reads whether the pool prepares statements,
`Connection::advisory_lock(key)` and `release_advisory_lock(key)` take and release a session advisory
lock (PostgreSQL). `avg_interval(expr)` averages an interval column. `Query::with_owner(Inverse::rel,
&owner)` hands the rows the record they were read through, so the inverse needs no statement.
`IntoBind` is what `raw::query(..).bind(..)` accepts: any `SqlType`, and `&str` as text.
`Fixtures::with_template(hook)` expands `<%= expr %>` tags in a fixture file before it is read.

**Migrations.** `t.oid(name)` (`TableBuilder::oid`, `ColumnBuilder::oid`) is a PostgreSQL `oid` column.
Schemas: `schema.create_schema_if_not_exists(name)`, `create_schema_force(name)` (drop then create),
`create_schema_with(name, force, if_not_exists)`, `drop_schema_if_exists(name)` and
`set_schema_search_path(&[..])`. `SchemaReader::schema_names()` lists schemas,
`pk_and_sequence_for(table)` returns a `PkSequence` (the key column and its sequence), and
`set_pk_sequence(table, value)` sets that sequence so the next key is `value + 1`.

## 410. Row-value ordering, the keyset predicate (HP, D1155)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let cursor_at: Timestamp = any();
# let cursor_id: Id<Book> = any();
// Book.where("(created_at, id) > (?, ?)", cursor_at, cursor_id).order(:created_at, :id).limit(25)
let page = Book::filter((Book::created_at, Book::id).gt((cursor_at, cursor_id)))
    .order_by(Book::created_at)
    .order_by(Book::id)
    .limit(25)
    .all(db)
    .await?;
# Ok(()) }
```

A tuple of 2-4 columns or expressions compares as a row value. Beside `in_list` and `not_in_list` it has
`gt`, `ge`, `lt` and `le`, each taking one tuple of values typed like the columns (a `Timestamp` and an
`Id<Book>` here, so a cursor of the wrong type does not compile). The comparison is lexicographic, as SQL
defines it: `(day, seq) > (1, 2)` is true for `(2, 1)`, which a column-by-column `AND` would miss. It renders
`(a, b) > (?, ?)` on SQLite (3.15 and later) and `(a, b) > ($1, $2)` on PostgreSQL. Order by the same columns,
in the same direction, so the pages do not overlap; an index over them is what makes any page cheap. A NULL in
either side makes the comparison NULL, so the rows it reaches are left out, as with any SQL comparison.
`tests/d1155_row_compare.rs` runs it on both backends and pins the SQL. The `Keyset` cursor type of the note in
§4 is still planned; this predicate is the part of it that needs the database.

## 411. Numeric promotion: decimal × integer, and integers of different widths (HP, D1156)

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::{min, sum};
# #[model(table = "kpi_products")]
# #[has_many(stock_levels: StockLevel)]
# pub struct Product { pub id: Id<Product>, pub unit_cost: Decimal, pub reorder_point: i32 }
# #[model(table = "kpi_stock_levels")]
# #[belongs_to(product: Product)]
# pub struct StockLevel { pub id: Id<StockLevel>, pub product_id: Id<Product>, pub on_hand: i32 }
# async fn run(db: &Db) -> Result<()> {
// Product.joins(:stock_levels).sum("products.unit_cost * stock_levels.on_hand")
let worth = Product::query()
    .join(Product::stock_levels)
    .select(sum(Product::unit_cost * StockLevel::on_hand))   // Decimal × i32, no cast
    .first(db)
    .await?;

// StockLevel.group(:product_id).having("SUM(on_hand) < MIN(reorder_point)")
let low = StockLevel::query()
    .join(StockLevel::product)
    .group_by(StockLevel::product_id)
    .having(sum(StockLevel::on_hand).lt(min(Product::reorder_point)))   // i64 sum < i32 column
    .select(StockLevel::product_id)
    .all(db)
    .await?;
# Ok(()) }
```

Rails lets an `integer` column meet a `decimal` one and leaves the promotion to the database. Loco's operators are typed, so
two things used to need `cast::<Decimal, _>(..)` and no longer do:

- **Arithmetic.** `+ - * / %` with a decimal or `f64` on the left accepts an integer (`i16`, `i32`, `i64`) column or
  expression on the right. The result is typed as the decimal or `f64` side, and the SQL is the plain `a * b` Rails writes.
  Write the decimal first: `unit_cost * on_hand` compiles, `on_hand * unit_cost` does not, because an integer-typed result
  would lose the fraction. Use `cast::<Decimal, _>(on_hand) * unit_cost` for that order.
- **Ordering comparisons.** `gt`, `ge`, `lt` and `le` between integer columns or expressions of different widths
  (`sum(..)` is an `i64`, a counter column an `i32`), in either direction. `eq` and `ne` take the same promotion for
  decimals and `f64` (an integer on the right of a decimal), but not for two integer widths: a mixed-width equality
  stays a `cast`, as before.
  The integer-first order, `on_hand * unit_cost`, is guide §412.
- **Ordering comparisons.** `gt`, `ge`, `lt` and `le` between integer columns or expressions of different widths
  (`sum(..)` is an `i64`, a counter column an `i32`), in either direction. `eq` and `ne` across widths are guide §412.

The promotion is lossless and one-way. An integer *expression* is also accepted where a decimal or `f64` one is (a
stored `set(unit_cost, expr)`), and never the reverse: a decimal or `f64` is never assigned to an integer column (D81). Everything else keeps its
strictness: a `String` against an integer still does not compile.
`tests/d1156_promotion.rs` runs the arithmetic and both comparison directions on SQLite and PostgreSQL and pins the SQL.

## 412. The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64` (HP, D1157)

```rust,ignore
// Item.where("qty * price > 30")                      integer first, decimal second
let worth = Item::filter((Item::qty * Item::price).gt(Decimal::from(30))).all(db).await?;
// Item.where("qty = big")                             i32 column against an i64 column
let same = Item::filter(Item::qty.eq(Item::big)).all(db).await?;
// Item.where("price > ratio")                         decimal column against a f64 column
let above = Item::filter(Item::price.gt(Item::ratio)).all(db).await?;
// StockLevel.where.not("on_hand = (SELECT SUM(qty) ...)")   a counter against a ledger sum (i64)
let drift = StockLevel::filter(StockLevel::on_hand.ne(ledger)).all(db).await?;
```

§411 left three `cast`s behind. They are gone, on SQLite and PostgreSQL alike, and the SQL is the bare operator:

- **Integer on the left of a decimal or `f64`.** `qty * price` is a decimal and `qty * ratio` a `f64`, whichever side the
  integer is on. The result type follows one table: equal types stay as they are, an integer meets a decimal as a
  decimal, an integer meets a `f64` as a `f64`, a decimal meets a `f64` as a `f64`. `price * ratio` is therefore a `f64`.
  It nests (`sum(qty * price)` is a decimal sum) and keeps nullability (a nullable side makes the result nullable).
- **`eq` and `ne` take the same widenings as `gt`/`lt`.** An `i32` column equals an `i64` column or an `i64` sum, in
  either direction, and `ne` does the same.
- **Decimal against `f64`.** `gt`, `ge`, `lt`, `le`, `eq` and `ne` between a decimal and a `f64` expression or column,
  either way round, and an integer against a decimal (`qty.gt(price)`).

What still took a `cast` here (two integer widths in arithmetic, a decimal or `f64` literal) is guide §413.
A `String` against a number does not compile.

`tests/d1157_numeric_pairs.rs` runs all of it on SQLite and PostgreSQL and pins the SQL; the `inventory` corpus app's
ledger step is now cast-free.

## 413. Mixed integer widths in arithmetic, decimal and `f64` literals (HP, D1158)

```rust,ignore
// Item.where("qty + big > 10")                  i32 column plus i64 column
let wide = Item::filter((Item::qty + Item::big).gt(10_i64)).all(db).await?;
// Item.where("price > 5.0")                     decimal column against a f64 literal
let priced = Item::filter(Item::price.gt(5.0_f64)).all(db).await?;
// Item.where("ratio < 5.00")                    f64 column against a decimal literal
let low = Item::filter(Item::ratio.lt(Decimal::new(500, 2))).all(db).await?;
```

- **Two integer widths in arithmetic** (`+ - * / %`, either order) give the wider one: `i16` with `i32` is an `i32`, and
  anything with an `i64` is an `i64`. `sum(big * qty)` is therefore an `i64` sum. Integer *literals* still take their
  column's own type, so `qty * 2` infers as before.
- **A decimal or `f64` value** compares with a column of the other numeric type: `price.gt(5.0_f64)`,
  `ratio.ge(Decimal::new(700, 2))`, and likewise `eq`, `ne`, `lt`, `le`. A decimal value also meets an integer column.
  The SQL is the bare operator with one bound parameter, no `CAST`.

`tests/d1158_mixed_widths.rs` runs it on SQLite and PostgreSQL and pins the SQL.


The promotion is lossless and one-way. An integer *expression* is also accepted where a decimal or `f64` one is (a
stored `set(unit_cost, expr)`), and never the reverse: a decimal or `f64` is never assigned to an integer column (D81). Everything else keeps its
strictness: a `String` against an integer, or a decimal against a `f64`, still does not compile.
`tests/d1156_promotion.rs` runs the arithmetic and both comparison directions on SQLite and PostgreSQL and pins the SQL.
## PostgreSQL enum type DDL (SA, D955)

`create_enum`, `drop_enum` and `rename_enum_value` are reversible migration steps, and the type name may carry a schema. `drop_enum_if_exists` does nothing when the type is gone; plain `drop_enum` of a missing type is an error. An empty value list is allowed. On SQLite no enum type exists, so these steps send nothing.

```rust,no_run
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
s.create_enum("color", ["blue", "green"]);
s.create_table("enums", |t| { t.id(); t.enum_native("best_color", "color").default("blue"); });
s.rename_enum_value("color", "blue", "red");          // reverts to "blue"
s.drop_enum_if_exists("color", ["blue", "green"]);    // reverts to create_enum
s.create_enum("other.mood", ["sad", "ok"]);           // schema-qualified; so is the column type
db.schema().enums().await?;                           // [("color", ["blue", "green"])]
db.schema().table_exists("other.moods").await?;       // schema-qualified table names work
# Ok(())
# }
```

`enums()` lists the current schema's types. Rails: `create_enum`, `drop_enum(.., if_exists:)`, `rename_enum_value`, `enum_types`, `table_exists?("schema.table")`.

## Portable date parts, SQLite extract (SA, D956)

`extract(DatePart::Month, Loan::due_on)` runs on both dialects. PostgreSQL gets `EXTRACT(MONTH FROM x)`. SQLite has no
`EXTRACT`, so it gets `CAST(strftime('%m', x) AS INTEGER)`; `Year`, `Day`, `Hour`, `Minute`, `Second`, `DayOfWeek`
(`%w`, Sunday 0, as PostgreSQL's `dow`), `DayOfYear` (`%j`) and `Epoch` (`%s`) map the same way, and `Date` is `date(x)`.
The value stays `Option<i64>` (NULL in, NULL out). Earlier text said SQLite rejects `extract`; that was wrong, and it was
the cause of a failure the first workload found ("near FROM: syntax error"). `tests/cw_extract.rs` runs the same
values on both dialects.

Maturity-round notes (a library workload found it; `loco-orm-corpus/apps/clinic`, 16 steps, 0 differences on SQLite and PG, now covers it):
one Loco defect (this one), one Ruby-side artifact (ActiveRecord `upsert_all` stamps `updated_at` from the database clock
unless it is set explicitly), no spec ambiguity. Friction, not bugs: a foreign-key column is a plain `i64` while a
primary key is `Id<Model>`, so `in_query`/`not_in_query` and joins compare against `Model::id.raw()`; and
`Model::find(key, db)` answers `NotFound` as an error, so use `Model::filter(..).first(db)` when absence is expected.

## 490. Locale switching for validation and error messages (BE, D1039)

Rails reads the locale from `I18n.locale` and swaps it with `I18n.with_locale(:es) { .. }`. Here a
`Locales` holds one `Messages` catalogue per tag, and the locale is either an argument (per call) or a
task-scoped value (per scope). Nothing is process-global.

```rust,no_run
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::error::{ErrorKind, ValidationErrors};
# use loco_orm::messages::Messages;
# async fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
# let errors = ValidationErrors::default();
use loco_orm::locale::{with_locale, Locales};

let locales = Locales::new()
    .locale("en", Messages::new())
    .locale("es", Messages::new().default_message(&ErrorKind::Taken, "ya está en uso"))
    .locale("es-MX", Messages::new().default_message(&ErrorKind::Taken, "ya existe"))
    .fallback("es-MX", "es")        // I18n::Backend::Fallbacks: es-MX asks es for what it lacks
    .default_locale("en");

// Per call: the tag is an argument.
let es = locales.translate_in::<Post>("es", &errors)?;

// Per scope: `with_locale` holds across `.await` and is the task's own (a spawned task sees the default).
let text = with_locale("es", async { locales.translate::<Post>(&errors) }).await?;
# let _ = (es, text);
# Ok(())
# }
```

* `Locales::in_locale(tag)` is the catalogue with its parent chain attached; use it for
  `generate_message`, `full_messages_in` and the rest of `Messages`.
* `Locales::current()` is the innermost `with_locale` tag, else the default. `with_locale_sync` is the
  same for code that does not `.await`; nesting shadows and restores.
* An unregistered tag is `UnknownLocale` (Rails `I18n::InvalidLocale`), never a silent fallback to the
  default. A fallback cycle ends where it closes.

`be_locale` (`tests/be_locale.rs`) runs it against validation errors that come from a real `create` on
SQLite and PostgreSQL.
## 300. Relation-chain differential generator (ST, D1402)

`loco-orm/tests/qgen_kpi14b.rs` extends the KPI 14 random-query rounds to relations. A parent
table and a child table (with a nullable column) are seeded; each random tree is a kid predicate
(comparisons, `IS NULL`, flags, `AND`/`OR`/`NOT`). The same tree is compared with a three-valued
Rust oracle for:

```text
Parent::id.in_query(Kid::query().filter(cond).select(Kid::parent_id))
exists(Kid::query().correlate::<Parent>().filter(Kid::parent_id.eq(Parent::id) & cond))
Parent::kids.any(cond)
Kid::query().distinct().select(Kid::a)         // distinct + count / count_distinct
Kid::query().filter(cond).select(Kid::b).all(db) // pluck; .first(db) is pick
Parent::query().with(Parent::kids.order_by(Kid::id)) // preload; .eager_load(Parent::kids)
```

`NOT IN` over a set holding NULL yields no rows, and `count_distinct` skips NULL; both are
checked. Each tree's digest is compared between SQLite and PostgreSQL (`ORM_PG_URL`).
Run: `QGEN_SEED=<n> QGEN_TREES=1500 cargo test -p loco-orm --test qgen_kpi14b -- --test-threads=1`.

## 301. Bulk-write differential generator (ST, D1403)

`tests/qgen_kpi14c.rs` applies random bulk writes to two identical databases, SQLite and
PostgreSQL (`ORM_PG_URL`), and compares the returned count and a digest of the whole table after
every op. Ops: `update_all` (values, `hits + n`, `NULL`, `IN` subquery, joined `SET`),
`delete_all` (predicate, `IN` subquery, joined), `insert_many` (plain and `on_conflict_ignore`),
`upsert_many` (`update_all_columns`, `update(col)`, `set(col, expr / excluded)`, `.filter(..)`,
`ignore()`), `counters(..).add`, `touch_all` and `in_batches(n).update_all`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::joined;
# #[model(table = "qgc_owners")]
# #[has_many(items: Item)]
# pub struct Owner { pub id: Id<Owner>, pub a: i64 }
# #[model(table = "qgc_items")]
# #[belongs_to(owner: Owner)]
# pub struct Item { pub id: Id<Item>, pub owner_id: Id<Owner>, pub code: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
# let cond: Cond<Item> = any();
# let rows = vec![Item::new().owner_id(Id::<Owner>::new(1i64)).code("a").hits(1i64)];
Item::filter(cond).change().hits(Item::hits + 2).update_all(db).await?;
Item::query().join(Item::owner).filter(Owner::a.lt(3))
    .change().hits(joined::<Item, _>(Owner::a)).update_all(db).await?;
Item::upsert_many(rows).on_conflict(Item::code)
    .set(Item::hits, Item::hits + excluded(Item::hits)).run(db).await?;
# Ok(()) }
```

Surrogate ids are left out of the digest (a Postgres sequence skips on `DO NOTHING`, SQLite's
does not); rows are keyed by the unique `code`. `.target_where(..)` needs a partial unique index
and raises `Configuration` otherwise, which both dialects do alike.
Run: `QGEN_SEED=<n> QGEN_OPS=1500 cargo test -p loco-orm --test qgen_kpi14c -- --test-threads=1`.

## 302. Schema-migration differential generator (ST, D1404)

`tests/qgen_kpi14d.rs` generates random migration sequences and applies each step to SQLite and
PostgreSQL (`ORM_PG_URL`) with rows seeded in between (inserts that violate FK / CHECK /
NOT NULL must fail on both). Steps: create / drop / rename table; add / remove / rename column;
`change_column` int -> string with a default; `change_null`; `change_default`; add / remove index
(unique, partial); add / remove foreign key (`on_delete`); add / remove check. After every step
the reflected schema (tables, columns, indexes, FKs, checks; the primary key's integer width is
normalised, SQLite's rowid alias vs PostgreSQL `bigint`) must be equal across dialects, the data
must equal a model kept by the test, then `down(1)` must give back the previous schema and data
(minus what the step destroyed) and `up()` the new ones again.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::migrate::{Change, Migrations, Schema};
# pub enum Step { AddCheck(&'static str, &'static str, &'static str, &'static str) }
# impl Change for Step {
#     fn change(&self, s: &mut Schema) {
#         match self { Step::AddCheck(t, n, _c, sql) => { s.add_check(t, n, sql); } }
#     }
# }
# async fn run(db: &Db) -> Result<()> {
# let table: &'static str = any();
Migrations::new().add(7, "s7", Step::AddCheck(table, "gk3", "c1", "c1 >= 0"));
// down(1) -> schema and rows as before; up() -> as after
# Ok(()) }
```

Rollback of `remove_column` on a NOT NULL column without a default cannot restore rows (Rails fails
the same way), so the generator only removes such a column from an empty table.
Run: `QGEN_SEED=<n> QGEN_STEPS=1500 cargo test -p loco-orm --test qgen_kpi14d -- --test-threads=1`.
## 330. A row stream over a driver cursor, `stream(db)` (CM, D927)

`Query::stream(db)` is the typed cursor: one statement, rows decoded as they arrive, no `LIMIT` batching
(Rails' `find_each` without the batches). It returns a `RowStream<M>` with `next()` (`Result<Option<M>>`) and
`each(async |row| ..)` (rows seen). Soft-delete scopes, `readonly` narrowing and in-memory overlays apply as for `all`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "stream_notes")]
# pub struct Note { pub id: Id<Note>, pub owner: String, pub qty: i32 }
# async fn run(db: &Db) -> Result<()> {
let mut rows = Note::filter(Note::owner.eq("ann")).order_by(Note::qty).stream(db).await?;
while let Some(note) = rows.next().await? {
    // another statement on `db` is fine while the stream is open
    let again = Note::find(note.id, db).await?;
}
# Ok(()) }
```

- On a `Db` or `Replica` the stream owns one pooled connection until it is drained or dropped; a driver task
  reads ahead at most 16 rows. Dropping the stream half read cancels the task and returns the connection.
- With a pool of one connection, a second pool call while the stream is open (and the read-ahead is full) fails
  `Error::PoolTimeout`; it does not hang. A second `stream` fails at the call.
- On a `Transaction` or `Savepoint` one connection cannot serve two statements, so the rows are read first and then
  iterated; writes made on the transaction inside the loop work.

## 331. Row locks and optimistic locking across contexts (CM, D928)

`for_update()`, `for_share()`, `.skip_locked()` and `.nowait()` run the same on a `Db`, a transaction, a savepoint and a
pool of one connection. On PostgreSQL a second session that meets a held row gets `Error::LockTimeout` from
`nowait`, steps over it with `skip_locked`, and two claimers using `skip_locked` never take the same row. SQLite has
no row locks: it renders no lock clause (as Rails does), so the same reads answer the same rows, and the write
transaction itself serialises writers. `#[lock_version]` behaves alike on both dialects: the loser of a race on one
row gets `Error::Stale` from `update` and from `delete`.
## 450. A record that is not stored yet (SX, D1111-D1113)

A new owner has no key, so a read through it reaches nothing. Build the shape and read the relation: with
no key set the read is empty and sends no statement; with the key set (`Subscriber::new().nick("x")`)
it is the one statement Rails sends. What the owner collects before its save is a `Graph::create(..)`:

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table = "firms")]
# #[has_many(clients_of_firm: Client, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm>, pub name: Option<String> }
# #[model(table = "clients")]
# #[belongs_to(firm: Firm)]
# pub struct Client { pub id: Id<Client>, pub firm_id: Option<Id<Firm>>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let client: Client = any();
let graph = Graph::create(Firm::new()).has_many(Firm::clients_of_firm, Client::new().name("New"));
graph.includes(Firm::clients_of_firm, &client); // checked in memory, no statement
# Ok(()) }
```

Finding through a loaded owner keeps the back-reference: `human.related(Human::interests)
.with_owner(Interest::human, &human).find(id, &db)` returns a child whose `human()` is the owner with no
read. A `through` whose source key is the join model's own `id` (`foreign_key = id, primary_key =
category_id`) reads like any other `through`.

## 303. Data steps in migrations: `run` and `run_with_down` (ST, D1407)

Rails does a data migration with `execute` or `reversible { |dir| dir.up { Model.update_all(..) } }`.
`Schema::run` is the typed form: a Rust closure that gets the migration's own `Connection`, so models,
`raw` and the query builder all work, and it runs **inside the migration's transaction** (on a
non-transactional migration it counts as one operation of the dirty-state progress, §10.4). If it
fails, the whole migration rolls back, schema changes included.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::migrate::{Change, Schema};
# pub struct Backfill;
# #[model(table = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String, pub slug: Option<String> }
# impl Post {
#     pub async fn set_slug_from_title<E: Executor>(&self, db: &E) -> Result<()> { Ok(()) }
# }
# async fn run(db: &Db) -> Result<()> {
impl Change for Backfill {
    fn change(&self, s: &mut Schema) {
        s.add_column("posts", "slug", |c| { c.string().null(); });
        s.run_with_down(
            |db| Box::pin(async move {
                for p in Post::all(db).await? { p.set_slug_from_title(db).await?; }
                Ok(())
            }),
            |db| Box::pin(async move { raw::execute("UPDATE posts SET slug = NULL").run(db).await?; Ok(()) }),
        );
    }
}
# Ok(()) }
```

`run(up)` has no down: going down (or `revert_migration`) fails with `Error::Irreversible` **before any
statement runs**, as `execute` does; wrap it in `up_only(|s| s.run(..))` for a backfill that needs no undo.
`run_with_down(up, down)` is reversible and swaps when reverted. Closures return a boxed `Send` future
(`Box::pin(async move { .. })`) because the migration is stored type-erased; `plan()` prints
`-- run <closure type>` where a step runs. A data step is opaque to the schema catalog: do DDL with
`execute`/the schema methods, not inside `run`.
## 451. Connection URL corners (SX, D1114)

`DatabaseUrl::parse` reads an IPv6 host in brackets (`postgres://[::1]:5454/foo` gives host `::1`, port
5454), accepts a hyphenated scheme (an unknown one such as `ibm-db://` is a configuration error naming
`ibm_db`), and `DatabaseConfigs::resolve("test", Some("foo"))` over an existing entry treats a URL with no
scheme as the database name; with no entry it is an invalid URL.


## 452. Structure dump and load (SX, D1115)

`structure::dump` and `structure::load_with` already cover the Rails structure rake rows: `StructureDump`
takes `ignore_tables` (named or prefix), `schemas` (empty is all), `extra_flags` and `env` (`PGSSLMODE` and
the other SSL variables); `StructureLoad` takes `extra_flags` and `env`. A failing `pg_dump` or `psql`
reports `failed to dump the structure` / `failed to load the structure` with the tool's stderr, and paths
with spaces work. Connection details travel in the URL, so no `PGHOST`/`PGUSER` variables are set.

## 453. A JSON, CTE, window and bulk-write workout (SX, D1116)

The `stockroom` corpus app (locations tree, items with an enum kind, a decimal price and JSON attributes, moves with a JSON meta) runs ten steps against ActiveRecord with no difference on SQLite and PostgreSQL. What it uses, all from this guide: `json_text`, `number_at`, `bool_at` for key reads; `Query::recursive_cte` with a depth column and `join_on` for the location tree; a grouped `Query::cte` joined back to its table; `sum`, `lag`, `row_number`, `ntile` and `first_value` over partitioned windows, with `Frame::rows` for the moving sum; `insert_many(..).returning(tx)` and `upsert_many(..).set(col, excluded(col))` with `.returning(db)`; a joined `update_all` copying a column and a joined `delete_all`; nested `tx.transaction` savepoints and `tx.set_rollback_only()`; `#[db_enum(text)]` columns in filters, `in_list`, `group_by` and `change()`; `cast::<Decimal, _>`, `avg_decimal` and `round_dp_with_strategy` for money.

Return types to remember: `ntile` and `first_value` are `i32`, `sum` is `Option` (a CTE column that holds it is `Option<i64>`), `avg` is `f64` while `avg_decimal` is `Decimal`, and `Decimal * i32` needs the `cast::<Decimal, _>(qty)` first. Rails' `insert_all` stamps `created_at` with the database clock, so a test that fixes the time passes the stamps itself.

**`insert_many` with rows that set different columns (D1838).** The rows of one call must set the same columns, as in ActiveRecord's `insert_all`: a list whose rows differ is refused before any statement ("All objects being inserted must have the same keys", `Error::Configuration`). A column every row leaves unset takes the database `DEFAULT`; a column set to `None` is NULL. `.returning(tx)` hands back the stored rows in input order with the defaults filled in. Tested on SQLite and PostgreSQL in `tests/sx_insert_many_default.rs`.

## 454. STI, encrypted columns, counters and callbacks together (SX, D1118)

The `medrecords` corpus app (people as `Patient` and `Physician` over one table, visits, polymorphic notes, conditions through diagnoses) runs ten steps against ActiveRecord with no difference on SQLite and PostgreSQL. What it uses, all from this guide: `#[model(table, sti(column = kind, kinds = [..]))]` with `#[sti_enum]` and `AnyPerson::all`; `Encrypted<Scheme>` with `DETERMINISTIC = true`, so `where(ssn: ..)` is a lookup and `#[validate(unique)]` works on the plaintext; `counter_cache` on `belongs_to` and `morph_to(.., counter_cache = notes_count)`, with `counters(..).add` and `.reset`; `has_many(.., as = ..)`; a `through` with `scope_on` (on the join) and `scope` (on the target); `#[lock_version]` and the `stale` outcome; `Callbacks` with every hook in Rails' order, a halt from `before_save`; `find_in_batches` and `find_each`.

Three things to know when the column text must equal Rails':

- `#[db_enum(text)]` stores the `snake_case` variant name. An STI column that holds `Patient` needs `#[stored("Patient")]` on the variant.
- `after_validation` runs whether or not the rules passed, as in Rails; the validation error is still what the write returns.
- Table names and `through` source names use a port of Active Support's inflector (D1119): `Diagnosis` reads `diagnoses`, `courses` reads `course`, `person` is `people`, `equipment` and `series` stay as they are. The rules are Rails' own, in Rails' order, tested against its `inflector_test_cases`; a name Rails would inflect differently is a bug.

Keys are derived as Rails does, with PBKDF2-HMAC over 2^16 iterations (`Key::derive_from` uses SHA-256 as a Rails app on `load_defaults` 7.1+; `Digest::Sha1` is the framework default; D1838), so a key matches the one Rails derives from the same password and salt (`tests/d1838_key_derivation.rs`). The random IV and the compression threshold are Rails' too.

## 332. Nested, filtered and counted preloads across contexts (CM, D929)

`.with(Shop::items.order_by(Item::name).with(Item::notes))` loads two levels in one batch per level, and the same
call gives the same rows on a `Db`, a transaction, a savepoint, a pool of one connection and a current-thread runtime.
`Shop::items.filter(..)` and `.order_by(..)` shape the loaded rows of each parent; a parent with no match gets an
empty list, and a missing `has_one` gives `None`. A soft-deleted target is left out unless the preload says
`with_deleted()` or `only_deleted()`. When the parents are paged with `limit`, the preload follows that page.
A count per parent is `Shop::items.related_count()` in a filter: it counts live rows only, as the preload does.
## 329. Range arrays and range value fidelity (CO, D1613)

`Vec<PgRange<T>>` is a column type (`int4range[]` through `tstzrange[]`; migrations create the element
range type, the array type is declared in SQL or the dump). Equality, create and read work as for any
array; the bind is cast to the right array type. Discrete ranges (`int4range`, `int8range`,
`daterange`) read back normalised to `[lower, upper)`, so `(1,5]` reads as `[2,6)`. Timestamp bounds
keep microseconds, and a `tstzrange` bound is an instant, so an offset given at write time does not
change what reads back. `PgRange<T>` holds finite bounds; for `infinity`/`-infinity` bounds use
`PgRange<Infinitable<T>>` (`Date`, `NaiveDateTime`, `Timestamp`), which round-trips them (D1614). Reading
an infinite bound into a finite `PgRange<T>` is a decode error, never a wrong value.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table = "range_spans")]
# pub struct Span {
#     pub id: Id<Span>,
#     pub r4: Option<PgRange<i32>>,
#     pub tz: Option<PgRange<Timestamp>>,
#     pub tzs: Option<Vec<PgRange<Timestamp>>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let a: Timestamp = any();
# let b: Timestamp = any();
# let c: Timestamp = any();
# let d: Timestamp = any();
# let start: Timestamp = any();
# let end: Timestamp = any();
Span::new().tzs(vec![PgRange::from(a..b), PgRange::from(c..d)]).create(db).await?;
Span::query().filter(Span::r4.in_list([PgRange::from(2..6), PgRange::from(5..)]));
Span::query().filter(Span::tz.eq(PgRange::from(start..end)));
# Ok(()) }
```
A scheme may carry its own text codec (`Scheme::codec`) and previous codecs for reading old data
(`Scheme::previous_codecs`); `Encrypted::<S>::previous_scheme_count()` reports how many.

## 304. Database tasks: typed `CREATE DATABASE`, task messages, SQLite root, forced purge (ST, D1408)

Rails' `sqlite_rake_test`, `postgresql_rake_test`, `postgresql/active_schema_test` and the two
`database_exists?` tests have no recorded oracle trace, so they stay `deferred(database-tasks)`; their behaviour is
tested in `tests/st_db_task_rows.rs` (SQLite always, PostgreSQL with `ORM_PG_URL`).

- **`CreateDatabase`** is the typed form of `create_database(name, encoding:, collation:, ctype:, locale_provider:,
  locale:, owner:, template:, tablespace:, connection_limit:)`. The encoding defaults to `utf8`; `.sql(name)` is the
  statement Rails would run, `Db::create_database_with(url, &options)` runs it (SQLite ignores the options).
  `Db::create_database(url, Option<&str>)` still takes a raw clause.
- **`DatabaseTasks::create_reported` / `drop_reported`** are the tasks as Rails prints them. They return a
  `TaskMessage`: `Created database 'x'` and `Dropped database 'x'` (stdout), `Database 'x' already exists`
  (`is_error()`, stderr; the existing database is left alone). An unreachable server or an unwritable path is
  `Couldn't create 'x' database. Please check your configuration.`
- **`DbConfig::root(dir)`** is Rails' `root` argument: a relative SQLite file is under it, an absolute one is used as
  written (`DbConfig::sqlite_path()`). `create`, `drop`, `purge` and the reported forms all use it; `drop` removes the
  `-shm` and `-wal` files with the file.
- **Purge clears active connections.** `structure::purge` and `DatabaseTasks::purge` end the other sessions on a
  PostgreSQL database (`DROP DATABASE .. WITH (FORCE)`) before they drop it, so a pool the app still holds cannot block
  the purge. `Db::drop_database` stays strict.

```rust,ignore
let url = "postgres://localhost/app_test";
Db::create_database_with(url, &CreateDatabase::new().template("template0").collation("C").ctype("C")).await?;
let config = DbConfig::primary("sqlite://db/test.sqlite3").root(app_root);
println!("{}", DatabaseTasks::create_reported(&config).await?); // Created database 'db/test.sqlite3'
```

## 305. Schema-qualified models with quoted parts (ST, D1410)

`#[model(table = "schema.t")]` has always rendered `"schema"."t"`. A part you quote yourself now stays whole in every
query too, as Rails' `extract_schema_qualified_name` keeps it: `table = "app.\"Ünï.table\""` is `"app"."Ünï.table"`
(a dot or a capital inside the quotes is part of the name). The migration side (D694) already did this. Qualified
`has_and_belongs_to_many(.., join_table = "app.devs_projects")` joins work through the same path. The 22
`deferred(pg-schema-qualified)` rows have no trace (D960), so they stay deferred; `tests/st_pg_schema_rows.rs` (PostgreSQL)
covers the model side and EA's `m2_features` / D694 tests cover the migration side.

## 306. Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes (ST, D1411)

`loco-orm-corpus/apps/newsdesk` runs ten steps against ActiveRecord with 0 diffs on SQLite and PostgreSQL. It uses only
the typed surface that already exists: `sql::collate(col, Collation::Binary)`, `#[column(generated)]` columns read back
after `create`/`update_all`, `#[model(table = "editorial.bylines")]` qualified models, `Error::label()` for the
`unique_violation`/`foreign_key_violation`/`not_null_violation`/`check_violation` classes, `deadlock` from two
transactions locking rows in opposite order, and `TxOptions::new().statement_timeout(d)` (label `statement_timeout`,
`is_retryable() == false`).

```rust,ignore
let r = db.transaction_with(TxOptions::new().statement_timeout(Duration::from_millis(150)), async |tx| {
    tx.execute_raw("SELECT pg_sleep(3)").await
}).await;
assert_eq!(r.unwrap_err().label(), "statement_timeout");
```

A `timestamp(6)` column (no zone) maps to `chrono::NaiveDateTime`; `Timestamp` is `timestamptz` and fails to decode a
zoneless column. No library change was needed.

## 307. Concurrency stress on PostgreSQL (ST, D1412)

`tests/st_stress_pg.rs` (needs `ORM_PG_URL`) drives the pool with futures joined by `futures::future::join_all` (no
`tokio::spawn`). Checked, all green: `eager_load` is one `SELECT` for 30 parents; `EXPLAIN` through `Query::explain`
shows `Seq Scan` on an unindexed foreign key and an index scan after `CREATE INDEX` (`t.references` adds the index,
`t.foreign_key` alone does not, as in Rails); opposite-order transfers deadlock and `TxOptions::retry(Retry::times(n))`
re-runs them with the total conserved; `with_lock` and `update_counters` lose no increment; `create_or_find_by` under a
24-way unique race creates once; racing `#[lock_version]` writers are one winner and the rest `stale`;
`SERIALIZABLE` + retry prevents write skew; a transaction future dropped mid-block releases its row lock and leaves
no `idle in transaction` session; a server-cancelled statement does not leak its timeout to the pool; a two-connection
pool queues twelve transactions. No library bug was found.

## 308. Roles and shards (ST, D1413)

Rails' `connects_to` + `connected_to(role:, shard:)` as values. A `Registry` maps a `Base` (the family of models
that share a `connects_to`) and a `ShardKey` to a `Db`; the `Db` already owns the writing pool and, with
`replica_url`, the reading pool, so there is no extra pool layer. A `Scope` is an immutable stack of swaps; each
call returns a new scope, so nesting is just building on an outer value and nothing needs restoring.

```rust,ignore
const PRIMARY: Base = Base("primary");
const SECONDARY: Base = Base("secondary");
let registry = Registry::new()
    .connect(PRIMARY, ShardKey::DEFAULT, primary_db)
    .connect(PRIMARY, ShardKey("one"), primary_one_db)
    .connect(SECONDARY, ShardKey::DEFAULT, secondary_db);

let scope = Scope::new().role(Role::Writing);                     // everything
let scope = scope.on(&[PRIMARY]).connected_to(Role::Reading, ShardKey("one")); // one base
let users = registry.route(PRIMARY, &scope)?;     // Routed: reads the shard-one replica
User::query().all(&users).await?;                 // fine
User::new().name("x").create(&users).await;       // Err(Error::ReadOnly): reading implies preventing_writes
let audit = registry.route(SECONDARY, &scope)?;   // still writing on its default shard
```

`on(&[A, B])` is `connected_to_many`; `role_preventing(role, bool)` is `connected_to(prevent_writes:)`;
`prohibit_shard_swapping()` makes a later shard swap on those bases `Error::Configuration("cannot swap ..")`.
Per-model swapping is choosing which `Routed` you pass to a call. `tests/st_roles.rs` runs the
`connection_swapping_nested_test` scenarios on SQLite and PostgreSQL.

## 309. Structure dump: schema selection and per-driver flags (ST, D1414)

`structure::dump` / `load_with` take typed options instead of Rails' `ENV` and hashes. Rails' `schema_search_path`
and `dump_schemas` are `search_path` and `all_schemas`; the hash form of `structure_dump_flags` is `driver_flags`,
keyed by `Dialect`, where only the entry for the database in use is passed on and another driver's is ignored.

```rust,ignore
let options = StructureDump {
    search_path: vec!["public".into(), "audit".into()], // pg_dump -n public -n audit
    driver_flags: vec![
        (Dialect::Postgres, vec!["--no-comments".into()]),
        (Dialect::Sqlite, vec![]),                         // ignored on PostgreSQL
    ],
    ..StructureDump::default()
};
structure::dump(&url, &path, &options).await?;
// `schemas: vec![..]` wins over `search_path`; `all_schemas: true` ignores both.
```

`tests/st_structure_flags.rs` runs the `postgresql_rake_test` flag rows on both dialects; SQLite ignores every
PostgreSQL-only option.

## §510 DISTINCT with ORDER BY on another column

PostgreSQL refuses `SELECT DISTINCT title ... ORDER BY updater_id`. The renderer adds the order column to the select
list as `alias_N` (as Rails' `columns_for_distinct` does); decoding ignores the extra column.

```rust,no_run
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let titles: Vec<String> = Book::query().distinct().select(Book::title)
    .order_by(Book::price.desc()).all(db).await?;
# let _ = titles;
# Ok(()) }
```

Note that the extra column takes part in the distinct, as it does in Rails.

## §511 Truncating tables

```rust,no_run
# use loco_orm::migrate::DatabaseTasks;
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
DatabaseTasks::truncate_model::<Book>(db).await?;                // one model's table
DatabaseTasks::truncate_tables(db, &["books", "reviews"]).await?; // several at once
# Ok(()) }
```

PostgreSQL truncates in one statement with `RESTART IDENTITY CASCADE`; SQLite deletes the rows and clears the
`AUTOINCREMENT` counters. A table with a text primary key just empties.

## 512. Editing an array column (ST, D1420)

Rails' `x.tags << "three"; x.save!` changes the array in place. A record here never changes, so copy the array, edit
the copy and set it on a changeset; the changeset compares it with the stored row and updates only if it differs.

> Syntax sketch, not compiled (the bookstore has no array column); `tests/st_array_mutate.rs` runs it.
```rust,ignore
let mut tags = x.tags.clone();
tags.push("three".to_string());
let change = x.change().tags(tags);
assert!(change.is_changed());
let x = change.update(&db).await?;
```

## 414. Typed operator traits in the prelude (HP, D1160)

Every operator trait below is re-exported from `loco_orm::prelude::*`; import the prelude and call the method on a typed column. Each is a plain trait method, so a column of the wrong type does not compile.

- Geometry shapes: `BoxOps` (`height`), `CircleOps` (`diameter`), `CenterOps`, `AreaOps`, `LengthOps`, `PathOps` (`is_closed`), `VertexOps` (`npoints`), `LineRelations` (`perpendicular`), `ShapeRelations` (`same_as`, `translated_by`).
- Network: `NetFuncs` (`abbrev`, `diff`, `host_text`, `hostmask`, `masklen`, `netmask`, `strictly_holds`) and `MacOps`.
- Bit strings: `BitOps` (`concat_bits`, `set_bit`).
- Ranges: `MultirangeOps` (`contains_range`, `overlaps_range`).
- Money: `MoneyOps` (`divided_by`).
- XML: `XmlOps` and `XmlText`.

```rust,ignore
use loco_orm::prelude::*;

// the same shape for every trait: import the prelude, call on a typed column
let wide = Shape::Dims.height().gt(10.0);
let bits = Flags::Mask.set_bit(3, 1).concat_bits(Flags::Mask);
```

## 333. Migrations and the runner across contexts (CM, D930)

A `Migrations` set of reversible steps (create/drop table, add/rename/remove column, add/remove index and reference,
enum create/drop, `execute_with_down`) runs the same way on SQLite and PG: `up`, `up_to`, `down`, `down_to`, `redo`
and `reset` return the steps they applied, `status()` shows each step Pending or Applied, and `down_to(0)` leaves no
table behind. `Migrations::check_reversible()` fails before anything runs when a step cannot invert; plain
`remove_column`, `drop_table` and `execute` are irreversible, the `_with` forms are not. A failing step stops the run,
leaves the version where it was and applies nothing of itself. A NOT NULL column without a default over rows, a
unique index over duplicates and a drop of a referenced table all fail with a typed error and a schema unchanged.
Two runners started together apply every step once between them; on PG a runner that cannot take the advisory lock
within `lock_timeout` returns `Error::MigrationLocked`.

## 334. Filters, ordering and paging across contexts (CM, D931)

The comparison filters (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `between`), the set filters (`in_list`, `not_in_list`, with
an empty list matching nothing and everything), `is_null` / `is_not_null`, the pattern filters (`like`, `not_like`,
`ilike`, `starts_with`, `ends_with`, `contains`) and the boolean operators `&`, `|`, `!` return the same rows on a `Db`,
a transaction, any savepoint depth, a one-connection pool, a current-thread runtime, a reader, in-memory and WAL SQLite
and a non-default PG schema. A comparison never matches a NULL column, and `starts_with("%")` matches a literal percent
sign, not a wildcard. Ordering by `asc()` / `desc()` with `nulls_first()` / `nulls_last()`, `reverse_order()`, `limit`,
`offset`, `paginate(page, size, ex)` (a page past the end is empty and keeps the total) and `select(..).distinct()`
agree on both dialects.

## 335. Column types across contexts (CM, D932)

A row of every scalar type (`i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `String` in `varchar` and in `text`, `Vec<u8>`,
`Date`, `Time`, `Timestamp`, `Decimal`, `Uuid`, `serde_json::Value`, a `#[db_enum]`, `Option<_>` of each, and the `Id<M>`
key) is written and read back equal on a `Db`, a transaction, a savepoint and a one-connection pool, on SQLite and PG:
integer extremes, a leap day, a time with microseconds, a timestamp with microseconds, a decimal with six places that
never goes through a float, quotes, backslashes and non-ASCII text, bytes containing 0 and 255, nested JSON, and an
absent optional. An equality filter on a uuid, decimal, timestamp, enum or date column finds the row. A `#[db_enum]`
binds as text, so on PG the column is `text` with a `CHECK`; a native PG enum type is not bound by the model yet.

## 336. Joins across contexts (CM, D1700)

`join` and `left_join` along a declared `belongs_to` or `has_many`, and `join_alias` / `left_join_alias` for a self-join
(a player and their coach), return the same rows on a `Db`, a transaction, a savepoint, a one-connection pool, a
current-thread runtime, a reader and a non-default PG schema. An inner join drops a parent with no children, a left join
keeps it with an absent (`Option`) right side, a filter on the joined table narrows the join, and an aliased left join
keeps the root with no coach.

## 337. Validations and write helpers across contexts (CM, D1701)

`presence`, `length(min, max)`, `format`, `numericality`, `custom` and `unique` validations return the same typed
`ErrorKind` (`Blank`, `TooShort`, `TooLong`, `Invalid`, `NotANumber`, `Custom`, `Taken`) on a `Db`, a transaction, a
savepoint and a one-connection pool, on both dialects; a duplicate is refused by `create` and `validate_with` and only one
row is stored. Timestamps set `created_at` and `updated_at` equal on create and move only `updated_at` on update, `touch`
moves only `updated_at`, and `counters(..).add(col, n)` increments a NULL counter without moving `updated_at` unless
`.touch()` is chained.

## 338. CTEs, set operations, windows and bulk writes across contexts (CM, D1702)

`cte` and `recursive_cte` (attached with `with_cte`), `union` and `union_all`, `rank()` / `sum()` with `.over(Window)`,
`insert_many`, `upsert` and `upsert_many`, expression selects and orderings (`score + 1`, `upper`, `case()`),
`Query::none()`, `in_order_of` and a `Keyset` walk in pages return the same rows on a `Db`, a transaction, a savepoint, a
one-connection pool and a PG schema. The bulk writes may send several statements, so they take a transaction (a savepoint
inside one). There is no typed `DISTINCT ON`; `page.distinct_on` stays uncovered.

## 339. Soft delete and write hooks across contexts (CM, D1703)

`delete` on a soft-delete model marks the row (`find` then returns `NotFound`), `with_deleted` counts marked rows again,
`only_deleted` returns just them, `restore` clears the marker and `force_delete` removes a live or marked row, on a `Db`,
a transaction, a savepoint, a one-connection pool and a PG schema. `before_write` sees Create and Update and aborts with
`Error::aborted`, leaving no row and no `after_write`; `after_write` sees Create, Update and Delete (a restore reports as
Update); `after_commit` runs once per row for its last state after the outermost commit and never after a rollback. A model
with callbacks writes only inside a transaction.

### 339.1 Relations, transactions, connections and raw filters across contexts (CM, D1704)

Polymorphic `has_many`, `belongs_to` (`with(..)`, `is_a::<T>()`) and `has_one`, a self-referencing relation through an alias,
`touch` of a parent on a child write (flushed at commit inside a transaction), `column_cmp`, correlated `exists`, `in_query`,
tuple `in_list`, `raw::condition(..).bind(..)` and JSON `text_at` / `number_at` filters agree on both dialects. A failed
block rolls back, a nested failed block undoes only itself, a named savepoint goes through `rollback_to` and `release`,
`transaction_with(TxOptions::isolation(..))` applies on PG and is `Error::TransactionIsolation` on SQLite, a PG
statement timeout is `Error::StatementTimeout`, `raw::execute` returns the affected count, a `Connection` from `acquire`
returns to the pool, and `check_schema` reports `DriftKind::MissingTable` for a model without a table. A bulk
`delete_all` needs `.all_rows()`, and an update to the value a record already holds sends nothing, so it touches nothing.


### 339.2 Typed faults, lock errors and native enums across contexts (CM, D1705-D1708)

The error a caller sees is a typed `Error` variant, never a message to match on. Measured on
PostgreSQL and SQLite (tests `kpi12_elock`, `kpi12_efault`): a deadlock is `Deadlock`, a failed
serialisable transaction `SerializationFailure` (both retryable), a lock wait over the limit
`LockTimeout`, a statement over `statement_timeout` `StatementTimeout` (not retryable), an
exhausted pool `PoolTimeout`, a closed pool `PoolClosed`, a write on a read-only session
`ReadOnly`, and a cut connection `ConnectionLost { phase }` where `BeforeSend` and `InTransaction`
are safe to retry and `AutocommitWrite` and `Commit` leave the outcome unknown. SQLite maps
`SQLITE_BUSY` and its subcodes (`SQLITE_BUSY_SNAPSHOT`) to `StatementTimeout`, as Rails does (D1838; not retryable, a caller
that retries a busy write says so), and `SQLITE_LOCKED` to `LockTimeout`; only a plain busy is helped by a longer
`busy_timeout`. `#[db_enum(native = "type")]` and `Vec<T>` columns round-trip on PostgreSQL
(`kpi12_types`), and `distinct_on` is `Unsupported` on SQLite (`kpi12_distinct`).

## 434. Arrays with NULL elements (D780)

`Vec<Option<T>>` is a PostgreSQL array whose elements may be NULL, for every array element type.
It binds, reads back, renders as `{1,NULL,3}` and takes the same values as `Vec<T>`.

```rust,ignore
#[model(table = "holes")]
pub struct Hole {
    pub id: Id<Hole>,
    pub ints: Vec<Option<i32>>,
}
Hole::new().ints(vec![Some(1), None, Some(3)]).create(&db).await?;
```

## 435. Two-dimensional arrays (D781)

`Vec<Vec<T>>` is a PostgreSQL `integer[][]` (or `text[][]`, `boolean[][]`, ...) for the element types
that PostgreSQL's binary format decodes directly: `i16`, `i32`, `i64`, `f64`, `bool`, `String`,
`Uuid`. Rows must have equal length, as PostgreSQL requires; an empty vector is an empty array.
NULL elements in a grid are not supported. SQLite answers `Error::Unsupported`.

```rust,ignore
#[model(table = "grids")]
pub struct Grid {
    pub id: Id<Grid>,
    pub cells: Vec<Vec<i32>>,
}
Grid::new().cells(vec![vec![1, 2], vec![3, 4]]).create(&db).await?;
```

## 436. Native PostgreSQL enums (D782, D783)

`#[db_enum(native = "mood")]` maps the enum onto a PostgreSQL `CREATE TYPE mood AS ENUM (...)`
column. Writes cast to the type (`$1::mood`), so INSERT, UPDATE and `eq`/`in_list` filters work;
reads decode the label. On SQLite the same model stores text. `Vec<Mood>` and `Vec<Option<Mood>>`
are `mood[]` columns. Create the type in a migration: the ORM does not issue `CREATE TYPE`.

```rust,ignore
#[db_enum(native = "mood")]
pub enum Mood { Happy, Sad }

#[model(table = "people")]
pub struct Person { pub id: Id<Person>, pub mood: Mood, pub past: Vec<Mood> }
Person::filter(Person::mood.eq(Mood::Sad)).all(&db).await?;
```

## 437. `columns_for_distinct` (D785)

PostgreSQL requires every `ORDER BY` expression of a `SELECT DISTINCT` to be in the select list.
`raw::quoting::columns_for_distinct(columns, orders)` is Rails' helper for it: each order expression,
stripped of `ASC`/`DESC` and `NULLS FIRST`/`NULLS LAST` and skipping blanks, becomes `expr AS alias_N`
ahead of `columns`.

```rust,ignore
columns_for_distinct("posts.id", &["posts.created_at desc nulls last"]);
// "posts.created_at AS alias_0, posts.id"
```

## 438. `distinct_on` (D786)

`Query::distinct_on(cols)` writes PostgreSQL `SELECT DISTINCT ON (cols)`: the first row of each group.
PostgreSQL requires the `ORDER BY` to start with those expressions, so when the ordering does not,
they are prepended ascending (Rails' `columns_for_distinct` behaviour). SQLite answers
`Error::Unsupported`.

```rust,ignore
// the highest-scoring post of each author
Post::query().distinct_on(Post::author).order_by(Post::score.desc()).all(&db).await?;

## 424. Hstore values cast, serialize and take a coder (EA, D708)

`Hstore::from_iter` stringifies keys and values (`[("bool", true)]`, `[("number", 5)]` read back `"true"`,
`"5"`), as Rails casts a hash on assignment. `Hstore` is `Serialize`/`Deserialize`, so a record snapshot
round-trips through serde and the `Key::hstore` accessors keep working on the restored store. For a
typed value over an hstore column, implement `HstoreCodec` (`dump`/`load`) and declare the column as
`CodedHstore<MyCoder>`; the value is `.0` and the column is `Clone`. A point column also takes a
`Point { x, y }` literal or `Point::from((x, y))`. `tests/ea_pg_hstore.rs` and `ea_pg_geometric.rs` run this.

## 425. Range columns read and write as Rails' do (EA, D709)

`Option<PgRange<T>>` over `int4range`/`int8range`/`numrange`/`daterange`/`tsrange`/`tstzrange` (`i32`, `i64`,
`Decimal`, `NaiveDate`, `NaiveDateTime`, `DateTime<Utc>`) round-trips closed, half-open, endless, beginless and
empty ranges, with microseconds and BC years. PostgreSQL canonicalises discrete ranges: `1..=10` reads back as
`1..11`. An empty range is `Some(PgRange::empty())` (Rails reads `nil`), and `3..3` is written as it. Filter with
`Model::col.eq(range)` and `in_list([range])`, and assign with `change().col(range).update_all(..)`.
`tests/ea_pg_range.rs` runs this.

## 426. `#[cte]`: a common table as a type (EA, D710)

A window-ranked or recursive select is easier to read when its result has a name. `#[cte]` declares
that name: the struct's fields are the select's columns, in order, and the struct is a read-only model
you can filter, join and order like any other.

```rust,ignore
#[cte]
pub struct Ranked { pub post_id: Id<Post>, pub author: i64, pub rank: i64 }

let top: Vec<Ranked> = Ranked::from(Post::query().select((
        Post::id,
        Post::author,
        row_number().over(Window::new().partition_by(Post::author).order_by(Post::views.desc())),
    )))
    .filter(Ranked::rank.eq(1))
    .all(&db)
    .await?;
```

`Ranked::recursive(base, step)` is the `WITH RECURSIVE` form (`step` receives the table so far). The
common table is called `ranked`; `#[cte(name = "top_posts")]` renames it. A select whose columns do not
match the fields' types, in order, does not compile.

## 427. A counter cache over a composite foreign key (EA, D711)

`counter_cache = column` on a `belongs_to` whose `foreign_key = (a, b)` is composite is kept by the
writes: `create` adds one to the owner both columns name, changing either column moves the count from
the old owner to the new, and `delete` subtracts one.

```rust,ignore
#[belongs_to(order: CcOrder, foreign_key = (shop_id, order_id), counter_cache = cc_lines_count)]
pub struct CcLine { /* id, shop_id, order_id, .. */ }
```

## 428. Range text and time zones (EA, D712-D714)

`PgRange<T>` parses and prints PostgreSQL range text: `"[1,10)".parse::<PgRange<i32>>()`. An empty string is `PgRange::Empty`; malformed text and an excluded lower bound are a typed `ParseError`; quoted bounds follow PostgreSQL. `PgRange<DateTime<FixedOffset>>` is a `tstzrange` and reads back at offset zero (the instant is kept). A typed range default dumps as `default_sql("'[1,10)'")` and round-trips.

## §312 Encrypted attributes by name, listeners and dump/load

```rust,ignore
// look an encrypted column up by name; deterministic encryption is applied to the comparison
let col = Book::column_named("name").expect("column");
let rows = Book::query().filter(col.eq_text("Dune")).all(&db).await?;

// be told when a model's encrypted attributes are first declared
loco_orm::encryption::on_encrypted_attribute_declared(|table, column| println!("{table}.{column}"));

// a record round-trips through serde with encrypted attributes still encrypted
let dump = serde_json::to_string(&record)?;
let loaded: Record = serde_json::from_str(&dump)?;
```

## 439. `allow_retry` on statement events (D787)

`StatementEvent::allow_retry()` is Rails' `payload[:allow_retry]`: `true` for reads (including the
`SCHEMA` lookups), `false` for writes and transaction control.

```rust,ignore
db.on_statement(|e| println!("{} retry={}", e.sql(), e.allow_retry()));
```

## 500. Adapter odds and ends (D788)

- `t.text("body").limit(n)` and `t.binary("blob").limit(n)` are accepted. PostgreSQL columns are
  limitless up to 1 GB - 1 byte; a larger limit is an error (Rails' `ArgumentError`). SQLite ignores it.
- `raw::quoting::table_alias_for(name, length)` and `table_alias_length(dialect)` (63 on PostgreSQL,
  64 on SQLite) expose Rails' alias cutting: `posts_comments` at 10 is `posts_comm`, `dbo.posts` is `dbo_posts`.
- Assigning `NaN` (or an infinity) over the value just read is not a change: `is_changed()` stays false.
  The integer-first order, `on_hand * unit_cost`, is guide §412.
- **Ordering comparisons.** `gt`, `ge`, `lt` and `le` between integer columns or expressions of different widths
  (`sum(..)` is an `i64`, a counter column an `i32`), in either direction. `eq` and `ne` across widths are guide §412.

The promotion is lossless and one-way. An integer *expression* is also accepted where a decimal or `f64` one is (a
stored `set(unit_cost, expr)`), and never the reverse: a decimal or `f64` is never assigned to an integer column (D81). Everything else keeps its
strictness: a `String` against an integer still does not compile.
`tests/d1156_promotion.rs` runs the arithmetic and both comparison directions on SQLite and PostgreSQL and pins the SQL.

## 412. The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64` (HP, D1157)

```rust,ignore
// Item.where("qty * price > 30")                      integer first, decimal second
let worth = Item::filter((Item::qty * Item::price).gt(Decimal::from(30))).all(db).await?;
// Item.where("qty = big")                             i32 column against an i64 column
let same = Item::filter(Item::qty.eq(Item::big)).all(db).await?;
// Item.where("price > ratio")                         decimal column against a f64 column
let above = Item::filter(Item::price.gt(Item::ratio)).all(db).await?;
// StockLevel.where.not("on_hand = (SELECT SUM(qty) ...)")   a counter against a ledger sum (i64)
let drift = StockLevel::filter(StockLevel::on_hand.ne(ledger)).all(db).await?;
```

§411 left three `cast`s behind. They are gone, on SQLite and PostgreSQL alike, and the SQL is the bare operator:

- **Integer on the left of a decimal or `f64`.** `qty * price` is a decimal and `qty * ratio` a `f64`, whichever side the
  integer is on. The result type follows one table: equal types stay as they are, an integer meets a decimal as a
  decimal, an integer meets a `f64` as a `f64`, a decimal meets a `f64` as a `f64`. `price * ratio` is therefore a `f64`.
  It nests (`sum(qty * price)` is a decimal sum) and keeps nullability (a nullable side makes the result nullable).
- **`eq` and `ne` take the same widenings as `gt`/`lt`.** An `i32` column equals an `i64` column or an `i64` sum, in
  either direction, and `ne` does the same.
- **Decimal against `f64`.** `gt`, `ge`, `lt`, `le`, `eq` and `ne` between a decimal and a `f64` expression or column,
  either way round, and an integer against a decimal (`qty.gt(price)`).

What still takes a `cast`: arithmetic between two different integer widths (`i32 * i64`) stays typed as the left side,
because nothing asked for a wider result, and a decimal or `f64` *value* (`price.gt(2.5_f64)`) is still a type error:
a literal has no column to widen toward. Integer literals keep inferring as before (`qty * 2`, `qty.eq(5)`).
A `String` against a number does not compile.

`tests/d1157_numeric_pairs.rs` runs all of it on SQLite and PostgreSQL and pins the SQL; the `inventory` corpus app's
ledger step is now cast-free.
## 307. Concurrency stress on PostgreSQL (ST, D1412)

`tests/st_stress_pg.rs` (needs `ORM_PG_URL`) drives the pool with futures joined by `futures::future::join_all` (no
`tokio::spawn`). Checked, all green: `eager_load` is one `SELECT` for 30 parents; `EXPLAIN` through `Query::explain`
shows `Seq Scan` on an unindexed foreign key and an index scan after `CREATE INDEX` (`t.references` adds the index,
`t.foreign_key` alone does not, as in Rails); opposite-order transfers deadlock and `TxOptions::retry(Retry::times(n))`
re-runs them with the total conserved; `with_lock` and `update_counters` lose no increment; `create_or_find_by` under a
24-way unique race creates once; racing `#[lock_version]` writers are one winner and the rest `stale`;
`SERIALIZABLE` + retry prevents write skew; a transaction future dropped mid-block releases its row lock and leaves
no `idle in transaction` session; a server-cancelled statement does not leak its timeout to the pool; a two-connection
pool queues twelve transactions. No library bug was found.
### 339.3 Value shapes across dialects (CM, D1709)

`kpi12_sval` runs 33 value-shape cells on SQLite and PostgreSQL: integer bounds and overflow, NaN and
infinity, decimal precision, booleans, empty and padded strings, `LIKE` metacharacters, quoting, 1 MB
strings, astral and bidi Unicode, blobs, JSON null versus SQL NULL, time precision, range and offsets,
odd and reserved identifiers, NULL-heavy rows, `IN` with empty, single and NULL members, NULL ordering,
tie-stable paging, duplicate values, arrays and database defaults. Known differences: PostgreSQL raises
`ValueOutOfRange` on `i64` overflow in `update_all` and `sum`, SQLite clamps both; SQLite does not
enforce `varchar(n)` (`#[validate(length(max = n))]` works on both); SQLite refuses NaN as a NOT NULL
violation; a U+0000 character is rejected on PostgreSQL only; default NULL ordering differs, so use
`nulls_first` / `nulls_last` to be portable.

### 339.4 Sizes and structures across dialects (CM, D1710)

`kpi12_sshape` runs 27 tests on SQLite and PostgreSQL: empty, single, 1e5 and 1e6 rows (streamed), bulk
sizes and duplicates in a batch, `IN` lists past the bind limit (single keys chunk; composite keys do
not yet), integer, string, uuid, composite and keyless tables, page boundaries, preload fan-out, an
unknown polymorphic type, a 50-deep self-referencing tree (recursive CTE and preload agree), eager
depth (statements are 1 + relations x depths, not one per node), soft-deleted rows under aggregates,
paging, joins and unique indexes, a 119-column model, schema drift under `check_schema`, and DDL on
populated tables. The SQLite migrator refuses to rebuild a table that a raw `execute()` changed
(`Error::Unsupported`), so order raw triggers after column rebuilds.

## 308. Roles and shards (ST, D1413)

Rails' `connects_to` + `connected_to(role:, shard:)` as values. A `Registry` maps a `Base` (the family of models
that share a `connects_to`) and a `ShardKey` to a `Db`; the `Db` already owns the writing pool and, with
`replica_url`, the reading pool, so there is no extra pool layer. A `Scope` is an immutable stack of swaps; each
call returns a new scope, so nesting is just building on an outer value and nothing needs restoring.

```rust,ignore
const PRIMARY: Base = Base("primary");
const SECONDARY: Base = Base("secondary");
let registry = Registry::new()
    .connect(PRIMARY, ShardKey::DEFAULT, primary_db)
    .connect(PRIMARY, ShardKey("one"), primary_one_db)
    .connect(SECONDARY, ShardKey::DEFAULT, secondary_db);

let scope = Scope::new().role(Role::Writing);                     // everything
let scope = scope.on(&[PRIMARY]).connected_to(Role::Reading, ShardKey("one")); // one base
let users = registry.route(PRIMARY, &scope)?;     // Routed: reads the shard-one replica
User::query().all(&users).await?;                 // fine
User::new().name("x").create(&users).await;       // Err(Error::ReadOnly): reading implies preventing_writes
let audit = registry.route(SECONDARY, &scope)?;   // still writing on its default shard
```

`on(&[A, B])` is `connected_to_many`; `role_preventing(role, bool)` is `connected_to(prevent_writes:)`;
`prohibit_shard_swapping()` makes a later shard swap on those bases `Error::Configuration("cannot swap ..")`.
Per-model swapping is choosing which `Routed` you pass to a call. `tests/st_roles.rs` runs the
`connection_swapping_nested_test` scenarios on SQLite and PostgreSQL.

## 309. Structure dump: schema selection and per-driver flags (ST, D1414)

`structure::dump` / `load_with` take typed options instead of Rails' `ENV` and hashes. Rails' `schema_search_path`
and `dump_schemas` are `search_path` and `all_schemas`; the hash form of `structure_dump_flags` is `driver_flags`,
keyed by `Dialect`, where only the entry for the database in use is passed on and another driver's is ignored.

```rust,ignore
let options = StructureDump {
    search_path: vec!["public".into(), "audit".into()], // pg_dump -n public -n audit
    driver_flags: vec![
        (Dialect::Postgres, vec!["--no-comments".into()]),
        (Dialect::Sqlite, vec![]),                         // ignored on PostgreSQL
    ],
    ..StructureDump::default()
};
structure::dump(&url, &path, &options).await?;
// `schemas: vec![..]` wins over `search_path`; `all_schemas: true` ignores both.
```

`tests/st_structure_flags.rs` runs the `postgresql_rake_test` flag rows on both dialects; SQLite ignores every
PostgreSQL-only option.

## §510 DISTINCT with ORDER BY on another column

PostgreSQL refuses `SELECT DISTINCT title ... ORDER BY updater_id`. The renderer adds the order column to the select
list as `alias_N` (as Rails' `columns_for_distinct` does); decoding ignores the extra column.

```rust,ignore
let titles: Vec<String> = Post::query().distinct().select(Post::title)
    .order_by(Post::updater_id.desc()).all(&db).await?;
```

Note that the extra column takes part in the distinct, as it does in Rails.

## §511 Truncating tables

```rust,ignore
DatabaseTasks::truncate_model::<Post>(&db).await?;               // one model's table
DatabaseTasks::truncate_tables(&db, &["posts", "comments"]).await?; // several at once
```

PostgreSQL truncates in one statement with `RESTART IDENTITY CASCADE`; SQLite deletes the rows and clears the
`AUTOINCREMENT` counters. A table with a text primary key just empties.

## 512. Editing an array column (ST, D1420)

Rails' `x.tags << "three"; x.save!` changes the array in place. A record here never changes, so copy the array, edit
the copy and set it on a changeset; the changeset compares it with the stored row and updates only if it differs.

```rust,ignore
let mut tags = x.tags.clone();
tags.push("three".to_string());
let change = x.change().tags(tags);
assert!(change.is_changed());
let x = change.update(&db).await?;
```
## 355. A `default_scope` that joins, and joining to a scoped model (AR, D1337, D1338)

Rails' `default_scope { joins(:author).where(authors: { active: true }) }` is a `default_scope`
that joins. `#[model(default_scope = ..)]` takes a path to a function **or a closure**, and the
scope may join: `Model::query()` applies the join and its condition to every read.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table = "sj_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }

#[model(table = "sj_posts", default_scope = |q| q.join(Post::author).filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }

#[model(table = "sj_comments")]
#[belongs_to(post: Post)]
pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }

// A named function works the same; its return type is `Query<Self, impl Sized>`.
fn with_live_author(q: Query<Note>) -> Query<Note, impl Sized> {
    q.join(Note::author).filter(Author::active.eq(true))
}
#[model(table = "sj_posts", default_scope = with_live_author)]
#[belongs_to(author: Author)]
pub struct Note { pub id: Id<Note>, pub author_id: Id<Author>, pub title: String }

# async fn guide_scope_join(db: &Db) -> Result<()> {
let live = Post::query().count(db).await?;      // SELECT COUNT(*) FROM sj_posts INNER JOIN sj_authors
                                                //   ON .. WHERE sj_authors.active = ?
let all = Post::unscoped().count(db).await?;    // no join, no condition
let one = Post::query().find(1, db).await;      // NotFound for a post of an inactive author
let n = Post::query().change().title("x").update_all(db).await?;
let m = Post::query().delete_all(db).await?;
# let _ = (live, all, one, n, m);
# Ok(()) }
```

`count`, `exists`, `all`, `find`, `first`, `pluck` and the other reads carry the join. The
joined table's columns are not selected (the rows are `Post`s), and `unscoped()` drops the join
with the condition, exactly as it drops any scope.

**Writes.** A joined scope cannot sit in an `UPDATE` or `DELETE` as written, so it is
rewritten, not refused. `delete_all` becomes `DELETE FROM sj_posts WHERE sj_posts.id IN (SELECT
sj_posts.id FROM sj_posts INNER JOIN sj_authors ON .. WHERE sj_authors.active = ?)`, and
`update_all` an `UPDATE .. FROM` the joined select keyed on the primary key. A query that
cannot be a subselect (`distinct`, a set operation, a CTE) is `Error::Unsupported`, as it is for
any joined bulk write. A scope that joins a `has_many` repeats rows in `SELECT`; the writes are
unaffected (the key set is a set), and `count` counts the repeats, so use `belongs_to` and
`has_one` in a scope or `distinct` where you read.

With `default_scope_all_queries` the scope also applies to a record's own `reload`, `update`
and `delete`: the record's key is matched `AND id IN (SELECT ..)`, so a record the scope hides
is `NotFound` to write, as in Rails. `reload_unscoped` and `unscoped()` skip it.

**Joining to a scoped model.** `join`, `left_join`, `eager_load`, `with`, `related` and the
preloads read the target's scope: its condition goes in the ON of the join, and the scope's own
join comes with it.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "sj2_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub active: bool }
# #[model(table = "sj2_posts", default_scope = |q| q.join(Post::author).filter(Author::active.eq(true)))]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author> }
# #[model(table = "sj2_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post> }
# async fn guide_scope_join_to(db: &Db) -> Result<()> {
// INNER JOIN sj2_posts ON sj2_posts.id = sj2_comments.post_id
//   INNER JOIN sj2_authors ON sj2_authors.id = sj2_posts.author_id AND sj2_authors.active = ?
let a = Comment::query().join(Comment::post).count(db).await?;
let b = Comment::query().left_join(Comment::post).count(db).await?;     // LEFT JOIN sj2_posts, same ON
let c = Comment::query().join_unscoped(Comment::post).count(db).await?;       // only sj2_posts
let d = Comment::query().left_join_unscoped(Comment::post).count(db).await?;  // LEFT, only sj2_posts
# let _ = (a, b, c, d);
# Ok(()) }
```

`join_unscoped` and the new `left_join_unscoped` (D1338) drop the target's scope **including
its joins**; the STI `type IN` and the soft-delete term stay. `with(Comment::post.unscoped())`
and `related_unscoped` do the same for a preload and a lazy read.

What this does not do, and why:

- **`left_join` keeps the scope's own join `INNER`.** `LEFT JOIN sj_posts .. INNER JOIN
  sj_authors ..` narrows the comments to those whose post is visible, as Rails' `includes` with
  a joining scope does. A comment with no post is lost with the hidden ones. Use
  `left_join_unscoped` to keep every comment.
- **A preload of a required `belongs_to` whose target is hidden** is `Error::NotFound`
  (`with(Comment::post)`), not a missing association; make the association optional or use
  `with(Comment::post.unscoped())`.
- **A scope that joins the table the statement already reads** (`Author::query().join(Author::posts)`
  with `Post`'s scope joining `sj_authors`) aliases the scope's join (`authors_sj_posts`, D214),
  and its condition still names `sj_authors`, the outer table, as Rails leaves it.
- **A same-statement eager default** (Rails `default_scope { includes(:author).references(:author) }`)
  is `default_eager_load = [author]`, §356. `default_load = [author]` stays the two-statement form.

`tests/ar_scope_join.rs` runs this page on SQLite and Postgres and checks the statements.

## 432. `quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard (IN, D778)

`loco_orm::raw::quoting` is Rails' adapter `Quoting`: `quote(&Bind, dialect)` writes a value as a SQL literal
(`'NaN'`, `'Infinity'` and `'-Infinity'` for non-finite floats; a bare decimal; a time of day pinned to
`'2000-01-01 12:30:00.999999'`; a boolean as `1`/`0` on SQLite and `TRUE`/`FALSE` on PostgreSQL),
`quote_string` doubles `'`, `quote_column_name` / `quote_table_name` quote identifiers, `quote_rational(3, 4)`
is `3/4`, and `type_cast` hands SQLite a boolean as `1`/`0` and a decimal as its float.
`quote_integer(n, dialect, raise_wider_than_64bit)` raises `ValueOutOfRange` for a PostgreSQL integer beyond
64 bits unless the switch is false.

```rust,ignore
use loco_orm::raw::quoting::{quote, quote_integer};
assert_eq!(quote(&Bind::F64(f64::NAN), Dialect::Postgres)?, "'NaN'");
assert!(quote_integer(i128::from(i64::MAX) + 1, Dialect::Postgres, true).is_err());
```

## §313 Looking up legacy plaintext on a downcasing scheme

`Encrypted::<S>::candidates(plain)` lists every stored form a lookup should match. On a `DOWNCASE` scheme the
clean-text (not yet encrypted) candidate is downcased as well, exactly like Rails' clean-text "previous type":
a legacy row stored as `dune` is found by `"DUNE"`, a legacy row stored as `Arrakis` is not.

```rust,ignore
let rows = Member::filter(Member::email.in_list(Encrypted::<EmailFolded>::candidates("DUNE"))).all(&db).await?;
```
## 356. `default_eager_load`: the association comes from the scope's own join (AR, D1340)

Rails' `default_scope { includes(:author).references(:author) }` filters on the author **and**
loads it in the same statement. `#[model(default_eager_load = [rel, ..])]` is that form:
`Model::query()` returns rows whose association is read from one `LEFT JOIN`, as
`.eager_load(rel)` does, so the accessor needs no second statement.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table = "de_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }

// Every `Post::query()` reads the author in the same statement.
#[model(table = "de_posts", default_eager_load = [author])]
#[belongs_to(author: Author)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }

// `includes(..).references(..).where(authors: { active: true })`: the scope joins and filters,
// `default_eager_load` reads the author from that same join (one INNER JOIN, not two).
#[model(
    table = "de_posts",
    default_scope = |q| q.join(Live::author).filter(Author::active.eq(true)),
    default_eager_load = [author]
)]
#[belongs_to(author: Author)]
pub struct Live { pub id: Id<Live>, pub author_id: Id<Author>, pub title: String }

# async fn guide_default_eager(db: &Db) -> Result<()> {
// SELECT de_posts.*, de_authors.*, de_authors.id IS NOT NULL
//   FROM de_posts LEFT JOIN de_authors ON de_authors.id = de_posts.author_id
let posts = Post::query().all(db).await?;
let name = &posts[0].author().name;               // no statement
let live = Live::query().all(db).await?;          // INNER JOIN de_authors .. WHERE active = ?
let bare = Post::unscoped().all(db).await?;       // no join, no accessor
// The joined table is in the scope of `query()`: a typed filter on it needs no `.join(..)`.
// WHERE de_authors.active = ?   (the same one LEFT JOIN)
let active = Post::query().filter(Author::active.eq(true)).all(db).await?;
# let _ = (name, live, bare, active);
# Ok(()) }
```

- **One statement.** `all`, `find`, `first` and `count` carry the join; a
  `has_many` default folds the joined rows into one parent each, and a `limit` windows parents,
  as `eager_load` does (D1323).
- **Filtering.** The joined table is in the scope of `query()`, `Model::filter` and the other
  `Model::` starters (D1348): `Post::query().filter(Author::active.eq(true))`, `order_by(Author::name)`
  and the like type-check with no `.join(..)`, and the statement keeps its one `LEFT JOIN`
  (the filter makes it behave as an inner one, as in Rails' `references`). The `default_scope`
  closure joins and filters the same way (`q.join(..).filter(..)`); the scope's join and the eager
  join are the same `JOIN`, so rows and association agree. `.join(Post::author)` after `query()`
  still works and reuses the eager join. The limits are exact: the scope names up to three
  eager relations (more keep the model's own scope, so write the `.join(..)`); `unscoped()` has no
  join and no eager table in its scope, so a filter on `Author` does not compile there; a model that
  eager-loads **itself** is not covered (its own table would be two witnesses, an ambiguous
  filter), so keep that condition in the scope closure.
- **Taking it off.** `unscoped()` drops it; `with(..)` composes beside it.
- **Writes.** `update_all`/`delete_all` use the joined-scope rewrite of §355 (a key subselect); the
  eager `LEFT JOIN` is not part of a write.

`tests/ar_default_eager.rs` and `tests/ar_eager_filter.rs` run this on SQLite and Postgres and assert the statements.

## 357. `count_for`, a filtered `with_count` and a nested `with_count` (AR, D1341, D1342)

**`count_for`** counts a has_many for parents you already hold, in one grouped statement per chunk of
parents (the `with_count` statement of §351): `Post::count_for(Post::comments, &posts, db)` answers a
`Vec<i64>` **aligned to the slice** (`counts[i]` belongs to `posts[i]`; a repeated parent repeats its
count, a parent with no related row is `0`). The relation form is the same call, and a `through`, scoped or
composite-key relation counts what `related` reads.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table = "cc_posts")]
#[has_many(comments: Comment)]
pub struct Post { pub id: Id<Post>, pub title: String }

#[model(table = "cc_comments")]
#[belongs_to(post: Post)]
#[has_many(replies: Reply)]
pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }

#[model(table = "cc_replies")]
#[belongs_to(comment: Comment)]
pub struct Reply { pub id: Id<Reply>, pub comment_id: Id<Comment>, pub body: String }

# async fn guide_count_for(db: &Db) -> Result<()> {
let posts = Post::query().all(db).await?;
// SELECT id, (SELECT COUNT(*) FROM cc_comments WHERE post_id = cc_posts.id) FROM cc_posts WHERE id IN (..)
let counts = Post::count_for(Post::comments, &posts, db).await?;     // [2, 0, 5]: one value per post
let same = Post::comments.count_for(&posts, db).await?;              // the relation form
let approved = Post::count_for(Post::comments.filter(Comment::approved.eq(true)), &posts, db).await?;
// The keyed form answers a `HashMap` from the parent's key to its count: one statement, repeated
// parents collapse to one entry, a parent with no related row is present as `0`.
let by_key = Post::count_for_keyed(Post::comments, &posts, db).await?;   // HashMap<Id<Post>, i64>
let same_key = Post::comments.count_for_keyed(&posts, db).await?;        // the relation form
# let _ = (counts, same, approved, by_key, same_key);
# Ok(()) }
```

Pass the plain model rows (`Post::query().all(db)`); rows that carry other loads are read with
`into_parts` first. `count_for` is the aligned vector (what a caller zips with the rows);
`count_for_keyed` (D1347) is the map to look a parent up by. A composite-key parent is keyed by
`CompositeKey((shop_id, id))`, the wrapper every composite key already uses; a parent whose key is
null is left out of the map. `tests/ar_count_keyed.rs` runs both on SQLite and Postgres.

**A filtered `with_count`.** `with_count(rel.filter(cond))` counts only the related rows matching the condition
(Laravel `withCount(['comments as approved' => ..])`); the condition goes in the count subselect, so the
statement count is unchanged. The accessor is the relation's `comments_count()`.

**The same relation counted twice (D1348).** A second count of one relation takes a name of its own:
declare a marker with `count_alias!`, pass it to `with_count_as`, and read it with `count_as`. Each count is
its own statement and its own accessor, the plain one still `comments_count()`; the alias is also the key
the count serializes under. It works at the top level and on an include (`Post::comments.with_count_as::<..>(..)`).

```rust
# use loco_orm::{count_alias, prelude::*};
# fn main() {}
# #[model(table = "cc3_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table = "cc3_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }
count_alias!(Approved = "approved_comments");
# async fn guide_count_twice(db: &Db) -> Result<()> {
let posts = Post::query()
    .with_count(Post::comments)                                                         // comments_count()
    .with_count_as::<Approved, _, _>(Post::comments.filter(Comment::approved.eq(true))) // count_as::<Approved>()
    .all(db).await?;
let (all, approved) = (posts[0].comments_count(), posts[0].count_as::<Approved, _, _>());
# let _ = (all, approved);
# Ok(()) }
```

**A nested `with_count`.** `with(rel.with_count(rel2))` loads the count of `rel2` for each row the preload
reads, in one more statement for all of them, and the accessor is on those rows:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table = "cc2_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table = "cc2_comments")]
# #[belongs_to(post: Post)]
# #[has_many(replies: Reply)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }
# #[model(table = "cc2_replies")]
# #[belongs_to(comment: Comment)]
# pub struct Reply { pub id: Id<Reply>, pub comment_id: Id<Comment>, pub body: String }
# async fn guide_nested_count(db: &Db) -> Result<()> {
let posts = Post::query()
    .with_count(Post::comments.filter(Comment::approved.eq(true)))            // filtered
    .with(Post::comments.with_count(Comment::replies))                          // nested
    .all(db).await?;                         // posts + comments + each count: one statement per step
for post in &posts {
    for comment in post.comments() {
        println!("{} replies", comment.replies_count());
    }
}
# Ok(()) }
```

`tests/ar_count_for.rs`, `tests/ar_count_filtered.rs` and `tests/ar_count_twice.rs` run these on SQLite and Postgres and assert the
statements and the rows.


## 358. `strict_loading_n_plus_one`, and the mark reaching nested includes (AR, D1343)

`strict_loading()` refuses every lazy association read. Rails' `strict_loading(mode: :n_plus_one_only)` refuses
only the read that would be an N+1: a lazy read is allowed on a row that came alone, and raises
`Error::StrictLoading` on a row that came with others. `strict_loading_n_plus_one()` is that form, on the query
and on an include:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
let books = Book::query().strict_loading_n_plus_one().all(db).await?;   // several rows: strict
let one = Book::query().strict_loading_n_plus_one().first(db).await?;   // one row: may read lazily
let authors = Book::query()
    .with(Book::author.strict_loading_n_plus_one())                      // only a multi-row preload is strict
    .all(db).await?;
# Ok(()) }
```

The row decides when it is read: a query that returns more than one row marks them all, one that returns one row
marks none. A single-row `all()` counts as alone, as in Rails. The record-level `strict_loading()` has no
`n_plus_one` form, because one record is never an N+1.

**Propagation.** `Query::strict_loading()` and `strict_loading_n_plus_one()` also mark the nested includes the
query holds, so `Author::query().with(Author::books.with(Book::reviews)).strict_loading()` makes the books and
the reviews strict too (Rails propagates the mark to the preloaded records). Call order does not matter
(D1346): an include added after the mark, `.strict_loading().with(..)`, adopts it, and so does one nested after
`Include::strict_loading()`. The mark also goes below a polymorphic reference: what `under::<T, _>(..)` loads
for each target model is marked, in either order. The rows of the reference itself are plain `T` records with
no load list, so they carry no mark; mark the model with `strict_loading_by_default` (section 353) to cover
those.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
let authors = Author::query()
    .strict_loading()                                // before the with(..): still reaches it
    .with(Author::books.with(Book::reviews))
    .all(db).await?;
assert!(authors[0].books().iter().all(|b| b.is_strict_loading()));
# Ok(()) }
```

**Assoc writers.** Not built, and nothing to build: `create`, `build` and `<<` on an association do not read
the association first, so a strict row has no lazy read to refuse (Rails does not raise there either).

`tests/ar_strict_n_plus_one.rs` runs all of this on SQLite and Postgres and asserts that no statement is sent
for a refused read.

## 455. Named types you meet in signatures (SX, D1121)

Thirteen public names turn up in compiler messages and rustdoc before they turn up in an example. Each is a value you
already hold; naming it lets you store it, pass it on or write it in a signature.

**`KeysetQuery` and `KeysetTerm`.** `Query::keyset(&k)` returns a `KeysetQuery`; `.after(cursor)` and `.limit(n)` keep it one,
and `.into_query()` turns it into the ordinary `Query` (the `ORDER BY` and the seek condition are then plain query state, so
`.filter(..)` and `.with(..)` apply). A `KeysetTerm` (`query::Term`) is one resolved `ORDER BY` term of the keyset.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let newest = Keyset::by((Book::created_at.desc(), Book::id.desc()));
let page: loco_orm::KeysetQuery<_, _, _, _> = Book::query().keyset(&newest).limit(10);
let plain = page.into_query().filter(Book::title.eq("Dune"));
let rows = plain.all(db).await?;
# let _ = rows;
# Ok(()) }
```

**`RoleDb`.** `db.connected_to(Role::Reading)` (§482) is a `RoleDb`: an executor bound to a role. `.role()` says which.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
use loco_orm::{Role, RoleDb};
let reading: RoleDb = db.connected_to(Role::Reading);
assert_eq!(reading.role(), Role::Reading);
let n = Book::query().count(&reading).await?;
# let _ = n;
# Ok(()) }
```

**`Coalesced`.** `coalesce_of(a, b)` (§ on `COALESCE`) has the type `Coalesced<A, B>`: the scope of both, the type of `a`, and the
nullability of the fallback. Name it to return the expression from a helper.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
use loco_orm::expr::{coalesce_of, Coalesced};
use loco_orm::expr::IntoExpr;
// The scope of both, the type of `first`, and the nullability of the fallback.
fn first_or<X: IntoExpr, Y: IntoExpr<Type = X::Type>>(first: X, fallback: Y) -> Coalesced<X, Y> {
    coalesce_of(first, fallback)
}
```

**`CollectionHook` and `Habtm`.** `before_add = f` / `after_add = f` on a `has_many` or habtm (§332 callbacks) take a plain
`fn(Owner<'_, S>, Member<'_, T>) -> Result<()>`; that signature is `CollectionHook<S, T>`. `Habtm` is the marker trait of a
`has_and_belongs_to_many` relation; `attach`/`detach` are bounded by it, so a `has_many` cannot be passed to them.

**`Locales::current_messages` and `scoped_locale`.** Inside `with_locale("es", ..)` (§490), `scoped_locale()` is `Some("es")`
(outside any scope, `None`), and `locales.current_messages()?` is the catalogue of the locale in force, falling back to the
default locale when no scope is set.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
use loco_orm::locale::{scoped_locale, with_locale, Locales};
use loco_orm::messages::Messages;
# async fn run() -> Result<()> {
let locales = Locales::new().locale("en", Messages::new()).locale("es", Messages::new()).default_locale("en");
assert_eq!(scoped_locale(), None);
with_locale("es", async {
    assert_eq!(scoped_locale().as_deref(), Some("es"));
    let _messages = locales.current_messages().unwrap();
})
.await;
# Ok(()) }
```

**`DataStep` and `DataFuture`.** A data step of a migration, `s.run(|db| Box::pin(async move { .. }))` (§10.4), is stored as a
`DataStep`; the closure returns a `DataFuture<'a>`, which is `Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>`. A helper that
builds the future is written with that return type:

```rust
# use loco_orm::prelude::*;
use loco_orm::{exec::Connection, migrate::DataFuture};
fn backfill(db: &Connection) -> DataFuture<'_> {
    Box::pin(async move { let _ = db; Ok(()) })
}
```

**`raw::ExecQuery` and `raw::RawInsert`.** `raw::exec_query(sql)` (§430) builds an `ExecQuery` and `raw::insert(sql)` a `RawInsert`;
each takes `.bind(v)` once per placeholder and ends in `.run(db)`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
use loco_orm::raw::{self, ExecQuery, RawInsert};
# async fn run(db: &Db) -> Result<()> {
let update: ExecQuery = raw::exec_query("UPDATE books SET title = ? WHERE id = ?").bind("Dune").bind(1_i64);
let insert: RawInsert = raw::insert("INSERT INTO books (title) VALUES (?)").bind("Emma").returning("id");
# let _ = (update, insert, db);
# Ok(()) }
```
### 339.5 Fixes from the size cells (CM, D1711, D1712)

`Model::find_many` with a composite key sends the list in chunks of `30000 / key width`, so a list past
the driver's variable limit no longer fails (`Query::filter_keys` is one statement in your query, so a
list past the limit there is still the driver's error: use `find_many`). `check_schema` on SQLite no
longer reports `NullabilityMismatch` for a single-column `INTEGER PRIMARY KEY [AUTOINCREMENT]`, which is
the rowid alias and never holds NULL even when the DDL leaves out `NOT NULL`.

## 513. Times with an offset (ST, D1424)

Rails converts times per attribute through `Time.zone`. A `Timestamp` here is always a UTC instant: convert an offset time
when you set it, and every read returns the same instant in UTC.

```rust,ignore
let local = DateTime::parse_from_rfc3339("2020-01-01T12:00:00+05:00")?;
let row = UtcTime::new().at(local.with_timezone(&Utc)).create(&db).await?;
assert_eq!(UtcTime::find(row.id, &db).await?.at.to_rfc3339(), "2020-01-01T07:00:00+00:00");
```
SQLite and `i64` overflow (documented behaviour, same as Rails): `update_all` with `n + 1` at
`i64::MAX` stores a REAL and the write reports success; the row reads back clamped, and a `sum` over such
rows clamps too. PostgreSQL returns `ValueOutOfRange`. To refuse overflow on SQLite, add a `CHECK`
constraint to the column or use checked math in Rust before the write.

## §314 The encryption plumbing: byte codecs, scopes in sync code, key providers

Most code meets encryption through `Encrypted<S>` and never touches the pieces below. They are public
because an application with its own storage format, a KMS-backed key or a blocking caller needs them.

**Stored forms.** `Encrypted::<S>::stored_forms(plain)` is the list of texts a lookup of `plain` could
match in the table: the ciphertext of each key and, when the scheme supports unencrypted data, the clean text.
`candidates` (§313) is the same list for a typed filter.

**Text and serialized columns.** `TextCodec` is the trait a scheme names to store text some other way than
Rails' JSON message (`Scheme::codec`, and `Scheme::previous_codecs` for the formats a table still holds).
`EncryptedSerialized<T, S>` is the column type of a `serialize`d value: `T` is written as JSON and the JSON is
encrypted. `declare_encrypted_attributes::<M>()` registers the encrypted columns of `M` for the dump and the
query layer; every query on `M` calls it, so call it yourself only before a raw read.

**Byte and JSON-byte columns.** `Encryptor::encrypt_bytes` / `decrypt_bytes` write a MessagePack message
(a `bytea` or blob column); `encrypt_json_bytes` / `decrypt_json_bytes` write Rails' JSON message as bytes.
`encrypt_via` / `decrypt_via` take the attribute's own key provider, and `decrypt_scheme` adds the attribute's
own `support_unencrypted_data`.

**Building an encryptor.** `Encryptor::with_providers(primary, deterministic, support_unencrypted, compress)`
takes key providers instead of configured secrets, and `with_compressor::<C>(compress)` swaps the zlib
compressor (Rails `compressor:`).

**Scopes without `async`.** `with_encryption_context_sync`, `without_encryption_sync` and
`protecting_encrypted_data_sync` are the blocking twins of the scope functions of §311. Inside a scope
`EncryptionContext::current_mode()` answers the `Mode`: `Normal` encrypts and decrypts, `Null` passes values
through both ways, `Protected` encrypts on write, returns stored text unread and refuses writes to encrypted
attributes. `ensure_writable()` is the check a write makes; it returns an error in `Protected` mode.

**Key providers.** A `KeyProvider` answers two questions: `encryption_key()` for a write and
`decryption_keys(message)` for the keys a stored message may have been written with.
`EnvelopeEncryptionKeyProvider::active_primary_key()` is the data key an envelope provider is currently
writing with. `key_id(&key)` is the stable id a message header carries for a key.
`ContentCodec` is what a provider's key is used with (build a message, open one, tell whether a text is
one), and `encrypt_with(codec, provider, clear, deterministic)` / `decrypt_with(codec, provider, stored)` are
the two functions that join a codec to a provider.

```rust,ignore
use loco_orm::encryption::Encryptor;
use loco_orm::encryption_context::{self, ensure_writable, protecting_encrypted_data_sync, Mode};

let enc = Encryptor::with_providers(primary, deterministic, false, true);
let stored = enc.encrypt_bytes(b"pdf bytes", false, None)?;
assert_eq!(enc.decrypt_bytes(&stored, false, None)?, b"pdf bytes");

protecting_encrypted_data_sync(|| {
    assert_eq!(encryption_context::current().current_mode(), Mode::Protected);
    assert!(ensure_writable().is_err());
});
## 370. Typed `CREATE DATABASE` options (AG, D1368)

`Db::create_database(url, options)` takes the raw clause. `Db::create_database_with(url, &CreateDatabase)` takes
Rails' `create_database(name, options)` keys as a builder: `owner`, `template`, `encoding` (default `utf8`),
`locale_provider(LocaleProvider::{Libc, Icu, Builtin})`, `locale`, `collation` (`LC_COLLATE`), `ctype`
(`LC_CTYPE`), `tablespace` and `connection_limit`. It answers `true` when it created the database and `false`
when it was there. `CreateDatabase::sql(name)` shows the statement. SQLite ignores the options. An ICU `LOCALE`
needs PostgreSQL 17; on 16 use `locale_provider(Libc)`.

```rust
use loco_orm::{CreateDatabase, LocaleProvider};

let opts = CreateDatabase::new().template("template0").collation("C").ctype("C");
assert_eq!(
    opts.sql("app"),
    r#"CREATE DATABASE "app" TEMPLATE = "template0" ENCODING = 'utf8' LC_COLLATE = 'C' LC_CTYPE = 'C'"#
);
let _ = LocaleProvider::Icu;

## 456. The other PostgreSQL operator traits (SX, D1130)

Besides `RangeOps`, `GeometricOps` and `NetOps` (§201), the prelude carries typed operator traits for the rest
of PostgreSQL's geometric, network, bit-string, multirange, XML and money functions. They are PostgreSQL
only: `to_sql(Dialect::Postgres)` shows the SQL without a connection, and running one on SQLite is
`Error::Unsupported`.

| Trait | Methods | Column types |
|---|---|---|
| `AreaOps`, `LengthOps` | `area`, `shape_length` | `box`/`path`/`circle`; `lseg`/`path` |
| `CenterOps`, `CircleOps`, `BoxOps` | `center`; `radius`, `diameter`; `width`, `height` | `circle`/`box`; `circle`; `box` |
| `PathOps`, `VertexOps` | `is_closed`, `is_open`; `npoints` | `path`; `path`/`polygon` |
| `ShapeRelations`, `LineRelations` | `intersects`, `strictly_left_of`, `strictly_right_of`, `same_as`, `translated_by`; `parallel`, `perpendicular` | any geometric type; `lseg`/`line` |
| `NetFuncs`, `MacOps` | `strictly_within`, `strictly_holds`, `family`, `masklen`, `host_text`, `abbrev`, `network`, `netmask`, `hostmask`, `plus`, `minus`, `diff`; `trunc`, `bit_and`, `bit_or`, `bit_not` | `inet`/`cidr`; `macaddr` |
| `BitOps` | `bit_and`, `bit_or`, `shift_right`, `concat_bits`, `bit_length`, `bit_count`, `get_bit`, `set_bit`, .. | `bit`/`bit varying` |
| `MultirangeOps` | `contains`, `contains_range`, `contains_value`, `contained_by`, `overlaps`, `overlaps_range`, .. | `PgMultirange<T>` |
| `XmlOps`, `XmlText` | `xpath_exists`, `xpath`; `is_well_formed_xml` | `xml`; `text` |
| `MoneyOps` | `plus`, `minus`, `times`, `divided_by`, `ratio`, `cash_words` | `money` |

Each method returns a typed expression (`Expr`) or a condition (`Cond`), so the result goes into `filter`,
`select` or `order_by` like any column. `translated_by` takes a `Point`; `ratio` is `money / money` as a
double, `divided_by` is `money / f64` as `money`.

`RangePointOps`, on every `PgRange<T>` column, is the half of the range operators that names the
range's *element*. `contains_value(v)` is `range @> v` (the value lies in the range), and `lower_bound()` /
`upper_bound()` are `lower(range)` / `upper(range)`, typed as the element and nullable (an unbounded or empty
range has no bound). `RangeOps` (§201) compares a range with a range.

```rust
# use loco_orm::{prelude::*, Dialect};
# use loco_orm::pg::*;
# #[model(table = "spans")]
# pub struct Span { pub id: Id<Span>, pub r: Option<PgRange<i32>> }
# fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
let q = Span::query().filter(Span::r.contains_value(5));
let sql = q.select(Span::id).to_sql(Dialect::Postgres)?;
assert!(sql.contains("@>"), "{sql}");

let q = Span::query().order_by(Span::r.lower_bound().asc());
let sql = q.select(Span::id).to_sql(Dialect::Postgres)?;
assert!(sql.contains("lower("), "{sql}");
# Ok(())
# }
```

```rust
# use loco_orm::{prelude::*, Dialect};
# use loco_orm::pg::*;
# #[model(table = "shapes")]
# pub struct Shape {
#     pub id: Id<Shape>,
#     pub circle: Option<Circle>,
#     pub frame: Option<Box2D>,
#     pub route: Option<Path>,
#     pub edge: Option<LSeg>,
#     pub axis: Option<Line>,
#     pub ip: Option<Inet>,
#     pub mac: Option<MacAddr>,
#     pub flags: Option<BitString>,
#     pub doc: Option<Xml>,
#     pub note: Option<String>,
#     pub hours: Option<PgMultirange<i32>>,
#     pub price: Option<Money>,
# }
# fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
// Geometry: sizes, centres, paths and relations.
let q = Shape::query().select((
    Shape::frame.area(), Shape::route.shape_length(), Shape::circle.diameter(),
    Shape::frame.height(), Shape::frame.center(), Shape::route.npoints(),
)).filter(Shape::route.is_closed());
let text = q.to_sql(Dialect::Postgres)?;
assert!(text.contains("area(") && text.contains("height(") && text.contains("isclosed("));

let origin_shift = "(1,1)".parse::<Point>()?;
let q = Shape::query().filter(
    Shape::frame.translated_by(origin_shift).same_as("(0,0),(1,1)".parse::<Box2D>()?),
);
assert!(q.to_sql(Dialect::Postgres)?.contains("~="));

let q = Shape::query().filter(Shape::edge.perpendicular("[(0,0),(1,0)]".parse::<LSeg>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains("?-|"));

// Network: text forms, strictly-inside tests and address arithmetic.
let q = Shape::query().select((
    Shape::ip.masklen(), Shape::ip.host_text(), Shape::ip.abbrev(),
    Shape::ip.netmask(), Shape::ip.hostmask(),
)).filter(Shape::ip.strictly_holds("10.0.0.1".parse::<Inet>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains("masklen("));
let q = Shape::query().select(Shape::ip.diff("10.0.0.1".parse::<Inet>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains(" - "));

// Bit strings: `||` and `set_bit`.
let q = Shape::query().select((
    Shape::flags.concat_bits("101".parse::<BitString>()?), Shape::flags.set_bit(0, 1),
));
assert!(q.to_sql(Dialect::Postgres)?.contains("set_bit("));

// Multiranges: a range member rather than a whole multirange.
let q = Shape::query()
    .filter(Shape::hours.contains_range(PgRange::from(1..3)))
    .filter(Shape::hours.overlaps_range(PgRange::from(2..9)));
let text = q.to_sql(Dialect::Postgres)?;
assert!(text.contains("@>") && text.contains("&&"));

// XML, MAC addresses and money.
let q = Shape::query()
    .filter(Shape::doc.xpath_exists("/a/b"))
    .filter(Shape::note.is_well_formed_xml());
assert!(q.to_sql(Dialect::Postgres)?.contains("xpath_exists("));
let q = Shape::query().select((Shape::mac.trunc(), Shape::price.divided_by(4.0)));
assert!(q.to_sql(Dialect::Postgres)?.contains("trunc("));
# Ok(()) }
```

## 501. Infinity strings (D1825)

`Infinitable<T>` implements `FromStr`: `"infinity"` and `"-infinity"` (any case) become the infinities and
anything else parses as `T`, which is Rails' string cast on a date or datetime column. Floats take
`"Infinity"`, `"-Infinity"` and `"NaN"` through `str::parse::<f64>()`. `timestamp` and `timestamptz` columns
(`Infinitable<NaiveDateTime>`, `Infinitable<Timestamp>`) round trip, filter and `update_all` like dates.

## 502. Money casts, network dirty tracking (D1826, D791)

`Money::cast("$12.345.678,12")` is Rails' money string cast: either decimal mark, `$`, a leading `-` or
parentheses for a negative amount, and zero for anything else. It runs in linear time, so a hostile
`"$,,,,,.11!"` costs nothing. `Cidr`/`Inet`/`MacAddr` parse once, so re-assigning the same address in another
spelling or case is not a change, while a changed prefix is.

## §503 PostgreSQL index operator classes

```rust,ignore
s.add_index("things", ["name"]).opclass("name", "text_pattern_ops");
// CREATE INDEX ... ON "things" ("name" text_pattern_ops)
```

`opclass(column, class)` is Rails' `opclass: { name: :text_pattern_ops }`. Reflection (`schema().indexes`)
reads the class back from `pg_opclass` and reports only non-default ones, and `dump_schema` writes
`.opclass("name", "text_pattern_ops")`. SQLite has no operator classes, so the option is ignored there.


## 500. Time-zone-aware attributes (XG, D1838)

`loco_orm::rails_time::Zone` is Rails' `Time.zone` as a value (no ambient zone). The database keeps the UTC
instant; the zone converts at the edges, as `time_zone_aware_attributes` does.

```rust
use loco_orm::rails_time::Zone;
let pacific = Zone::named("America/Los_Angeles")?;
let stored = pacific.parse("2016-07-01 10:15:00")?;            // assign: read in the zone, 17:15 UTC
assert_eq!(pacific.local(stored).to_rfc3339(), "2016-07-01T10:15:00-07:00"); // read: shown in the zone
# Ok::<(), loco_orm::rails_time::ZoneError>(())
```

`parse` follows `Time.zone.parse`: a string with its own offset keeps it; a wall time that happens twice is the
earlier one and one that never happens moves on by the gap. Names are IANA. Tested on SQLite and PostgreSQL (scalar and
`timestamptz[]`) in `tests/d1838_time_zone.rs`.

## 520. Numericality options and the order of validation errors (XF, D1850)

`numericality(..)` takes Rails' options: `greater_than`, `greater_than_or_equal_to`, `equal_to`, `less_than`,
`less_than_or_equal_to`, `other_than`, `odd`, `even`, `only_integer`, `allow_nil` and `message = ".."`. Each
failing option adds its own error, in the order written, with Rails' error type (`greater_than`, `less_than`,
`equal_to`, `other_than`, `odd`, `even`, `not_an_integer`) and text (`Age must be greater than 17`). `allow_nil`
skips a `None`; without it a NULL is `not_a_number`.

```rust,ignore
#[validate(numericality(greater_than = 17, less_than = 120, allow_nil))]
pub age: Option<i32>,
```

Errors are listed in declaration order, as Rails lists them: a `unique` failure appears where its rule stands among
the other rules of the model, not after all of them. `errors.details()` and `errors.full_messages()` therefore
match Rails' `errors.details` and `errors.full_messages` entry for entry. A `belongs_to(.., required)` whose key is
implicit (`owner_id`) is checked; its error type is `blank` and its text `must exist`, as Rails' `required`
(`validates_presence_of`, `message: :required`).

`loco-orm/tests/xf_validations.rs` runs this page on SQLite and Postgres.

## 521. Another stored text for a variant: `#[also("..")]` (XF, D1872)

Rails maps a stored `type` to a class with `find_sti_class`, so a table can hold names the class family no longer writes (`Legacy` rows that are cars).
A `#[db_enum]` variant takes `#[also("Legacy")]` (any number of them): that text reads as the variant and is never written. A subtype's query
still filters on the primary text only, as Rails' `type IN (sti_name, ..)` does.

```rust,ignore
#[db_enum]
pub enum Kind {
    #[stored("Car")]
    #[also("Legacy")]
    Car,
    #[stored("Lorry")]
    Truck,
}
```

`loco-orm/tests/xf_db_enum_also.rs` runs this page on SQLite and Postgres.

## 530. The column cache: `columns_hash`, `reset_column_information`, dump (XG, D1906)

`db.columns_hash("items")` (Rails `schema_cache.columns_hash`) reads a table's columns once and keeps them: name, SQL type, nullability, default text, primary-key flag. `db.column_names("items")` is the names. A column added behind the cache's back (`ALTER TABLE .. ADD COLUMN` through `raw::execute`) does not show until `db.reset_column_information("items")` (Rails `Model.reset_column_information`) or `db.clear_schema_cache()`. A migration run through `Migrator::up` clears the whole cache, as `db:migrate` does.

`db.add_all_to_schema_cache().await?` reads every table (what Rails' `dump_to` does first); `db.dump_schema_cache()` then holds the columns beside the indexes and defaults, and `load_schema_cache` on a fresh pool answers `column_names` for those tables without a statement. `#[model(ignored_columns = ["secret"])]` leaves `secret` out of `Model::COLUMNS`, of the read SQL (columns are listed, not `*`) and of an INSERT, as in Rails; `Model::IGNORED_COLUMN_NAMES` lists them.

`loco-orm-corpus/apps/schemacache` runs all of it against ActiveRecord on SQLite and Postgres (0 differences); `loco-orm/tests/d1906_columns_hash.rs` pins the API.

## 531. Association extensions through the proxy, `size` of any collection (XG, D1927)

A `has_many :posts do def recent .. end` block is a trait implemented for the proxy of that one relation, `HasManyOf<'_, author::posts>`; `self.owner()` is Rails' `proxy_association.owner` and `self.query()` the scoped collection. `collection.size` is `size(db)` for every `has_many`: the owner's counter column when the relation has `counter_cache` and the column holds a number, a `COUNT` otherwise. An owner-reading scope (`scope_with = |q, author| q.filter(raw::condition("views > ?").bind(author.threshold))`) renders `(views > 5)` as Rails' `->(author) { where("views > ?", ..) }` does. `loco-orm-corpus/apps/assocext` runs it against ActiveRecord on SQLite and Postgres (0 differences); `tests/d1927_assoc_ext.rs` pins `size` and `owner`.

## 515. Lossy plaintext, SQLite pragma values (XB, D1833)

`Encrypted::<S>::from_utf8_lossy(bytes)` builds an encrypted value from bytes that may not be UTF-8:
invalid sequences become `U+FFFD` before the value is encrypted, which is Rails'
`forced_encoding_for_deterministic_encryption` (`"Hello \x93\xfa".b` reads back as `"Hello ��"`).
Rust strings carry no encoding tag, so keeping or forcing a tag has no counterpart.

```rust,ignore
let book = Book::new()
    .name(Some(Encrypted::<Det>::from_utf8_lossy(b"Hello \x93\xfa")))
    .create(&db)
    .await?;
```

`ConnectOptions::pragma` checks the values Rails' `SQLite3::Pragmas` setters refuse: `journal_mode` must be
one of `delete`, `truncate`, `persist`, `memory`, `wal`, `off` (`unrecognized journal_mode false`),
`synchronous` one of `off`, `normal`, `full`, `extra`, `0`..`3`, and `journal_size_limit`, `mmap_size`
and `cache_size` an integer. Anything else is `Error::Configuration` when the pool opens.

Every `#[db_enum]` also names its variants by label (Rails' enum keys): `EnumLabels::LABELS`, `State::Archived.label()` is
`"archived"`, `State::from_label("archived")`. A text or native enum's label is its stored text; an integer or float enum's is the
`snake_case` variant name. `validate::enum_label::<Review>(Some("bogus"))` is `validate: true`: `Err(ErrorKind::Inclusion)` for text that
names no variant, where Rails' plain assignment raises `ArgumentError` (`from_label` returning `None`).

`expr::avg_distinct_decimal(col)` is `distinct.average(:col)` of an integer or decimal column as a `Decimal` (`avg_decimal` without
`distinct`). A SQLite `REAL` read as a `Decimal` keeps 16 significant digits, truncated, like Ruby's `Float#to_d`.

`ExplainOptions` is Rails' `relation.explain(:analyze, :buffers)` / `explain("FORMAT JSON")`: `ExplainOptions::new().analyze().buffers()`, `.json()` or `.word("COSTS OFF")`.
`Query::explain_with(db, &options)` sends `EXPLAIN (ANALYZE, BUFFERS) <sql>` on PostgreSQL and ignores the options on SQLite (Rails' SQLite adapter does too: `EXPLAIN for:`). For a read that
sends several statements (`with(..)`, `count`, `first`), collect them on a registry and `explain_collected_with(&registry, db, &options)` writes one `EXPLAIN` entry per statement.

A `#[column(generated)]` field keeps the value the record was loaded with when it is updated (Rails shows the new generated value only after `reload`), and after an insert it reads NULL on SQLite
(Rails' SQLite adapter does not read it back); PostgreSQL returns it. `Model::find` reads the current value.

On SQLite a `Time` column is stored as Rails writes it, `2000-01-01 12:34:56.789000` (no fraction when the microseconds are zero), so a database both ORMs share reads the same; a bare `12:34:56` written earlier still reads.

`Model::new_from(&record).title("Copy")` changes a required column of the copy (a later setter replaces the copied value). A model with a `#[lock_version]` column starts a new record at version 0, as Rails'
`column_defaults` does. `becomes_as_changes` also works from a base row whose discriminator is NULL (`kind_change` reads `(None, Some(kind))`).

An aggregate over a limited relation follows Rails: `limit(n)` for n above zero still aggregates every row, but `limit(0)` or any `offset` leaves no row, so `sum` is zero and `maximum`, `minimum` and `average` are `None`. `count` is different: it counts the limited relation (a subquery). Keyset pages are an ordinary `filter(id.gt(last)).order_by(id).limit(n)`; `in_batches(of)` takes `.start`, `.finish` and `.order(BatchOrder::Desc)`, and a limit on the query bounds the total.

## 514. A ledger of text versions (XA, D1832)

`SchemaMigration` is Rails' `ActiveRecord::SchemaMigration`: the `schema_migrations` table as
`version varchar NOT NULL PRIMARY KEY`. It is a value; every call takes the executor, so a caller can create the
table and write a version inside its own transaction and have both roll back with it. The `Migrator` keeps its own
numeric ledger; use this one for tools that read or write versions as text.

```rust,ignore
use loco_orm::migrate::SchemaMigration;

let ledger = SchemaMigration::new();
let tx = db.begin().await?;
ledger.create_table(&tx).await?;
assert_eq!(ledger.create_version(&tx, "foo").await?, "foo");
tx.rollback().await?;                        // the table goes with it
assert!(!ledger.table_exists(&db).await?);
```


## 503. Association corpus findings: guild, estate, archive (XI, D1841)

Three corpus apps (`guild`, `estate`, `archive`, 53 steps in all) run ActiveRecord and Loco on the same database and agree on
SQLite and PostgreSQL. What they added:

- **A self-referential relation in `exists`, `missing`, `any`.** `Member::filter(Member::apprentices.missing())` (Rails
  `Member.where.missing(:apprentices)`) reads the target as `members_1` in the correlated subquery, so the outer row keeps
  the table's own name; a condition written on the target, `Person::reports.any(Person::level.eq(1))`, follows the alias
  (`tests/xi_self_exists.rs`).
- **`has_one` assignment of a new row.** `owner.assoc(Owner::badge).set_new(Badge::new().title("x"), db)` is
  `owner.badge = Badge.new(..)`: the old target leaves as `dependent` says, then the new row is inserted, so a unique index
  on the key does not refuse the swap. `create` is `create_badge` (save first). A database error from `create` comes back
  as itself, also on PostgreSQL (`tests/xi_has_one_assign.rs`).
- **`destroyed_by_association`.** True for the owner's own `dependent: :destroy` and a `has_one` removal; a has_many
  collection `destroy`, `destroy_all`, `replace_with` is a plain destroy (`tests/xi_destroyed_by_assoc.rs`).
- **`find_each` and `find_in_batches` with loaded relations.** `Document::query().with(Document::reviews).find_each(500, db,
  async |doc| ..)` hands over the loaded value, one preload per batch, as Rails' `includes(..).find_each`
  (`tests/xi_find_each_includes.rs`).
- **The `strict_loading` option of an association** (section 353): refuses the lazy read of that association, marks
  nothing (`tests/xi_strict_assoc_option.rs`).
