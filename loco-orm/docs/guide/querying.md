# Querying

Maps to the Rails guide *Active Record Query Interface*, section by section.
Examples use the bookstore models of
[basics, section 3](basics.md#3-creating-models); hidden lines are explained there.

**Contents**

- [1. What the query interface is](#1-what-the-query-interface-is)
- [2. Retrieving records](#2-retrieving-records)
- [3. Conditions](#3-conditions)
- [4. Ordering](#4-ordering)
- [5. Selecting specific fields](#5-selecting-specific-fields)
- [6. Limit and offset](#6-limit-and-offset)
- [7. Grouping](#7-grouping)
- [8. Having](#8-having)
- [9. Overriding conditions](#9-overriding-conditions)
- [10. Null relation](#10-null-relation)
- [11. Read-only records](#11-read-only-records)
- [12. Locking records for update](#12-locking-records-for-update)
- [13. Joining tables](#13-joining-tables)
- [15. Scopes](#15-scopes)
- [16. Dynamic finders](#16-dynamic-finders)
- [18. Method chaining](#18-method-chaining)
- [20. Finding by SQL](#20-finding-by-sql)
- [21. Existence of records](#21-existence-of-records)
- [22. Calculations](#22-calculations)
- [23. Running EXPLAIN](#23-running-explain)
- [24. Set operations and common table expressions](#24-set-operations-and-common-table-expressions)
- [25. CASE and concatenation](#25-case-and-concatenation)
- [26. Bitwise operators](#26-bitwise-operators)
- [29. Updating and deleting a limited set](#29-updating-and-deleting-a-limited-set)
- [31. Table aliases and self-joins](#31-table-aliases-and-self-joins)
- [32. A select as one value, and a select with no table](#32-a-select-as-one-value-and-a-select-with-no-table)
- [33. Comparing an integer with a double](#33-comparing-an-integer-with-a-double)
- [36. Distinct aggregates](#36-distinct-aggregates)
- [37. Exact averages](#37-exact-averages)
- [38. The nth row](#38-the-nth-row)
- [39. Is there a row past the offset?](#39-is-there-a-row-past-the-offset)
- [41. Checking a record before it is written](#41-checking-a-record-before-it-is-written)
- [50. Default scope, `unscoped` and `unscope`](#50-default-scope-unscoped-and-unscope)
- [54. Merging queries](#54-merging-queries)
- [55. The query cache](#55-the-query-cache)
- [65. Batches as relations, and queries that load in the background](#65-batches-as-relations-and-queries-that-load-in-the-background)
- [73. Finding several rows by key: `find_many`](#73-finding-several-rows-by-key-find_many)
- [75. Relation state: `size`, `many`, `load`](#75-relation-state-size-many-load)
- [76. Finder and calculation recipes](#76-finder-and-calculation-recipes)
- [77. Composing relations: `or`, `merge`, `unscope`, `abs`](#77-composing-relations-or-merge-unscope-abs)
- [83. Finder recipes: self-joins, raw finders, membership](#83-finder-recipes-self-joins-raw-finders-membership)
- [84. `relations_test` remainder](#84-relations_test-remainder)
- [92. A table the chain reads twice](#92-a-table-the-chain-reads-twice)
- [95. `unscope` of annotations and grouping, `HAVING` on a plain query](#95-unscope-of-annotations-and-grouping-having-on-a-plain-query)
- [97. Scoped relations under an alias, and a relation joined twice](#97-scoped-relations-under-an-alias-and-a-relation-joined-twice)
- [100. A model, then the columns the statement added](#100-a-model-then-the-columns-the-statement-added)
- [106. A scope that reorders](#106-a-scope-that-reorders)
- [117. Default scopes, `create_with`, `rewhere`, `unscope` and `extending`](#117-default-scopes-create_with-rewhere-unscope-and-extending)
- [129. Batches ordered per column, `explain`, a join inside `from_query`](#129-batches-ordered-per-column-explain-a-join-inside-from_query)
- [134. Default loads and default joins](#134-default-loads-and-default-joins)
- [166. Date parts, `extract`](#166-date-parts-extract)
- [167. `CUBE`, `ROLLUP` and `GROUPING SETS`](#167-cube-rollup-and-grouping-sets)
- [169. A scope that narrows the select list, `reselect` and `merge_select`](#169-a-scope-that-narrows-the-select-list-reselect-and-merge_select)
- [170. Lateral joins, `join_lateral`](#170-lateral-joins-join_lateral)
- [171. Named windows](#171-named-windows)
- [175. Case arms, grouping elements, row comparison and the rest of the expression kit](#175-case-arms-grouping-elements-row-comparison-and-the-rest-of-the-expression-kit)
- [177. The date of a timestamp, `date`](#177-the-date-of-a-timestamp-date)
- [179. Left join a subquery, read its column without `Option`](#179-left-join-a-subquery-read-its-column-without-option)
- [180. Cast to a decimal](#180-cast-to-a-decimal)
- [188. Days between two dates, `days_between`](#188-days-between-two-dates-days_between)
- [189. Trees, `descendants_of` and `ancestors_of`](#189-trees-descendants_of-and-ancestors_of)
- [190. Blank-padded `char` columns, `char = N`](#190-blank-padded-char-columns-char--n)
- [209. Generate a day series with a recursive CTE](#209-generate-a-day-series-with-a-recursive-cte)
- [232. Ordering groups, and the model-level shortcuts](#232-ordering-groups-and-the-model-level-shortcuts)
- [233. Date arithmetic](#233-date-arithmetic)
- [234. Rounding a `Decimal`](#234-rounding-a-decimal)
- [235. Joining back to the table you started from](#235-joining-back-to-the-table-you-started-from)
- [330. A row stream over a driver cursor, `stream(db)`](#330-a-row-stream-over-a-driver-cursor-streamdb)
- [355. A `default_scope` that joins, and joining to a scoped model](#355-a-default_scope-that-joins-and-joining-to-a-scoped-model)
- [401. Event-sourced projections: windows, causation chains, buckets](#401-event-sourced-projections-windows-causation-chains-buckets)
- [410. Row-value ordering, the keyset predicate](#410-row-value-ordering-the-keyset-predicate)
- [411. Numeric promotion: decimal × integer, and integers of different widths](#411-numeric-promotion-decimal--integer-and-integers-of-different-widths)
- [412. The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64`](#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64)
- [413. Mixed integer widths in arithmetic, decimal and `f64` literals](#413-mixed-integer-widths-in-arithmetic-decimal-and-f64-literals)
- [426. `#[cte]`: a common table as a type](#426-cte-a-common-table-as-a-type)
- [430. Raw statements: an empty read keeps its columns, `exec_query`, `insert`](#430-raw-statements-an-empty-read-keeps-its-columns-exec_query-insert)
- [437. `columns_for_distinct`](#437-columns_for_distinct)
- [438. `distinct_on`](#438-distinct_on)
- [510. DISTINCT with ORDER BY on another column](#510-distinct-with-order-by-on-another-column)
- [513. Times with an offset](#513-times-with-an-offset)
- [548. Partial records: the key, `read`, `present`, and Rails' message](#548-partial-records-the-key-read-present-and-rails-message)
- [555. Promises chained with `then`](#555-promises-chained-with-then)
- [563. Grouped `offset` and calculations over joins and eager loads](#563-grouped-offset-and-calculations-over-joins-and-eager-loads)
- [580. Names of bulk-write statements](#580-names-of-bulk-write-statements)
- [581. Time zones: `Time.zone`, `TimeWithZone` and zone-aware columns](#581-time-zones-timezone-timewithzone-and-zone-aware-columns)
- [583. A relation scope that preloads, and grouped hop-by-hop preloads](#583-a-relation-scope-that-preloads-and-grouped-hop-by-hop-preloads)
- [582. SQL text where the typed builders have no spelling](#582-sql-text-where-the-typed-builders-have-no-spelling)
- [595. Reference: the remaining public names](#595-reference-the-remaining-public-names)

## 1. What the query interface is

A query is a value of type `Query<Book>`. It is built by chaining methods, costs
nothing until a terminal method (`all`, `first`, `sole`, `count`, …) is awaited with
an executor, and can be cloned, stored, passed to functions, or used as a subquery.

| Rails | Loco |
|---|---|
| `where` | `filter` |
| `where.not`, `or`, `and` | `!`, `\|`, `&` on conditions |
| `order`, `reorder` | `order`, `reorder` |
| `reverse_order` | `reverse_order` |
| `limit`, `offset` | `limit`, `offset` |
| `select`, `pluck`, `pick` | `select(..)` + `all` / `first`, or `pluck(..)` / `pick(..)` |
| `group`, `having` | `group`, `having` |
| `joins`, `left_outer_joins` | `joins`, `left_joins`, `join_on`, `left_join_on` |
| `includes`, `preload`, `eager_load` | `includes`, `preload`, `eager_load` |
| `distinct` | `distinct` |
| `lock` | `lock`, `for_no_key_update`, `for_share`, `for_key_share`, then `skip_locked` / `nowait` ([section 12.2](#122-pessimistic-locking)) |
| `where(id: Model.select(..))`, `where.exists` | `in_query`, `not_in_query`, `exists`, `not_exists` ([section 3.6](#36-lists-and-subqueries)) |
| `Arel` `union`, `intersect`, `except`; `with`, `with_recursive` | `union`, `union_all`, `intersect`, `except`, `cte`, `recursive_cte`, `with_cte` ([section 24](#24-set-operations-and-common-table-expressions)) |
| `to_sql` | `to_sql(dialect)` ([section 18](#18-method-chaining)) |
| `none` | `Book::none()` |
| `find_each`, `find_in_batches`, `in_batches` | `find_each`, `find_in_batches`, `in_batches` ([section 2.2](#22-many-records-in-batches)) |
| `unscope` | `unscope(Clause::Where)`, `unscope(Note::archived)` ([section 117](#117-default-scopes-create_with-rewhere-unscope-and-extending)); `only([Clause::Where, ..])`, `rewhere(cond)`, `regroup(keys)` ([section 9](#9-overriding-conditions), [section 117](#117-default-scopes-create_with-rewhere-unscope-and-extending)) |
| `readonly` | `Query::readonly()`, rows come back as `Readonly<M>` ([section 11](#11-read-only-records), [writes, section 119](writes.md#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait)) |
| `extending` | `query.extending::<Ext>()` records an `Extension` marker; the methods are an extension trait the application implements for `Query<M>` ([section 117](#117-default-scopes-create_with-rewhere-unscope-and-extending)) |
| dynamic finders (`find_by_name`) | not provided (see [section 16](#16-dynamic-finders)) |

## 2. Retrieving records

### 2.1 A single record

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// find: by primary key; Err(Error::NotFound) when there is no such row.
let customer: Customer = Customer::find(10).on(db).await?;

// find_many: every key must exist; rows come back in the order of the keys.
let some: Vec<Customer> = Customer::find_many([4, 1, 10]).on(db).await?;

// first / last: Option. Ordered by primary key unless the query has an order.
let first: Option<Customer> = Customer::first().on(db).await?;
let newest: Option<Customer> = Customer::query().order(Customer::created_at).last().on(db).await?;

// find_by: any one row matching a condition (Rails `where(..).take`: LIMIT 1, no ORDER BY).
let lifo: Option<Customer> = Customer::find_by(Customer::first_name.eq("Lifo")).on(db).await?;

// sole: exactly one row, or Err(NotFound) / Err(MultipleRows).
let by_email: Customer = Customer::filter(Customer::email.eq("lifo@example.com")).sole().on(db).await?;
// find_sole_by: the same, with the condition as an argument.
let by_name: Customer = Customer::query().find_sole_by(Customer::first_name.eq("Lifo")).on(db).await?;

// required: the bang. Option becomes Err(Error::NotFound) naming the model.
let ryan: Customer = Customer::find_by(Customer::first_name.eq("Ryan")).on(db).await.required()?;
# let _ = (customer, some, first, newest, lifo, by_email, by_name, ryan);
# Ok(()) }
```

`find` returns `Err(NotFound)` because asking for a key that does not exist is
nearly always a bug or a 404; `find_by`, `first` and `last` return `Option` because
not finding is an ordinary outcome. `.required()` is the one spelling of Rails'
`!` variants: it works on every `Result<Option<_>>` the ORM returns, including
loaded rows, so `find_by!` is `find_by(..).on(db).await.required()?` and `first!` is
`first().on(db).await.required()?` (or `first_or_fail().on(db)` on a query).

Every terminal exists both on a query and on the model, with the same name and
result: `all`, `first`, `last`, `sole`, `find_by`, `count`, `exists`, `paginate` on
both, and for a model with a primary key `find`, `find_many` and `ids`.
`Customer::first().on(db)` is `Customer::query().first().on(db)`, and
`Customer::filter(..).find_by(cond).on(db)` is `find_by` narrowed by a query.
`find_many` takes any iterator of keys: an array, a `Vec`, or `ids.iter().copied()`.

Rails `take` (any row, no order added) is `.take().on(db)` on a query, `LIMIT 1` with no `ORDER BY`, and `take!` is
`.take_or_fail().on(db)` (`Error::NotFound` when no row matches).

Composite keys are tuples: `Tagging::find((book, tag)).on(db)` is `WHERE book_id = .. AND
tag_id = ..` and returns `Err(NotFound)` for a missing pair, as a single key does ([models-and-types, section 89](models-and-types.md#89-composite-primary-keys) and
[basics, section 20](basics.md#20-composite-keys-in-conditions) declare a composite-key model and run `find`, `find_many` and `filter_keys`).

### 2.2 Many records in batches

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// find_each: one row at a time, in primary-key order, 1000 rows per statement unless `batch_size` says otherwise.
Customer::filter(Customer::orders_count.gt(0))
    .find_each(async |customer| {
        println!("{}", customer.email);
        Ok(())
    }).on(db)
    .await?;
// find_in_batches: the same walk, the block gets the whole batch.
Customer::query()
    .batch_size(500).find_in_batches(async |customers| {
        println!("{} customers", customers.len());
        Ok(())
    }).on(db)
    .await?;
# Ok(()) }
```

`find_each` and `find_in_batches` walk the table by primary key, one statement of `batch_size`
rows at a time (Rails' methods of the same names): `find_each` hands the block one record,
`find_in_batches` the whole batch. Between batches the connection is free,
so the block can write. `find_each` answers how many rows it handed over, `find_in_batches` how many batches ran.

The block may read the variables around it. To change one, do it before the future:
`|customer| { emails.push(customer.email); async { Ok(()) } }`. The same with a batch:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<()> {
let mut all = Vec::new();
Customer::query()
    .find_in_batches(|customers| {
        all.extend(customers);
        async { Ok(()) }
    })
    .on(db)
    .await?;
# Ok(()) }
```

`async |customers| { all.extend(customers); .. }` does not compile: the future would keep `all` borrowed.

`stream(db)` is the other tool: one statement, read row by row, for exports that must not hold rows in memory:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let mut rows = Book::query().order(Book::id).stream().on(db).await?;
while let Some(book) = rows.next().await? {
    println!("{},{}", book.isbn, book.title);
}
# Ok(()) }
```

See [section 330](#330-a-row-stream-over-a-driver-cursor-streamdb) for what the cursor holds while it is open.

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
# let _ = q.all().on(db).await?;
# Ok(()) }
```

`eq ne lt le gt ge between in_list not_in_list is_null is_not_null` exist on every
column and expression; `like not_like ilike starts_with ends_with contains` on text
ones. `in_query` and `not_in_query` take a one-column subquery ([section 3.6](#36-lists-and-subqueries)). `val(x)` turns a plain value into an expression, `lower(..)`, `upper(..)`
and `length(..)` wrap a text expression, and `coalesce(expr, fallback)` replaces
NULL: `Book::filter(lower(Book::title).eq("dune"))`. An expression has the type
`Expr<Scope, T, NotNull>` or `Expr<Scope, T, Nullable>`; you rarely write it, since
helpers return `Cond<Book>` or take `impl` arguments. The value must have the column's type:
`Book::year_published.ge("1990")` is a compile error whose first line reads
*column `book::__names::year_published` is `i32`; it cannot be compared with `&str`*.

Values are always bound parameters. There is no string-interpolated condition to
get wrong, so the Rails guide's warning about SQL injection in `where("… #{x}")`
has no counterpart.

### 3.2 NULL

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let untitled = Author::filter(Author::title.is_null()).all().on(db).await?;
let titled = Author::filter(Author::title.is_not_null()).all().on(db).await?;
let doctors = Author::filter(Author::title.eq("Dr.")).all().on(db).await?;
# let _ = (untitled, titled, doctors);
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, wanted: Option<String>) -> Result<()> {
// A value that may be absent: `is` renders `= ?` or `IS NULL`.
let either = Author::filter(Author::title.is(wanted.as_deref())).all().on(db).await?;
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
let same = Item::filter(Item::note.is_not_distinct_from(note)).all().on(db).await?;
// Everything else, the rows with a NULL note included (`ne` would drop them).
let different = Item::filter(Item::note.is_distinct_from(note)).all().on(db).await?;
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
# let _ = q.all().on(db).await?;
# Ok(()) }
```

`&`, `|` and `!` are Rust's operators, so precedence is Rust's and parentheses mean
what they say.

### 3.4 Optional and dynamic filters

`filter` accepts `Option<Cond<_>>`; `None` adds nothing. Two conditions are combined
with the operators of [section 3.3](#33-and-or-not) and nothing else. A list is folded with
`Cond::all_of(list)` (AND; an empty list is `Cond::always()`) or
`Cond::any_of(list)` (OR; an empty list is `Cond::never()`, so the query matches
nothing and sends no statement).

A chain of `&` or `|` may be of any length. Conditions nested more than 1000 levels deep (`((a | b) & c) | d ..`), and arithmetic more than 250 levels deep, are
`Error::Configuration` when the query runs.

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
let found = Book::filter(Book::title.contains(typed_by_user)).all().on(db).await?;
// A pattern you write yourself keeps its wildcards.
let found = Book::filter(Book::isbn.like("978-1-%")).all().on(db).await?;
# let _ = found;
# Ok(()) }
```

The Rails guide tells the reader to call `sanitize_sql_like`; `starts_with`,
`ends_with` and `contains` do not need it: they compare the text itself, not a pattern.

`like` and `not_like` are the database's own `LIKE`, as in Rails: case-sensitive on
PostgreSQL, ASCII case-insensitive on SQLite. (`contains`, `starts_with` and `ends_with`
are case-sensitive on both.) `ilike` and `not_ilike`
ignore case: `ILIKE` on PostgreSQL, `lower(x) LIKE lower(pattern)` on SQLite, which
folds ASCII letters only (`É` and `é` stay different there). To match a wildcard
character literally inside a pattern you write yourself, name an escape character
with `LikePattern`; it renders `ESCAPE`.

The examples from here to the end of this section, and those of [section 25](#25-case-and-concatenation)–[models-and-types, section 27](models-and-types.md#27-keys-as-integers), use the
models `Shop` and `Item` of `tests/suite_c/grp_m2_q5/q_features.rs`; each one is compiled and
run on both dialects there or in `q2_features.rs` (`guide_*` functions).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, LikePattern};
# async fn guide_like(db: &Db) -> Result<()> {
// Any case: "Tea 100%", "tea_pot", "TEA cup".
let teas = Item::filter(Item::name.ilike("tea%")).all().on(db).await?;
let others = Item::filter(Item::name.not_ilike("tea%")).all().on(db).await?;
// `!%` is a percent sign, the first `%` is a wildcard: names ending in "100%".
let full = Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!')))
    .all().on(db)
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
let customers = Customer::filter(Customer::id.in_list(ids)).all().on(db).await?;
# let _ = customers;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// IN (SELECT …)
let prolific = Book::query()
    .group(Book::author_id)
    .having(count().gt(10))
    .select(Book::author_id);
let authors = Author::filter(Author::id.in_query(prolific)).all().on(db).await?;
// NOT IN (SELECT …)
let unpublished = Author::filter(Author::id.not_in_query(Book::query().select(Book::author_id)))
    .all().on(db)
    .await?;
# let _ = (authors, unpublished);
# Ok(()) }
```

A grouped query takes the conditions, `HAVING`, joins and order of another one over the same model with `merge` (Rails
`Book.group(:author_id).merge(other)`). The key stays: a query grouped by the same key can be merged too, and one that
would change the key is an error when it runs.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let counts = Book::query()
    .group(Book::author_id)
    .merge(Book::filter(Book::id.gt(Id::new(10))))
    .count().on(db)
    .await?;
# let _ = counts;
# Ok(()) }
```

`in_query` and `not_in_query` come from the `InQuery` trait (in the prelude) and
take a `Select` of exactly one column of the left side's type; `Option<T>` columns
are accepted. Selecting two columns, or a column of another type, is a compile
error: *`Select<…>` is not a one-column select of `Id<Author>`*. A subquery that is
known to be empty (`Book::none()`, `limit(0)`) is not sent: `in_query` of it matches nothing and `not_in_query`
matches every row.

A query that can match nothing is not sent, but a `select` of an aggregate over it is: `COUNT(*)` of no rows is a row.

`exists(query)` and `not_exists(query)` take a `Query` or a `Select`. A subquery
that reads a column of the outer query is a *correlated* one and says so with
`correlate::<Outer>()`, which returns a `Correlated` value: it has `filter`, `scalar(expr)` (one value
for the outer row) and no terminals, and its filter may name both tables.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// Authors with at least one out-of-print book: WHERE EXISTS (SELECT 1 FROM books WHERE …)
let has_old = Book::query()
    .correlate::<Author>()
    .filter(Book::author_id.eq(Author::id) & Book::out_of_print.eq(true));
let authors = Author::filter(exists(has_old)).all().on(db).await?;
// An uncorrelated subquery is a `Cond<()>`, which fits any query: every author,
// but only while the books table is empty.
let before_any_books = Author::filter(not_exists(Book::query())).all().on(db).await?;
# let _ = (authors, before_any_books);
# Ok(()) }
```

A correlated subquery over `Author` used inside a query over `Customer` is a compile
error (*`Author` is not part of this query*), as for any other column.

A statement with more values than the driver takes parameters (32766 on SQLite, 65535 on PostgreSQL)
is sent with its lists written out as literals; the call does not change.

## 4. Ordering

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let q = Book::query().order(Book::created_at);                              // ascending
let q = Book::query().order(Book::created_at.desc());
let q = Book::query().order((Book::title.asc(), Book::created_at.desc()));
let q = Author::query().order(Author::title.asc().nulls_last());            // or .nulls_first()
let q = q.order(Author::last_name);                                         // appended
let q = q.reorder(Author::id);                                                 // replaces
# let _ = q.all().on(db).await?;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// ORDER BY id DESC. With no order at all it reverses the primary key; with neither an
// order nor a key it is `Error::IrreversibleOrder` when run (Rails `IrreversibleOrderError`).
let q = Author::query().order(Author::id).reverse_order();
# let _ = q.all().on(db).await?;
# Ok(()) }
```

A fixed order of values (Rails `in_order_of`) is `Query::in_order_of(column, values)`: only
the rows whose column is one of the values, in that order ([writes, section 98](writes.md#98-excluding-in_order_of-and-a-composite-key-bulk-delete)).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let orders = Order::query()
    .in_order_of(Order::status, [OrderStatus::BeingPackaged, OrderStatus::Shipped, OrderStatus::Complete])
    .all().on(db).await?;
# let _ = orders;
# Ok(()) }
```

## 5. Selecting specific fields

`select` changes the result type to exactly what was selected.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let isbns: Vec<String> = Book::query().select(Book::isbn).all().on(db).await?;
let pairs: Vec<(Id<Book>, String)> = Book::query().select((Book::id, Book::title)).all().on(db).await?;
let surnames: Vec<String> = Customer::query().select(Customer::last_name).distinct().all().on(db).await?;
let one: Option<String> = Book::filter(Book::views.gt(1000)).select(Book::title).first().on(db).await?;
# let _ = (isbns, pairs, surnames, one);
# Ok(()) }
```

This is Rails' `select`, and `pluck` and `pick` of a query without `includes` or `eager_load`: `select(..)` has one row per
record there and `pluck` one per joined row. Rails `select(:isbn)` returns `Book`
objects whose other attributes raise `MissingAttributeError` when read; Loco returns
`Vec<String>`.

`pluck(..)` and `pick(..)` are methods of their own too. As in Rails, they read the relations of `includes` through a
`LEFT JOIN`: `Author::query().includes(Author::books).pluck(Author::name)` has a name for each book, and one for an author
without books, and a limit counts the authors. `select` and `preload` join nothing.

For wide rows, name the shape:

A named projection struct, `#[projection(Book)]` with `select_as` ([models-and-types, section 354](models-and-types.md#354-named-rows-deriverow-for-raw-sql-and-projection-with-select_as)):

```rust
use loco_orm::prelude::*;
use loco_orm::guide::bookstore::*;
# fn main() {}

#[projection(Book)]
pub struct BookLine {
    pub id: Id<Book>,
    pub title: String,
    pub price: Decimal,
}

pub async fn lines(db: &Db) -> Result<Vec<BookLine>> {
    Book::query().order(Book::title).select_as::<BookLine>().all().on(db).await
}
```

`#[projection(Book)]` checks at compile time that `Book` has columns `id`, `title`
and `price` of exactly those types.

A select-list entry can be given a name with `as_`, and `order` can then sort by
that name with `aliased`. The name is a column of a model, never a string; usually
that model is a shape written for the rows of the query (nothing needs to be stored
in its table), and the expression must have that column's type.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# fn main() {}
#[model(table_name = "q_shop_totals")]
pub struct ShopTotal {
    #[primary_key]
    pub shop_id: Id<Shop>,
    pub items: i64,
    pub worth: i64,
}

# async fn guide_alias(db: &Db) -> Result<()> {
// `ShopTotal` is a shape model: nothing is stored in it, its columns are names.
let by_worth: Vec<(Id<Shop>, i64, Option<i64>)> = Item::query()
    .group(Item::shop_id)
    .select((
        Item::shop_id,
        count().as_(ShopTotal::items),
        sum(Item::price).as_(ShopTotal::worth),
    ))
    .order(aliased(ShopTotal::worth).desc())
    .all().on(db)
    .await?;
# assert_eq!(by_worth.len(), 2);
# Ok(()) }
```

This renders `COUNT(*) AS "items", … ORDER BY "worth" DESC`. `as_` comes from the
`Alias` trait, which every expression has. Outside a select list an aliased
expression is just the expression; `aliased` is for `order` only, since PostgreSQL
does not let `WHERE` or `HAVING` see a select-list name.

## 6. Limit and offset

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let five = Customer::query().order(Customer::id).limit(5).offset(30).all().on(db).await?;

// Page numbers, with a total.
let page: Page<Book> = Book::query().order(Book::title).paginate(2, 25).on(db).await?;
println!("{} of {} pages, {} books", page.page, page.total_pages, page.total_items);

// A page of DTOs: `map` keeps the page numbers and the total.
let titles: Page<String> = page.map(|book| book.title);
# let _ = (five, titles);
# Ok(()) }
```

Page 0 is page 1 and a page size of 0 is 1 (as kaminari, and as a `?page=0` from a
browser expects), and a page past the end, however large its number, is empty: `paginate`
never answers an error for the numbers it is given. The fields are `items`, `page`, `page_size`, `total_items` and `total_pages`.

Keyset pagination seeks past the last row of the previous page instead of counting
rows to skip, so a row inserted meanwhile does not shift the pages after it:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let newest = Keyset::by((Book::created_at.desc(), Book::id.desc()));
let first = Book::query()
    .keyset(&newest)
    .limit(25)
    .page(|book| (book.created_at, book.id)).on(db)
    .await?;
let second = Book::query()
    .keyset(&newest)
    .after(first.next) // `None` on the last page
    .limit(25)
    .page(|book| (book.created_at, book.id)).on(db)
    .await?;
# let _ = second;
# Ok(()) }
```

`Query::keyset(&keyset)` orders the query by the keyset (any other `order` is replaced; the
filter stays). `after(cursor)` adds "strictly after this row in this order"; the cursor is the
tuple of the terms' values, typed, so `(Timestamp, Id<Book>)` here, and `.after(first.next)`
takes the `Option` as it is. `page(cursor_of)` returns a `KeysetPage { items, next }`: it
reads one row more than the limit to know whether a next page exists, so `next` is `None` on
the last page and a page that ends exactly at the end of the data is not followed by an empty
one. `cursor_of` reads the cursor from a row, and its type is the keyset's, so a column of the
wrong type does not compile. `all()` returns the rows alone. Encode a cursor for a URL with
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
  value `(a, id) < ($1, $2)`: row values cannot mix directions or place NULLs.

`tests/suite_b/grp_a1_au/ar_keyset.rs` snapshots the SQL for both dialects and walks pages of several sizes over
ties and NULLs against the same list sorted in memory, on SQLite and Postgres.

## 7. Grouping

Aggregates need `use loco_orm::sql::*;` (not in the prelude).

`order` and `limit` work on a grouped query, before or after `select`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let busiest: Vec<(OrderStatus, i64)> = Order::query()
    .group(Order::status)
    .order(count().desc())
    .limit(5)
    .select((Order::status, count()))
    .all().on(db).await?;
# let _ = busiest;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let per_status: Vec<(OrderStatus, i64)> = Order::query()
    .group(Order::status)
    .select((Order::status, count()))
    .all().on(db).await?;
# let _ = per_status;
# Ok(()) }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let per_day: Vec<(Date, i64, Option<Decimal>)> = Order::query()
    .group(date(Order::created_at))
    .select((date(Order::created_at), count(), sum(Order::total)))
    .order(date(Order::created_at))
    .all().on(db).await?;
# let _ = per_day;
# Ok(()) }
```

`select` returns the rows. Rails' hash from `group(:status).count` is `count` on the grouped query, and so are
`sum`, `average`, `minimum` and `maximum`:

```rust
# use std::collections::HashMap;
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let per_status: HashMap<OrderStatus, i64> = Order::query().group(Order::status).count().on(db).await?;
# let _ = per_status;
# Ok(()) }
```

In a `select`, `sum` is an `Option` because the sum of no values is `NULL`.

## 8. Having

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let big_spenders: Vec<(Id<Customer>, Option<Decimal>)> = Order::query()
    .group(Order::customer_id)
    .having(sum(Order::total).gt(Decimal::new(200, 0)))   // `having` comes before `select`
    .select((Order::customer_id, sum(Order::total)))
    .all().on(db).await?;
# let _ = big_spenders;
# Ok(()) }
```

`date(expr)` groups by the calendar day, as above:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let big_days: Vec<(Date, Option<Decimal>)> = Order::query()
    .group(date(Order::created_at))
    .having(sum(Order::total).gt(Decimal::new(200, 0)))
    .select((date(Order::created_at), sum(Order::total)))
    .all().on(db).await?;
# let _ = big_days;
# Ok(()) }
```

## 9. Overriding conditions

Rails offers `unscope`, `only`, `reselect`, `reorder`, `reverse_order`, `rewhere`
and `regroup` to take a relation apart after it was built. Loco has all of them:
`unscope(Clause::Where)` and `unscope(Book::out_of_print)` ([section 117](#117-default-scopes-create_with-rewhere-unscope-and-extending)),
`only([Clause::Where, Clause::Order])` keeps the named clauses and drops the others (joins and loads, which are
part of the query's type, stay),
`rewhere(cond)` replaces the conditions on the columns of `cond` ([section 117](#117-default-scopes-create_with-rewhere-unscope-and-extending)) and
`regroup(keys)` replaces the grouping. A query is also a value built by functions, so
the other way is to build it without the part, passing a flag or an `Option` to the
function that builds it.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
fn catalogue(include_out_of_print: bool) -> Query<Book> {
    Book::query()
        .filter((!include_out_of_print).then(|| Book::out_of_print.eq(false)))
        .order(Book::title)
}
```

```rust
# use loco_orm::{prelude::*, Clause, guide::bookstore::*};
# fn run() {
let q = Book::filter(Book::out_of_print.eq(true)).order(Book::title);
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
([writes, section 119](writes.md#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait)). A Loco model is also plain data; changing a field of your copy changes nothing
in the database, and a write is always an explicit `change()…update().on(db)`. To make
writes impossible for a whole piece of code, hand it a replica: `db.replica()` is an
executor on which `create`, `update` and `delete` do not compile.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let rows = Book::query().order(Book::id).readonly().all().on(db).await?;   // Vec<Readonly<Book>>
let title = rows.first().map(|b| b.attribute(Book::title));
# let _ = title;
# Ok(()) }
```

## 12. Locking records for update

### 12.1 Optimistic locking

A model with a `#[lock_version]` field (here `Customer`) checks the version on every
`update`, `touch` and `destroy` (`delete` is Rails' `delete`: no check):

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let c1 = Customer::find(1).on(db).await?;
let c2 = Customer::find(1).on(db).await?;

c1.change().set(Customer::first_name, "Sandra").update().on(db).await?;
let second = c2.change().set(Customer::first_name, "Michael").update().on(db).await;
assert!(matches!(second, Err(Error::Stale { .. })));
# Ok(()) }
```

`Error::Stale { model, key, action }` carries what Rails' `StaleObjectError` does: the model, the key, and
`attempted_action` (`"update"`, `"destroy"` or `"touch"`). `touch`, a changeset `update`,
`Model::counters(..).add(..)` and `update_all` with a setter move `lock_version` (`update_all` with
`.keep_version()`, Rails' string form, and an `update_columns`-style write do not). So do the bulk
writes an association makes: a `has_many` with `dependent = nullify` (on the owner's `destroy` and on
`clear`), the join rows a `through` nullifies, and `cascade`. The `has_one` an owner's `destroy` nullifies keeps its version,
as in Rails.

### 12.2 Pessimistic locking

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, id: Id<Book>) -> Result<()> {
db.transaction(async |tx| {
    let book = Book::filter(Book::id.eq(id)).lock().one().on(tx).await?;
    book.change().set(Book::views, Book::views + 1).update().on(tx).await?;
    Ok(())
}).await?;

// Queue-style claim: take one row nobody else holds.
let claimed = db.transaction(async |tx| {
    Order::filter(Order::status.eq(OrderStatus::BeingPackaged))
        .order(Order::id)
        .limit(1)
        .lock()
        .skip_locked()
        .first().on(tx)
        .await
}).await?;
# let _ = claimed;
# Ok(()) }
```

`lock`, `for_no_key_update`, `for_share` and `for_key_share` turn the query
into a `Locked` query, which has `skip_locked`, `nowait`, `to_sql` and the
row-returning terminals `all`, `first`, `one` and `find` (no `count`, no writes).
With a join the clause is `FOR UPDATE OF books`, locking only the queried table.
On PostgreSQL a lock on a `distinct` query is `Error::Unsupported`. A lock runs on the primary only: passing a
`Replica` is a compile error, *`Replica` cannot take row locks*. SQLite has no
row locks: the clause is left out of the SQL there (a write transaction locks the whole
database), so the same code runs on both. A SQLite transaction takes that lock when it begins (`BEGIN IMMEDIATE`)
unless its options say `deferred()` or name an isolation level; `immediate()` spells the default out, and changes nothing on PostgreSQL.
`transaction_with` takes the options first and the same block as `transaction`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, id: Id<Book>) -> Result<()> {
db.transaction_with(TxOptions::new().immediate(), async |tx| {
    let book = Book::find(id).on(tx).await?;
    book.change().set(Book::views, Book::views + 1).update().on(tx).await?;
    Ok(())
}).await?;
# Ok(()) }
```

### 12.3 Which executors take a statement: `AnyExec`, `PrimaryOnly`, `Locking`

A statement that waits to be awaited is a `Run<F, K>`. The marker `K` says which executors may run it
through `.on(&e)`: `AnyExec` for a read (a `Db`, a transaction or a `Replica`), `PrimaryOnly` for a write
(a primary, or a transaction; a `Replica` is a compile error) and `Locking` for a row-locking read
(`lock()` above). The compiler warns about a statement that is never awaited; for a write that was
silenced with `let _ =`, a debug build also logs a warning (target `loco_orm::unawaited`) with the
place that built it. You rarely write the marker; name it to accept only one kind of statement in a helper:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
use loco_orm::exec::{AnyExec, PrimaryOnly, Run};
# async fn run(db: &Db, id: Id<Book>) -> Result<()> {
fn only_a_read<F>(statement: Run<F, AnyExec>) -> Run<F, AnyExec> { statement }
fn only_a_write<F>(statement: Run<F, PrimaryOnly>) -> Run<F, PrimaryOnly> { statement }

let read = only_a_read(Book::find(id));
let book = read.on(db).await?;
let write = only_a_write(book.change().set(Book::views, Book::views + 1).update());
write.on(db).await?;
# Ok(()) }
```

## 13. Joining tables

### 13.1 Through a relation

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// Books that have at least one published review, each book once.
let books: Vec<Book> = Book::query()
    .joins(Book::reviews)
    .filter(Review::state.eq(ReviewState::Published))
    .distinct()
    .all().on(db).await?;

// Chained: the second relation starts from a model already in the query.
let books: Vec<Book> = Book::query()
    .joins(Book::reviews)
    .joins(Review::customer)
    .filter(Customer::last_name.eq("Smith"))
    .distinct()
    .all().on(db).await?;
# let _ = books;
# Ok(()) }
```

After `joins(Book::reviews)` the columns of `Review` may be used in `filter`,
`order`, `group` and `select`. Using a column of a table that was not joined
is a compile error: *`Customer` is not part of this query (scope `Book`)*.

### 13.2 Left joins

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
// Every customer with their review count, zero included.
let counts: Vec<(Id<Customer>, String, i64)> = Customer::query()
    .left_joins(Customer::reviews)
    .group((Customer::id, Customer::email))
    .select((Customer::id, Customer::email, count_of(Review::id)))
    .all().on(db).await?;

// A column of a left-joined table is an Option in the result.
let latest: Vec<(String, Option<i32>)> = Book::query()
    .left_joins(Book::reviews)
    .select((Book::title, Review::rating))
    .all().on(db).await?;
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
    .all().on(db).await?;
# let _ = same_year;
# Ok(()) }
```

A table joined to itself needs an alias: `alias!(pub Manager = Employee as "managers");`
and `join_as::<Manager, _, _>(Employee::manager_id.eq(Manager::col(Employee::id)))`.
Section 31 has the runnable form.

### 13.4 Conditions on related rows without joining

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# #[model]
# #[has_many(reviews: Review)]
# pub struct Book { pub id: Id<Book>, pub title: String }
# #[model]
# #[belongs_to(book: Book)]
# pub struct Review { pub id: Id<Review>, pub book_id: Id<Book>, pub rating: i32 }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = &memory_db().await;
# create_table::<Book>(db).await?;
# create_table::<Review>(db).await?;
# let book = Book::new().set(Book::title, "Dune").create().on(db).await?;
# let unread = Book::new().set(Book::title, "Emma").create().on(db).await?;
# for rating in [4, 5] {
#     Review::new().set(Review::book_id, book.id).set(Review::rating, rating).create().on(db).await?;
# }
// "Dune" has two reviews, of 4 and 5; "Emma" has none.
// EXISTS: no duplicates, no DISTINCT needed.
let reviewed = Book::filter(Book::reviews.any(Review::rating.ge(4))).all().on(db).await?;
assert_eq!(reviewed.len(), 1);
// Rails `where.missing(:reviews)`: a LEFT OUTER JOIN and `IS NULL`.
let unreviewed = Book::filter(Book::reviews.missing()).all().on(db).await?;
assert_eq!(unreviewed[0].title, "Emma");
// Rails `where.associated(:reviews)`: an INNER JOIN, so the book comes back once per review.
assert_eq!(Book::filter(Book::reviews.exists()).all().on(db).await?.len(), 2);
assert_eq!(Book::filter(Book::reviews.exists()).distinct().all().on(db).await?.len(), 1);
# let _ = unread;
# Ok(()) }
```

`any(cond)` is always an `EXISTS`. `exists()` and `missing()` are the joins Rails writes when they are given to `filter`, alone or
with `&`; under `|` or `!` they are `EXISTS` and `NOT EXISTS`, and each owner appears once.

Over a `has_many … through` chain `missing()` joins the whole chain, as Rails does, so an owner with one dead-end path (a
track with no talks) is missing even if its other paths lead to a row, and it repeats once per dead end unless you add
`distinct`. For "no related row at all" over a chain write `!Conference::talks.exists()`.
(`tests/suite_c/grp_m2_q5/missing_through.rs`.)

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
        q.order(Book::created_at.desc()).limit(20)
    }
}

# async fn run(db: &Db) -> Result<()> {
let books = Book::recent(Book::filter(Book::in_print() & Book::costs_more_than(Decimal::new(20, 0))))
    .all().on(db).await?;
let classics = Book::filter(Book::in_print() | Book::old()).count().on(db).await?;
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
# fn recent(q: Query<Book>) -> Query<Book> { q.order(Book::created_at.desc()).limit(20) }
# async fn run(db: &Db) -> Result<()> {
let books = Book::filter(in_print()).scope(recent).all().on(db).await?;
# let _ = books;
# Ok(()) }
```

Condition scopes compose with `&` and `|` (Rails `merge` and `or`), take arguments
like any function, and work inside relation conditions:
`Author::books.any(Book::in_print())`.

To chain query scopes the Rails way (`Book.available.newest.limit(5)`), mark them
`#[scope]` inside a `#[scopes]` block. Each becomes a static that starts from
`Book::query()` and a method of the generated `BookScopes` trait on the query, so they
chain in any order and mix with the builder. (In a Loco app `Query` is axum's extractor from
`loco_rs::prelude`; write the ORM's query there as `ModelQuery<Book>`.)

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model]
# pub struct Book {
#     pub id: Id<Book>,
#     #[column(default)]
#     pub out_of_print: bool,
#     pub year_published: i32,
#     pub created_at: Timestamp,
# }
#[scopes]
impl Book {
    #[scope]
    pub fn available(q: Query<Book>) -> Query<Book> {
        q.filter(Book::out_of_print.eq(false))
    }
    #[scope]
    pub fn newest(q: Query<Book>) -> Query<Book> {
        q.order(Book::created_at.desc())
    }
    #[scope]
    pub fn published_before(q: Query<Book>, year: i32) -> Query<Book> {
        q.filter(Book::year_published.lt(year))
    }
}

# async fn run(db: &Db) -> Result<()> {
let books = Book::available().newest().limit(5).all().on(db).await?;
let old = Book::query().published_before(1975).available().count().on(db).await?;
# let _ = (books, old);
# Ok(()) }
```

The scope's name is still an associated item, so it cannot share a column's name. A name `Query` has
as a method (`limit`, `distinct`) does not compile either: chained, it would call that method and drop
the scope. Code in
another module imports `BookScopes` to chain (`Book::available()` alone needs nothing).
Apps write `#[scopes(crate = loco_rs::orm)]`, as with `#[model]`.

`Query<Book>` is a query that loads nothing. A model with `default_load`, or one that is
`strict_loading_by_default`, starts its queries from its own load list, and its scopes take and return
`Query<Book, Book, <Book as Model>::DefaultLoads>`; a type alias keeps that short.

`default_scope` and `unscoped`: see [section 50](#50-default-scope-unscoped-and-unscope).

## 16. Dynamic finders

Not provided. `find_by_first_name("Ryan")` is `Customer::find_by(Customer::first_name.eq("Ryan")).on(db)`:
checked by the compiler, and found by "go to definition".

## 18. Method chaining

Each method returns a new query value; nothing runs until a terminal method is
awaited. Chains can therefore be split across functions and reused:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, since: Timestamp) -> Result<()> {
let base = Customer::query()
    .joins(Customer::orders)
    .filter(Order::created_at.gt(since));

let how_many = base.clone().distinct().count().on(db).await?;
let emails: Vec<String> = base.select(Customer::email).distinct().order(Customer::email).all().on(db).await?;
# let _ = (how_many, emails);
# Ok(()) }
```

A query that selects columns is a `Select<Scope, T>` and a grouped one a
`Grouped<Scope>`; both chain the same way.

`to_sql(dialect)` returns the SQL a query, `Select` or `Locked` query would send,
with placeholders, for logs and tests; a query the dialect cannot write is the same `Err` here as
when it runs:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, Dialect};
# fn main() -> Result<()> {
let sql = Book::filter(Book::views.gt(100)).limit(5).to_sql(Dialect::Postgres)?;
assert!(sql.starts_with(r#"SELECT "books"."id", "books"."author_id", "#));
assert!(sql.ends_with(r#" FROM "books" WHERE "books"."views" > $1 LIMIT $2"#));
# Ok(()) }
```

`to_sql_with_binds(dialect)` returns the same text and the values bound to its
placeholders, in order: the pair a statement hook sees when the query runs
([basics, section 11](basics.md#11-connecting), "Watching statements").

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, Dialect, Value};
# fn main() -> Result<()> {
let (sql, binds) = Book::filter(Book::views.gt(100)).limit(5).to_sql_with_binds(Dialect::Sqlite)?;
assert!(sql.ends_with(r#" WHERE "books"."views" > ? LIMIT ?"#));
assert_eq!(binds[1], Value::I64(5));
# Ok(()) }
```

## 20. Finding by SQL

Two verbs, named for what comes back: `raw::query` returns rows, `raw::execute`
returns the number of rows affected ([section 430](#430-raw-statements-an-empty-read-keeps-its-columns-exec_query-insert)
has `raw::exec_query` and `raw::insert`). Both bind parameters and end in a terminal
that takes the executor, like every other call. `bind` takes any column type and also a
`&str` (bound as text). `raw` comes with the prelude, so `raw::query(..)` needs no extra import (it is also
reachable as `loco_orm::raw`).

```rust
# use loco_orm::{prelude::*, raw, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// Rows are read by column name into a model, or by position into a tuple of column types.
let old: Vec<Book> = raw::query::<Book>("SELECT * FROM books WHERE year_published < ?")
    .bind(1950_i32)
    .all().on(db).await?;
let top: Option<(String, i64)> = raw::query(
    "SELECT b.title, SUM(li.quantity) AS sold
       FROM books b JOIN line_items li ON li.book_id = b.id
      GROUP BY b.title ORDER BY sold DESC")
    .first().on(db).await?;
let (total,): (i64,) = raw::query("SELECT COUNT(*) FROM books").one().on(db).await?;

let touched: u64 = raw::execute("UPDATE books SET views = 0 WHERE year_published < ?")
    .bind(1950_i32)
    .run().on(db).await?;
# let _ = (old, top, total, touched);
# Ok(()) }
```

`raw::query(text)` is a `RawQuery` with `bind`, `bind_null` and the terminals `all`,
`first` and `one` (or `sole`); `raw::execute(text)` is a `RawExecute` with `bind`, `bind_null`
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
    .run().on(db)
    .await?;
# let _ = n;
# Ok(()) }
```

A typed row for a raw query, `#[derive(Row)]` with `raw::query::<T>(..)`, is [models-and-types, section 354](models-and-types.md#354-named-rows-deriverow-for-raw-sql-and-projection-with-select_as). The block
below reads the same query into a struct (it shows a raw fragment as well):

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# fn main() {}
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
    .all().on(db).await?;

// A raw fragment inside a typed query.
let odd = Book::filter(raw::condition("books.id % 2 = ?").bind(1_i64)).count().on(db).await?;
# let _ = (rows, odd);
# Ok(()) }
```

A model and a `#[derive(Row)]` struct find their columns by name, as Rails' `find_by_sql` does:

- the order of the columns does not matter, and other columns beside them are not read;
- a column of the struct that the statement did not return is an `Error::Decode` that names it, also when
  its field is an `Option`: NULL would be a value the database never gave. Rails raises
  `MissingAttributeError` when the attribute is read; a struct has every field, so it is an error at once;
- an integer read into a `String` field is written out (`SELECT 7 AS title`);
- names are compared as written (`AS "Title"` is not `title`);
- of two columns with one name the last is read. `SELECT * FROM posts JOIN comments ..` read as a `Post` has
  the id of the comment, in Rails too: select `posts.*`.

A tuple has no names, and reads the columns as they come.

Raw SQL runs on the same executors, binds parameters and returns the same errors. Most escape hatches have `raw` in their name, so a project can count
them; `joins_sql`, `from_text` and the `with_text_cte` family on a query do not.

## 21. Existence of records

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let any = Customer::exists().on(db).await?;
let has_one = Customer::filter(Customer::id.eq(Id::new(1))).exists().on(db).await?;
let named = Customer::filter(Customer::first_name.eq("Ryan")).exists().on(db).await?;
# let _ = (any, has_one, named);
# Ok(()) }
```

`exists` is `SELECT 1 … LIMIT 1`. Rails' `any?` is `exists`; `empty?`, `none?`, `many?`
and `one?` are `is_empty`, `has_none`, `many` and `exactly_one` ([section 75](#75-relation-state-size-many-load)).

## 22. Calculations

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn run(db: &Db) -> Result<()> {
let customers: i64 = Customer::count().on(db).await?;
let with_title: i64 = Author::query().select(count_of(Author::title)).one().on(db).await?;
let surnames: i64 = Customer::query().select(count_distinct(Customer::last_name)).one().on(db).await?;

let (average, lowest, highest, revenue): (Option<f64>, Option<Decimal>, Option<Decimal>, Option<Decimal>) =
    Order::query()
        .select((avg(Order::total), min(Order::total), max(Order::total), sum(Order::total)))
        .one().on(db).await?;
# let _ = (customers, with_title, surnames, average, lowest, highest, revenue);
# Ok(()) }
```

When one number is all you want, the query has Rails' own names. Over no rows `sum`
is zero and the others are `None`, as in Rails, and an `order` on the query is ignored:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = &memory_db().await;
# create_table::<Order>(db).await?;
let revenue: Option<Decimal> = Order::query().sum(Order::total).on(db).await?;
let cheapest: Option<Decimal> = Order::query().minimum(Order::total).on(db).await?;
let priciest: Option<Decimal> = Order::query().maximum(Order::total).on(db).await?;
let mean: Option<f64> = Order::query().average(Order::total).on(db).await?;
// There are no orders yet.
assert_eq!((revenue, cheapest, priciest, mean), (Some(Decimal::ZERO), None, None, None));
# Ok(()) }
```

`average` returns an `f64` (Rails returns a `BigDecimal` for an integer or decimal column); for the exact
value use `avg_decimal` ([section 37](#37-exact-averages)).

As expressions in `select`, several aggregates share one round trip. An aggregate takes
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
    .one().on(db)
    .await?;

// Each item with its price rank inside its shop.
let ranked: Vec<(Id<Shop>, String, i64)> = Item::query()
    .select((
        Item::shop_id,
        Item::name,
        rank().over(
            Window::new()
                .partition_by(Item::shop_id)
                .order(Item::price.desc()),
        ),
    ))
    .all().on(db)
    .await?;

// A running total, and the price of the item before.
let by_id = Window::new().order(Item::id);
let running: Vec<(String, Option<i64>, Option<i32>)> = Item::query()
    .select((
        Item::name,
        sum(Item::price).over(by_id.clone()),
        lag(Item::price).over(by_id),
    ))
    .all().on(db)
    .await?;

// A moving sum over this row and the one before it.
let moving: Vec<Option<i64>> = Item::query()
    .select(
        sum(Item::price).over(
            Window::new()
                .order(Item::id)
                .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
        ),
    )
    .all().on(db)
    .await?;
# assert_eq!((all, unnoted, ranked.len(), running.len(), moving.len()), (5, 2, 5, 5, 5));
# Ok(()) }
```

A `Window` belongs to the query it is used in: `partition_by` and `order` take
what `group` and `order` take, and a column of a table the query does not read
is a compile error. `Window::new()` alone is `OVER ()`, the whole result. A frame is
`Frame::rows`, `Frame::range` or `Frame::groups` between two `Bound`s —
`UnboundedPreceding`, `Preceding(n)`, `CurrentRow`, `Following(n)`,
`UnboundedFollowing`; with an `order` and no frame the databases run from the
start of the partition through the current row. `.filter(..)` comes before
`.over(..)` when both are used. Both dialects render the same SQL. A window function
can be selected and sorted by, but not filtered on: SQL evaluates `WHERE` first, so
filter on it from a CTE or derived table.

## 23. Running EXPLAIN

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = &memory_db().await;
# create_table::<Customer>(db).await?;
# create_table::<Order>(db).await?;
let plan: String = Customer::filter(Customer::id.eq(Id::new(1)))
    .joins(Customer::orders)
    .explain().on(db).await?;
assert!(plan.starts_with("EXPLAIN for: SELECT "));
# Ok(()) }
```

The first line is the statement and its values; the plan below it is the database's own text and differs between
PostgreSQL and SQLite. As in Rails, the query itself is sent first. `explain_with(&options)` takes Rails' `:analyze` and the
rest ([encryption, section 522](encryption.md#522-lossy-plaintext-sqlite-pragma-values)).

## 24. Set operations and common table expressions

Rails reaches the set operations through Arel or SQL strings, and a common table through `with`; here both are typed.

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
let either = classics.clone().union(popular.clone()).order(Book::title).all().on(db).await?;
let both = classics.clone().intersect(popular.clone()).count().on(db).await?;
let only_old = classics.except(popular).all().on(db).await?;
// On selects: the ids of two kinds of author, duplicates kept.
let ids: Vec<Id<Author>> = Book::query()
    .select(Book::author_id)
    .union_all(Review::query().joins(Review::book).select(Book::author_id))
    .all().on(db)
    .await?;
# let _ = (either, both, only_old, ids);
# Ok(()) }
```

A combination used as it stands is the compound statement itself
(`SELECT … UNION SELECT …`); once the result is filtered, ordered or limited it
becomes a derived table (`SELECT … FROM (… UNION …) AS "books" ORDER BY …`).
A side that has its own `order` or `limit` is kept intact (`SELECT * FROM (…)`),
and `a.union(b).intersect(c)` reads left to right on both databases. A set
operation cannot take a bulk `delete_all`/`update_all`, nor a row lock on PostgreSQL; those return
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
#[model(table_name = "author_totals")]
pub struct AuthorTotal {
    #[primary_key]
    pub author_id: Id<Author>,
    pub books: i64,
}

# async fn run(db: &Db) -> Result<()> {
let totals = Query::<AuthorTotal>::cte(
    Book::query().group(Book::author_id).select((Book::author_id, count())),
);
let busy = totals.clone().filter(AuthorTotal::books.ge(3)).all().on(db).await?;
let authors = Author::query()
    .with_cte(&totals)
    .join_on::<AuthorTotal, _, _>(AuthorTotal::author_id.eq(Author::id))
    .filter(AuthorTotal::books.ge(3))
    .all().on(db)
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
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String }
#[model(table_name = "lineage")]
pub struct Lineage {
    #[primary_key]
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
    .all().on(db)
    .await?;
# let _ = above;
# Ok(()) }
```

The `WITH` clause lists the column names only when it has to: a select of plain
columns (or `as_` aliases) that already carry the model's field names renders
`WITH "lineage" AS (…)`, anything else `WITH "author_totals" ("author_id", "books")
AS (…)`.

A CTE model of the wrong shape (`cte` given a select of other types) is a compile
error. Such a `#[model]` still has `create` and `delete_all`, which would write to a table that is not there;
`#[cte]` ([section 426](#426-cte-a-common-table-as-a-type)) declares the same shape read-only.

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
    .all().on(db)
    .await?;
// Without `otherwise` the value is NULL when no arm matches.
let noted_prices: Vec<Option<i32>> = Item::query()
    .select(case().when(Item::note.is_not_null(), Item::price).end())
    .all().on(db)
    .await?;
// `concat` joins text expressions and literals with `||`.
let labels: Vec<String> = Item::query()
    .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
    .all().on(db)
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
    .all().on(db)
    .await?;
// Without `otherwise` the value is NULL when no candidate matches.
let labels: Vec<Option<String>> = Item::query()
    .select(case_of(Item::price).when(40, "forty").end())
    .all().on(db)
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
    .all().on(db)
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
    .all().on(db)
    .await?;
# assert_eq!((fragile.len(), bits.len()), (2, 5));
# Ok(()) }
```

The right-hand side is a value or an expression of the same integer type; a shift
count is always an `i32`. The result has the type of the left-hand side, so it
chains (`Item::flags.bit_or(8).bit_and(14)`) and works as a value in a bulk update:
`.change().flags(Item::flags.bit_or(FRAGILE)).update_all().on(db)` sets the bit in every
matching row. PostgreSQL renders `&`, `|`, `#`, `~`, `<<`, `>>`; SQLite has no XOR
operator and gets `(a | b) - (a & b)`, which is the same number.

## 29. Updating and deleting a limited set

`update_all` and `delete_all` work on a query with `order`, `limit` and `offset`:
"the three items with the least stock", "the oldest matching row".

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_limited_write(db: &Db) -> Result<()> {
// Restock the three items with the least stock.
let restocked = Item::query()
    .order((Item::stock, Item::id))
    .limit(3)
    .change()
    .set(Item::stock, Item::stock + 10)
    .update_all().on(db)
    .await?;
// Delete the oldest sold-out item, if there is one.
let removed = Item::filter(Item::stock.eq(0) & Item::price.gt(1000))
    .order(Item::id)
    .limit(1)
    .delete_all().on(db)
    .await?;
# assert_eq!((restocked, removed), (3, 0));
# Item::filter(Item::stock.gt(0)).change().set(Item::stock, 0).update_all().on(db).await?;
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
`.all_rows()`; without a limit the rule of [basics, section 5.4](basics.md#54-delete) still holds.
Order by something unique (add the key, as above) or which rows are hit is the
database's choice. The model needs a primary key (a composite one is compared as `(a, b) IN (SELECT ..)`); a query that is
`distinct`, a set operation or built on a CTE is refused with
`Error::Unsupported`, because its rows are not rows of the table.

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
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String, pub price: i32 }
# async fn guide_alias(db: &Db) -> Result<()> {
alias!(pub Above = Item as "above");

// Every item with the name of the item above it, if there is one.
let rows: Vec<(String, Option<String>)> = Item::query()
    .left_join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
    .order(Item::name)
    .select((Item::name, Above::col(Item::name)))
    .all().on(db)
    .await?;
// Items that cost more than the item above them.
let dearer = Item::query()
    .join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
    .filter(Item::price.gt(Above::col(Item::price)))
    .count().on(db)
    .await?;
# let _ = (rows, dearer);
# Ok(()) }
```

The first statement is
`SELECT "items"."name", "above"."name" FROM "items" LEFT JOIN "items" AS "above" ON "items"."parent_id" = "above"."id" ORDER BY "items"."name" ASC`.
Two aliases of one table (`Parent`, `Grand`) walk two levels. An alias is joined on
an explicit condition; `join_alias::<Above, _, _>(relation)` and `left_join_alias` join a relation under one
([section 97](#97-scoped-relations-under-an-alias-and-a-relation-joined-twice)).

## 32. A select as one value, and a select with no table

Rails writes `where("price > (SELECT price FROM items WHERE name = 'Mug')")` as a
string, or builds it in Arel. Here a select of exactly one expression becomes a value
with `.scalar()`: it renders as `(SELECT …)` and is used wherever an expression of
its type is — compared, selected, or assigned with `change().set(..)`. The value
is NULL when the select returns no row, so it is nullable; it reads nothing from
the query around it.

`select(..)`, the free function, is a statement with no `FROM`: Arel's
`SelectManager.new.project(..)`. Its values are expressions that read no table of
their own, most often `exists(..)`. A condition read as a value is `Option<bool>`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub parent_id: Option<Id<Item>>, pub name: String, pub price: i32 }
# async fn guide_scalar(db: &Db) -> Result<()> {
// Is there anything over 80? One statement, no table of its own.
let any: Option<bool> = select(exists(Item::filter(Item::price.gt(80))))
    .one().on(db)
    .await?;
// Items that cost more than the Mug does.
let mug = Item::filter(Item::name.eq("Mug")).select(Item::price);
let dearer = Item::filter(Item::price.gt(mug.scalar())).count().on(db).await?;
# let _ = (any, dearer);
# Ok(()) }
```

The statements are `SELECT EXISTS(SELECT 1 FROM "items" WHERE "items"."price" > ?) LIMIT 2`
and `SELECT COUNT(*) FROM "items" WHERE "items"."price" > (SELECT "items"."price" FROM "items" WHERE "items"."name" = ?)`.
A select of two expressions has no `scalar`, and `select(Item::name)` does not
compile: a column needs a table. A `f64` *value* is still a type error against an
integer column, as it is between two columns; [section 33](#33-comparing-an-integer-with-a-double) covers the one case that widens.

## 33. Comparing an integer with a double

`avg(..)` is a `f64`, and Rails compares it with an integer column without a thought:
`where("karma > (SELECT AVG(karma) FROM users)")`. Here the comparisons
(`eq`, `ne`, `gt`, `ge`, `lt`, `le`) accept a `f64` *expression*, such as `avg(..)` or a scalar
subquery of one, against an integer column. The database compares them as doubles, so
the statement is the one Rails writes.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub price: i32 }
# async fn guide_widening(db: &Db) -> Result<()> {
// Items dearer than the average price: an integer column against a `f64` subquery.
let average = Item::query().select(avg(Item::price));
let above = Item::filter(Item::price.gt(average.scalar()))
    .count().on(db)
    .await?;
# let _ = above;
# Ok(()) }
```

The statement is `SELECT COUNT(*) FROM "items" WHERE "items"."price" > (SELECT CAST(AVG("items"."price") AS DOUBLE PRECISION) FROM "items")`.
The widening is for comparisons only. A `f64` *value*
(`price.gt(1.5)`) is still a type error, and `change().set(..)` never
accepts a double for an integer column: a double is compared, never stored.

## 36. Distinct aggregates

`sum_distinct(col)` and `avg_distinct(col)` are `sum` and `avg` over the distinct values of
the column (`SUM(DISTINCT ..)`, `AVG(DISTINCT ..)`); on a query, `distinct().sum(col)` and `distinct().average(col)`
are the same. Like the other aggregates they are read
with `.select(..).one().on(&db)`; a select of aggregates only is one row, so it is sent without a
`LIMIT`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_distinct(db: &Db) -> Result<()> {
// Add up each quantity once, however often it was ordered.
let once: Option<i64> = Line::query()
    .select(sum_distinct(Line::qty))
    .one().on(db)
    .await?;
# let _ = once;
# Ok(()) }
```

Rails' `limit(4).count(:firm_id)` counts the non-NULL values of the first four rows. Select the
column and call `count_values` or `count`: the window (`order`, `limit`, `offset`) is applied first and
`COUNT(column)` runs over the result. `size` counts the rows of the window, NULLs included.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "lines")]
# pub struct Line { pub id: Id<Line>, pub note: Option<String> }
# async fn guide_count_values(db: &Db) -> Result<()> {
// How many of the first four lines carry a note?
let noted = Line::query()
    .order(Line::id)
    .limit(4)
    .select(Line::note)
    .count_values().on(db)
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
# #[model(table_name = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_avg_decimal(db: &Db) -> Result<()> {
let mean: Option<Decimal> = Line::query().select(avg_decimal(Line::qty)).one().on(db).await?;
# let _ = mean;
# Ok(()) }
```

## 38. The nth row

`first()` and `last()` read one end of the table. `nth(i)` is the row `i` places from
the start (`nth(0)` is `first`), and `nth_last(i)` the row `i` places from the end
(`nth_last(0)` is `last`). Rails' `second` to `fifth`, `second_to_last` and
`third_to_last` exist under their own names too; the order is the query's, or the primary key when it has none. `first_n(n)`
and `last_n(n)` read the first or last `n` rows, in the order the query returns them.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "lines")]
# pub struct Line { pub id: Id<Line>, pub qty: i32 }
# async fn guide_nth(db: &Db) -> Result<()> {
let second: Option<Line> = Line::query().nth(1).on(db).await?;
let second_to_last: Option<Line> = Line::query().nth_last(1).on(db).await?;
let newest_three: Vec<Line> = Line::query().last_n(3).on(db).await?;
# let _ = (second, second_to_last, newest_three);
# Ok(()) }
```

## 39. Is there a row past the offset?

`exists()` asks whether the query returns a row at all, offset included. With `distinct()` and
an `offset`, it counts whole distinct rows (Rails' `exists?` over `left_joins(..).distinct`),
so a join that repeats a record does not make a second one appear.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop> }
# async fn guide_exists_page(db: &Db) -> Result<()> {
let shops = || Shop::query().left_joins(Shop::items).distinct();
let has_second: bool = shops().offset(1).exists().on(db).await?;
# let _ = has_second;
# Ok(()) }
```

## 41. Checking a record before it is written

`#[validate(..)]` on a field adds a rule that runs before the statement. A failed create or
update answers `Error::Validation` and writes nothing; `validate()` checks without writing, and
`skip_validation()` is Rails' `save(validate: false)`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "posts")]
# pub struct Post {
#     pub id: Id<Post>,
#     #[validate(presence, length(minimum = 3, maximum = 10))]
#     pub title: String,
# }
# async fn guide_validate(db: &Db) -> Result<()> {
assert!(Post::new().set(Post::title, "ab").validate().is_err());
assert!(Post::new().set(Post::title, "hello").validate().is_ok());
Post::new().set(Post::title, "ab").skip_validation().create().on(db).await?;
# Ok(()) }
```

## 50. Default scope, `unscoped` and `unscope`

A model names its default scope, a plain function from query to query, in `#[model(..)]`.
Every select, `count`, `update_all`, `delete_all`, association load and preload starts from
it; several `default_scope = f` apply in the order written. `default_scope_all_queries = f`
(Rails `all_queries: true`) also scopes a record's own update, delete and `reload`. The
equality conditions of a scope are the default values of a new row, as in Rails.

`Model::unscoped()` is a query without the scope. `.unscope(..)` removes part of what the
query holds, the scope's included: a `Clause` (`Where`, `Order`, `Limit`, `Offset`,
`Distinct`, `Lock`, `Group`, `Having`, `Annotate`, `With`, `OptimizerHints`, `From`), a column (every condition on it), or a tuple of up to four
of these. `unscope_joins()` drops the joins, one written as text included, and leaves an `eager_load` its own;
`unscope_loads()` drops the preloads, and the joins that `eager_load` added.

```rust
# use loco_orm::prelude::*;
# use loco_orm::Clause;
# fn main() {}
#[model(table_name = "notes", default_scope = live, default_scope = by_title)]
pub struct Note {
#     pub id: Id<Note>,
#     pub title: String,
#     pub archived: bool,
    /* .. */
}

fn live(q: Query<Note>) -> Query<Note> { q.filter(Note::archived.eq(false)) }
fn by_title(q: Query<Note>) -> Query<Note> { q.order(Note::title.asc()) }

# async fn run(db: &Db) -> Result<()> {
let shown = Note::query().all().on(db).await?;                          // live, by title
let every = Note::unscoped().count().on(db).await?;                     // all rows
let old = Note::query().unscope(Note::archived).all().on(db).await?;    // by title, no `archived`
let free = Note::query().unscope(Clause::Order).all().on(db).await?;    // live, unordered
# Ok(()) }
```

## 54. Merging queries

`merge` combines two queries over the same model the way Rails does. Conditions are
`AND`ed, except that a condition of the other query replaces the earlier conditions on the
same column: `where(score: 1).merge(where(score: 2))` reads `score = 2` (Rails 7+). A
condition that mixes columns, such as an `OR` over two of them, never replaces anything.
Orders add up (a `reorder` in the other query replaces them), `limit` and `offset` of the
other query win, joins, groups, `distinct` and loaded relations add up, and a row lock stays. A
`Query` always reads its model's columns, so a select list is not merged. Merging a `readonly()` query gives a
readonly query, and a readonly query stays one whatever is merged into it. Rails gives plain rows when the merged
query says `readonly(false)`; here, call `writable()` on the result.

```rust
# use loco_orm::{prelude::*, Dialect};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Writer>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "writers")]
# pub struct Writer { pub id: Id<Writer>, pub name: String }
# #[model(table_name = "notes")]
# #[belongs_to(writer: Writer)]
# pub struct Note { pub id: Id<Note>, pub writer_id: Id<Writer>, pub score: i32 }
# async fn run(db: &Db) -> Result<()> {
// later equality wins; the order of the left query stays
let merged = Note::filter(Note::score.in_list([1, 2]))
    .order(Note::id.asc())
    .merge(Note::filter(Note::score.eq(2)));
assert_eq!(
    merged.to_sql(Dialect::Sqlite)?,
    r#"SELECT "notes"."id", "notes"."writer_id", "notes"."score" FROM "notes" WHERE "notes"."score" = ? ORDER BY "notes"."id" ASC"#
);

// the same replacement, written on one query
let again = Note::filter(Note::score.eq(1)).rewhere(Note::score.eq(9));
assert!(again.to_sql(Dialect::Sqlite)?.ends_with(r#"WHERE "notes"."score" = ?"#));

// a scope of a joined model
let bobs = Note::query()
    .joins(Note::writer)
    .merge_joined(Writer::filter(Writer::name.eq("Bob")))
    .all().on(db)
    .await?;
# assert!(bobs.is_empty());
# Ok(()) }
```

`merge_joined` takes a query of a model that is already in this query's scope (a join); its
conditions, order and joins come along, its loaded relations do not (`merge_joined_loading(relation, other)`
brings them too). `merge_none(&other)`
carries only emptiness over: a `none` of any model empties this query. The scope type stays
that of the left query: tables the merged query joins are in the statement, not in the type.

`only([Clause::Where, Clause::Order])` keeps those clauses and drops the rest. `and(other)`
and `or(other)` take another query over the model; they must differ only in their
conditions (no join, order or group on the right is fine), else the query returns
`Error::Configuration("Relation passed to #or must be structurally compatible. Incompatible
values: [:order]")` when it runs. The terms both sides share stay outside the `OR`.

`merge_with(|q| ..)` is Rails' `merge(-> { .. })`. Annotations and raw-SQL order terms come along, and so does the
`from` of the other query when this one has none. A join both queries have is one join; another join to a table this
query already reads is read as `<table>_<source table>` (Rails' `authors_categorizations`), and the query is
`Error::Unsupported` if the other query has a condition on that table. Hash arguments (`merge(where: ..)`) are not
provided, and `merge(nil)` does not compile.

## 55. The query cache

`db.cached(async |db| { .. })` runs a block with a cache over the executor (Rails'
`Model.cache { }`). A read repeated inside the block is answered from memory and sends no
statement; any write through the same handle empties the cache first; a transaction block
that fails empties it too. The cache is the handle the block receives, not a thread or task:
a statement in the block with no `.on(..)` runs on that handle, and one sent on another connection is invisible to it.

```rust
# use loco_orm::prelude::*;
# use loco_orm::CacheStats;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "notes")]
# pub struct Note { pub id: Id<Note>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
db.cached(async |db| {
    let first = Note::query().filter(Note::title.eq("a")).all().on(db).await?;
    let again = Note::query().filter(Note::title.eq("a")).all().on(db).await?; // no statement
    assert_eq!(db.stats(), CacheStats { hits: 1, misses: 1, clears: 0, size: 1 });
    assert_eq!(first, again);
    Note::new().set(Note::title, "b").create().on(db).await?;                  // empties it
    assert_eq!((db.stats().clears, db.stats().size), (1, 0));
    Ok::<_, Error>(())
}).await?;
# Ok(()) }
```

For a cache that outlives one block (a request, a test) make it with `Cached::new(&db)` (or
`Cached::with_capacity(&db, n)`; the default keeps 100 statements and drops the least recently
used) and end it with `cache.finish()`. `cache.uncached(..)` reads past the cache while writes
still empty it; `cache.uncached_clean(..)` leaves it alone; `cache.cached(..)` inside turns it
back on. `Query::skip_query_cache()` bypasses the cache for one query and what it preloads. A
`FOR UPDATE` read is never cached. A `reload` (of a record, a collection or an association) empties the
cache first. A write through a cached handle empties every cache over its pool, and the caches of the
blocks the task is in, over any pool: two pools can reach one database. A `Cached` over another pool
that is in no enclosing block is not found; call `clear`. `cache.stats()` counts hits, misses and clears, and
`cache.on_hit(|hit| ..)` sees each read that was answered from memory. For several
writes in one transaction, `cache.transaction(async |tx| ..)` hands the block a cached view of it.

## 65. Batches as relations, and queries that load in the background

`in_batches()` walks a query in key order, `batch_size(n)` rows at a time (1000 by default), and hands each
batch over as a *relation*, so a bulk write runs once per batch without loading the rows. `load_async` starts
a query and returns a handle that is read later.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let rows: Vec<Post> = any();
// One DELETE per batch; an unconstrained query batches by range (`id > 2 AND id <= 4`),
// a constrained one by `id IN (..)`.
let deleted = Post::filter(Post::id.gt(Id::new(2))).in_batches().delete_all().on(db).await?;
let written = Post::query().in_batches().update_all(|c| c.set(Post::title, "archived")).on(db).await?;

// Each batch is a `Batch`: its relation is a query, `load(true)` carries the rows too.
Post::query().batch_size(2).in_batches().order(BatchOrder::Desc).start(4).finish(2).load(true)
    .each(async |batch| { let rows = batch.rows(); Ok(()) }).on(db).await?;

// Rows already in memory are sliced with no statement (Rails: a loaded relation).
let slices = loco_orm::loaded_batches(rows, 2, None, None, BatchOrder::Desc);

// Two queries in flight together, read together; `scheduled?` is `is_scheduled()`.
let mut posts = Post::filter(Post::author_id.eq(Id::new(1))).load_async().on(db).await?;
let mut count = Post::query().count_async().on(db).await?;
let (rows, count) = tokio::join!(posts.get(), count.get());
# Ok(()) }
```

A raw statement has it too: `raw::query::<Post>(sql).load_async()` is Rails' `async_find_by_sql`.

On a pool that can run statements concurrently `load_async` spawns the query at once. A
transaction holds its one connection, so there the query runs when the handle is first read;
`load_now().on(db)` loads at the call, which is Rails' null executor. A calculation in the background
(`count_async`, `sum_async`, ..) inside a transaction of a pool that could run it concurrently is
`Error::AsynchronousQueryInsideTransaction`, as in Rails. The tested versions are `guide_in_batches` and `guide_load_async` in
`loco-orm/tests/suite_g/grp_in_m/l1_features.rs`.

## 73. Finding several rows by key: `find_many`

`Note.find([3, 1, 2])` is `find_many` with typed keys. The rows come back in the order of the
keys; a key with no row is `NotFound`, a repeated key counts once and no keys is no rows (and no
statement). `offset` and `limit` slice the keys first, as Rails does; once the query has an
`order`, the database's order wins and the window goes to the statement.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; for t in ["a", "b", "c"] { Note::new().set(Note::title, t).create().on(&db).await?; } run(&db, [Id::new(3), Id::new(1), Id::new(2)]).await }
# #[model(table_name = "notes")]
# pub struct Note { pub id: Id<Note>, pub title: String }
# async fn run(db: &Db, keys: [Id<Note>; 3]) -> Result<()> {
let notes = Note::query().find_many([Id::new(3), Id::new(1), Id::new(2)]).on(db).await?;
let titles: Vec<&str> = notes.iter().map(|n| n.title.as_str()).collect();
assert_eq!(titles, ["c", "a", "b"]); // the order asked for, not the table's

let page = Note::query().offset(1).limit(2).find_many(keys).on(db).await?; // keys[1..3]
let sorted = Note::query().order(Note::id.asc()).find_many(keys).on(db).await?;
assert_eq!((page[0].id, page[1].id, sorted[0].id), (Id::new(1), Id::new(2), Id::new(1)));
# Ok(()) }
```

`include?`/`member?` is `Query::contains(key).on(db)`: `exists` for that key, or, on a query with `limit`/`offset`, a search of the page's keys.

`find(["4", "2"])` (string keys) is the same call with the keys cast to `Id`; there is no
string-key form. `include?`, `member?`, `ids`, `pluck` and `pick` on a loaded relation are the
`Vec` you already hold: `rows.iter().any(..)`, `rows.iter().map(..)` and `rows.first()` send no
statement. A `Loaded` handle ([section 75](#75-relation-state-size-many-load)) has `pluck` and `pick`.

## 75. Relation state: `size`, `many`, `load`

A `Query` is a description, not a collection: it holds no rows, so it is never `loaded?` and each
predicate is one statement. `size` is `COUNT(*)` (a `limit` is respected), `is_empty` and `has_none`
are one `SELECT 1 .. LIMIT 1` (and none at all after `limit(0)`), `many` and `exactly_one` count at
most two rows. All of them count records: under the `eager_load` of a `has_many`, whose join repeats a
record, `size` is `COUNT(DISTINCT "posts"."id")`. `take` is `LIMIT 1` without the primary-key order `first` adds.

`load(db)` is Rails' `load`: it returns a `Loaded` handle holding the rows. Its predicates read
them and send nothing; `reset()` forgets them.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; for t in ["a", "b"] { Post::new().set(Post::title, t).create().on(&db).await?; } run(&db).await }
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
let posts = || Post::query();
let n = posts().size().on(db).await?;               // SELECT COUNT(*) FROM posts
let many = posts().limit(1).many().on(db).await?;   // false: a limit of 1 is never many
let mut loaded = posts().load().on(db).await?;      // one statement
let (size, any) = (loaded.size(), loaded.any()); // no statement
assert_eq!((n, many, size, any), (2, false, 2, true));
loaded.reset();
assert!(!loaded.loaded());
# Ok(()) }
```

`update_all` with no `set` is `Error::Configuration("Empty list of attributes to change")`, as
Rails' `ArgumentError`, whatever the relation holds. `tests/suite_a/grp_qgen_sr/r2_features.rs` runs this page on SQLite
and Postgres (`guide_relation_state`).

## 76. Finder and calculation recipes

Rails' `Topic.second!`, `Topic.offset(2).third` and `Topic.where(..).find(1)` are `nth`, `nth_last`, `required()` and `find` on a query; `order(nil)` is no order at all, so the call is the same:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "topics")]
# pub struct Topic { pub id: Id<Topic>, pub approved: bool }
# async fn run(tx: Transaction<'_>) -> Result<()> {
let second = Topic::query().offset(2).nth(2).on(&tx).await?;      // `Topic.offset(2).third`
let last = Topic::query().last().on(&tx).await.required()?;           // `Topic.last!`: NotFound when empty
let hit = Topic::filter(Topic::approved.eq(false)).find(Id::new(1)).on(&tx).await?;
# Ok(()) }
```

An aggregate over an included table is a left join: `Account::query().left_joins(Account::firm).filter(Company::name.ne("Summit")).select(max(Account::credit_limit)).one().on(&tx)` (`includes` + `references`). A key column is not summable (`Id<_>` has no `sum`); declare a numeric column on the model that sums it.

## 77. Composing relations: `or`, `merge`, `unscope`, `abs`

`or` takes two queries that differ only in their conditions; over grouped queries it ORs the
`HAVING`s (`Grouped::or`). A query that took a clause off with `unscope` takes it off the query it
is merged into, as Rails' `merge` does with `unscope_values`; `merge` keeps `skip_query_cache` and a
row lock (`Locked::merge`, `locked`). `sql::abs(expr)` is Arel's `NamedFunction("abs", [col])`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub delta: i32 }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{abs, count};

let magnitude = Item::filter(abs(Item::delta).eq(5)).all().on(db).await?;      // ABS("items"."delta") = ?
let everything = Item::filter(Item::name.eq("a")).merge(Item::query().unscope(Clause::Where));
let groups = || Item::query().group(Item::name);
let names = groups()
    .having(count().gt(1))
    .or(groups().having(Item::name.starts_with("b")))
    .select((Item::name, count()))
    .all().on(db)
    .await?;
let locked = Item::query().lock().merge(Item::query().limit(2));
assert!(locked.locked());
let plain = locked.unlocked(); // Rails `lock(false)`
# let _ = plain.to_sql(db.dialect())?;
# Ok(()) }
```

`tests/suite_a/grp_qgen_sr/r3_features.rs` runs this page on SQLite and Postgres (`guide_composition`).

## 83. Finder recipes: self-joins, raw finders, membership

Recipes for `finder_test.rb` rows.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[db_enum]
# pub enum WhichTopic { #[stored("Topic")] Topic, #[stored("Reply")] Reply }
# #[model(table_name = "topics", sti(column = type_))]
# #[has_many(replies: Reply, foreign_key = parent_id)]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub type_: Option<WhichTopic>,
#     pub title: String,
#     pub author_name: Option<String>,
#     pub approved: bool,
#     pub parent_id: Option<Id<Topic>>,
# }
# #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::Reply]))]
# pub struct Reply {
#     pub id: Id<Reply>,
#     pub type_: WhichTopic,
#     pub parent_id: Option<Id<Topic>>,
#     pub approved: bool,
# }
# async fn run(db: &Db) -> Result<()> {
# let mary_id: Id<Customer> = any();
// `Topic.joins(:replies).where(replies_topics: { approved: true })`: the replies are the table
// read a second time. The relation's STI condition is in the ON, over the alias.
alias!(pub RepliesTopics = Reply as "replies_topics");
let any = Topic::query()
    .join_alias::<RepliesTopics, _, _>(Topic::replies)
    .filter(RepliesTopics::col(Reply::approved).eq(true))
    .exists().on(db)
    .await?;

// `find_by_sql` / `count_by_sql` are `raw::query`; the placeholder is the dialect's (`?` or `$1`),
// or `?` on both with `.portable()`.
let mary = raw::query::<Topic>("SELECT * FROM topics WHERE author_name = ?")
    .bind("Mary".to_owned())
    .all().on(db)
    .await?;
let (n,) = raw::query::<(i64,)>("SELECT COUNT(*) FROM entrants WHERE id > ?")
    .bind(2_i64)
    .one().on(db)
    .await?;

// `Customer.offset(1).order(:name).include?(mary)`: a page's keys are read, then searched.
let there = Customer::query().offset(1).order(Customer::last_name.asc()).contains(mary_id).on(db).await?;
# Ok(()) }
```

A string primary key is `#[primary_key]` on the field (`Subscriber::query().contains("foo".to_owned()).on(db)`). A
composite key is declared with `#[model(primary_key = (a, b))]` ([models-and-types, section 89](models-and-types.md#89-composite-primary-keys)). A value outside `i64` cannot be bound,
so Rails' behaviour for it is guaranteed by the type.

## 84. `relations_test` remainder

Rails' `size`, `empty?` and `many?` also work on a relation that carries a `select(..)`; a typed
select has the same three predicates (`COUNT(*)` over the select as it is, a distinct included;
`SELECT 1 .. LIMIT 1`; a count capped at two). As in Rails, `count` differs from `size` when one column
is selected: `Thing::query().select(Thing::kind).count()` is `COUNT("things"."kind")`, which leaves a
NULL out, and `many` and `exactly_one` count the same way. A subquery condition is `in_query` over a one-column
select, and Rails' `relation.first_or_create { block }` is `first_or_create_with(|| shape)`:

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Thing>(&db).await?; for (n, k) in [("Tea", "drink"), ("Coffee", "drink"), ("Mug", "ware")] { Thing::new().set(Thing::name, n).set(Thing::kind, k).create().on(&db).await?; } run(&db).await }
# #[model(table_name = "things")]
# pub struct Thing { pub id: Id<Thing>, pub name: String, pub kind: String }
# async fn run(db: &Db) -> Result<()> {
let names = || Thing::query().select((Thing::name, Thing::kind));
let n = names().size().on(db).await?;                       // `Thing.select(:name, :kind).size`
let none = names().is_empty().on(db).await?;                // `.empty?`
let many = names().many().on(db).await?;                    // `.many?`
let distinct = Thing::query().distinct().select(Thing::kind).size().on(db).await?;
assert_eq!((n, none, many, distinct), (3, false, true, 2));
# Ok(()) }
```

`create_or_find_by` reads the colliding row back with `rewhere(condition)`, so a scope that pins the
same column does not hide it (`Sub::filter(Sub::nick.eq("alice")).create_or_find_by(Sub::nick.eq("bob"), Sub::new())`
finds `bob`).

Rails' `Comment.from(Comment.all.distinct, Comment.quoted_table_name).joins(:post)` is `from_query`: the rows
come from another query of the same model as a derived table aliased as the model's table:

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; run(&db).await }
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post> }
# async fn run(db: &Db) -> Result<()> {
let rows = Comment::query()
    .from_query(Comment::query().distinct())
    .joins(Comment::post)
    .select(Comment::id)
    .order(Comment::id.asc())
    .all().on(db)
    .await?;
# assert!(rows.is_empty());
# Ok(()) }
```

`tests/suite_a/grp_qgen_sr/r5_features.rs` runs this page on SQLite and Postgres (`guide_select_state`, `guide_from_query`,
`guide_create_or_find_by_scope`).

## 92. A table the chain reads twice

Rails reads a table a `through` chain visits twice under an alias (`members` and again
`member_details_members_join`): `Member.has_many :organization_member_details, through: :member_detail`
walks `members -> member_details -> members -> ...`. A relation here does the same: the target keeps
its own name, so a typed filter (`Post::title.eq(..)`) names the target, and an earlier visit of a table
by a link of the chain is read as `<table>_<n>`. When the statement already reads the target's own table, `joins`
gives the target Rails' alias instead ([section 235](#235-joining-back-to-the-table-you-started-from)). `related`, `includes`, `joins`,
`left_joins` and `exists` all read the chain this way.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Person>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; let boss = Person::new().set(Person::name, "Boss").create().on(&db).await?; let mid = Person::new().set(Person::name, "Mid").set(Person::manager_id, boss.id).create().on(&db).await?; Person::new().set(Person::name, "Low").set(Person::manager_id, mid.id).create().on(&db).await?; Post::new().set(Post::person_id, mid.id).set(Post::title, "mid post").create().on(&db).await?; run(&db, boss).await }
# #[model(table_name = "pk_people")]
# #[has_many(reports: Person, foreign_key = manager_id)]
# #[has_many(posts: Post, foreign_key = person_id)]
# #[has_many(report_posts: Post, through = reports, source = posts)]
# #[has_many(reports_of_reports: Person, through = reports, source = reports)]
# pub struct Person { pub id: Id<Person>, pub name: String, pub manager_id: Option<Id<Person>> }
# #[model(table_name = "pk_posts")]
# pub struct Post { pub id: Id<Post>, pub person_id: Id<Person>, pub title: String }
# async fn run(db: &Db, boss: Person) -> Result<()> {
// people -> people (reports) -> posts: `pk_people` is the source and a link of the chain
let bosses = Person::query().joins(Person::report_posts).filter(Post::title.eq("mid post")).all().on(db).await?;
// SELECT "pk_people".* FROM "pk_people" INNER JOIN "pk_people" AS "pk_people_1" ON ... INNER JOIN "pk_posts" ON ...
assert_eq!(bosses[0].name, "Boss");
let low = boss.related(Person::reports_of_reports).all().on(db).await?; // the target and a link are both pk_people
assert_eq!(low[0].name, "Low");
# Ok(()) }
```

The statement differs from Rails' only in the alias identifier (`member_details_members_join` there, `member_details_1` here): the comparisons with Rails treat that as equivalent (`join-alias-name`).

A column of an *intermediate* table has no typed name in the query (Rails' `where("taggings.taggable_type" => ..)`).
The scope of a link read under an alias names the alias; what the rewrite does not cover is in
[section 97](#97-scoped-relations-under-an-alias-and-a-relation-joined-twice).

`tests/suite_c/grp_m2_q5/pk_features.rs` runs this page on SQLite and Postgres (`guide_repeated_table_page`).

## 95. `unscope` of annotations and grouping, `HAVING` on a plain query

`unscope(Clause::Annotate)` takes the `annotate` comments off a query (Rails `unscope(:annotate)`),
`Query::having` is a `HAVING` on a query that is not grouped (Rails `Model.having(..)`; both databases refuse it over whole records, so follow it with a select of aggregates; `unscope(Clause::Having)`
takes it off again), and `Grouped::unscope_group` turns a grouped query back into the rows it was built from
(Rails `unscope(:group)`): its conditions, order and `HAVING` stay. A merged query that unscoped its notes takes
the receiver's notes off too.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::{sql::count, Clause};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
// `Item.annotate("note").unscope(:annotate)`
let rows = Item::query().annotate("note").unscope(Clause::Annotate).all().on(db).await?;
// `Item.having("name = 'x'").unscope(:having)`
let rows = Item::query().having(Item::name.eq("x")).unscope(Clause::Having).all().on(db).await?;
// `Item.group(:name).unscope(:group)`
let rows = Item::query().group(Item::name).unscope_group().all().on(db).await?;
// `Item.having("COUNT(*) = 0").pick("COUNT(*)")`
let none = Item::query().having(count().eq(0)).select(count()).first().on(db).await?;
assert_eq!((rows.len(), none), (0, Some(0)));
# Ok(()) }
```

`tests/suite_a/grp_qgen_sr/sc_default_load_features.rs` runs this page on SQLite and, with `ORM_PG_URL`, on PostgreSQL.

## 97. Scoped relations under an alias, and a relation joined twice

Rails aliases the second read of a table itself (`welcome_posts_authors`, `follower_favorite_reference_jobs_friendships`) and
drops a join it already made. Here the alias is a type when you name it, and a relation's own scope follows it:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; run(&db).await }
# #[model(table_name = "ij_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(welcome_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Welcome")))]
# #[has_many(draft_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Draft")))]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "ij_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
alias!(pub Drafts = Post as "drafts");
// Author.joins(:welcome_posts, :draft_posts): each relation's condition is in its own ON, over its own name
Author::query().joins(Author::welcome_posts).join_alias::<Drafts, _, _>(Author::draft_posts).all().on(db).await?;
// ... INNER JOIN "posts" AS "drafts" ON "drafts"."author_id" = "authors"."id" AND "drafts"."title" = 'Draft'

// joins(:posts).left_outer_joins(:posts): the same relation twice is the first join
Author::query().joins(Author::posts).left_joins(Author::posts).all().on(db).await?;

// joins(:posts, :welcome_posts): a target an earlier join reads is read again as `welcome_posts_authors`
let twice = Author::query().joins(Author::posts).joins(Author::welcome_posts);
assert!(twice.to_sql(db.dialect())?.contains(r#"AS "welcome_posts_ij_authors""#)); // the table here is `ij_authors`
# Ok(()) }
```

`joins` and `eager_load` back to the source table are aliased the same way
([section 235](#235-joining-back-to-the-table-you-started-from)); `eager_load_as` takes an alias you name. `eager_load` reuses an earlier unaliased join of the same
relation (an inner join stays inner, as in Rails). A scope condition the alias rewrite does not cover (a cast, a `CASE`,
SQL text, a subquery) is `Error::Unsupported`.

A relation that reaches one row per owner (`has_one`, `belongs_to`, `has_one … through`) keeps the first row read for each
owner, so a nested load reads that row's relations only: `Author::query().includes(Author::recent_post.includes(Post::comments))`
decodes the newest post's comments, not every post's.

`tests/suite_j/grp_fixtures_ij/ij_features.rs` runs this page on SQLite and Postgres (`guide_join_page`), with the statements as sent snapshotted.

## 100. A model, then the columns the statement added

Rails' `find_by_sql("SELECT firms.*, AVG(accounts.credit_limit) AS avg_credit_limit ..")` returns a
firm that also answers `avg_credit_limit`. A record has no field its struct does not declare, so the
extra columns are read beside it: `raw::WithValues<M, (A,)>` is the model, its columns found by name, and
a tuple of one to eight values: the last columns of the statement, so select them after `firms.*`.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Firm>(&db).await?; raw::execute("CREATE TABLE accounts (id INTEGER PRIMARY KEY, firm_id INTEGER, credit_limit INTEGER)").run().on(&db).await?; let firm = Firm::new().set(Firm::name, "Summit").create().on(&db).await?; raw::execute("INSERT INTO accounts (firm_id, credit_limit) VALUES (1, 50), (1, 55)").run().on(&db).await?; run(&db, firm).await }
# #[model(table_name = "firms")]
# pub struct Firm { pub id: Id<Firm>, pub name: String }
# async fn run(db: &Db, firm: Firm) -> Result<()> {
use loco_orm::raw::{self, WithValues};

let row = raw::query::<WithValues<Firm, (f64,)>>(
    "SELECT firms.*, CAST(AVG(accounts.credit_limit) AS DOUBLE PRECISION) AS avg \
     FROM firms INNER JOIN accounts ON firms.id = accounts.firm_id \
     WHERE firms.id = ? GROUP BY firms.id",
)
.bind(firm.id)
.portable() // `?` is written `$1` for PostgreSQL
.one().on(db)
.await?;
assert_eq!(row.model, firm);   // the record
assert_eq!(row.values.0, 52.5); // the virtual attribute
# Ok(()) }
```

A `#[derive(Row)]` struct in the place of the tuple reads the extra values by name too
(`WithValues<Firm, Totals>`), wherever they stand in the statement.

A value is `T` for a column that is never NULL and `Option<T>` for one that can be. An `AVG` of an
integer column is a `NUMERIC` on Postgres and a `REAL` on SQLite: `CAST(.. AS DOUBLE PRECISION)` reads
the same on both, or read a `Decimal`. `tests/suite_h/grp_e3_filter/fc_raw_features.rs` runs this page on SQLite and
Postgres (`guide_with_values`).

## 106. A scope that reorders

A relation scope's `order` adds a term after the order the link already has (the target's
default scope). `reorder` in a scope replaces it, as Rails' `has_one :last_post, -> {
reorder(title: :desc) }` over a `default_scope { order(:title) }`. `related`, a preload (`includes`)
and the other readers of the link all read the replaced order.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn by_title(q: Query<Post>) -> Query<Post> { q.order(Post::title) }
#[model(table_name = "posts", default_scope = by_title)]   // default_scope { order(:title) }
pub struct Post { /* .. */
#   pub id: Id<Post>,
#   pub author_id: Option<Id<Author>>,
#   pub title: String,
}

#[model(table_name = "authors")]
#[has_one(post: Post, foreign_key = author_id)]                        // ORDER BY title ASC
#[has_one(last_post: Post, foreign_key = author_id,
    scope = |q| q.reorder(Post::title.desc()))]                        // ORDER BY title DESC
#[has_one(newest_post: Post, foreign_key = author_id,
    scope = |q| q.order(Post::id.desc()))]                          // ORDER BY title ASC, id DESC
pub struct Author { pub id: Id<Author>, pub name: String }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; let david = Author::new().set(Author::name, "David").create().on(&db).await?; for t in ["b", "c", "a"] { Post::new().set(Post::author_id, david.id).set(Post::title, t).create().on(&db).await?; } run(&db, david).await }
# async fn run(db: &Db, david: Author) -> Result<()> {
let last = david.related(Author::last_post).first().on(db).await?;
assert_eq!(last.map(|p| p.title).as_deref(), Some("c"));
let first = david.related(Author::post).first().on(db).await?;
assert_eq!(first.map(|p| p.title).as_deref(), Some("a"));
# Ok(()) }
```

`tests/suite_h/grp_e3_filter/eg_features.rs` runs this page on SQLite and Postgres (`guide_reorder_page`).

## 117. Default scopes, `create_with`, `rewhere`, `unscope` and `extending`

The relation surface of Rails is a handful of methods on one value. Here each is a method on
`Query<M>`, and a scope reaches only the query it is written on: no scope is ambient.

**A query reads up to eight tables.** `join_on::<N, _, _>(cond)` and `left_join_on` extend the
scope one table at a time and the type of the query is the tuple of what it reads, up to
`(T1, .., T8)`. A condition or a projection naming a table outside that tuple does not compile,
and a ninth join does not either.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<T1>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T2>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T3>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T4>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T5>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T6>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T7>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<T8>(&db).await?; run(&db).await }
# #[model(table_name = "ds_t1")]
# pub struct T1 { pub id: Id<T1>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t2")]
# pub struct T2 { pub id: Id<T2>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t3")]
# pub struct T3 { pub id: Id<T3>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t4")]
# pub struct T4 { pub id: Id<T4>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t5")]
# pub struct T5 { pub id: Id<T5>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t6")]
# pub struct T6 { pub id: Id<T6>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t7")]
# pub struct T7 { pub id: Id<T7>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t8")]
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
them; `scope_for_create()` reads them back. `scoping()` ([associations-loading, section 43](associations-loading.md#43-association-scopes-many-to-many-dependent-through-nested-through)) keeps a relation as a value you
pass, so `VerySpecialComment.where(post_id: 1).scoping { create }` is
`Comment::filter(..).scoping().all().create(..)`.

**`regroup`.** `Grouped::regroup(keys)` replaces the grouping: `.group(a).regroup(b)` groups
by `b`.

**`extending`.** A Rails extension is a module mixed into one relation. Here it is a trait
implemented for the query of one model, in scope where the extension is wanted:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<T1>(&db).await?; run(&db).await }
# #[model(table_name = "ds_t1")]
# pub struct T1 { pub id: Id<T1>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t2")]
# pub struct T2 { pub id: Id<T2>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t3")]
# pub struct T3 { pub id: Id<T3>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t4")]
# pub struct T4 { pub id: Id<T4>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t5")]
# pub struct T5 { pub id: Id<T5>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t6")]
# pub struct T6 { pub id: Id<T6>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t7")]
# pub struct T7 { pub id: Id<T7>, pub k: i32, pub v: i32 }
# #[model(table_name = "ds_t8")]
# pub struct T8 { pub id: Id<T8>, pub k: i32, pub v: i32 }
# async fn run(db: &Db) -> Result<()> {
pub trait Ranked: Sized {
    fn above_one(self) -> Self;
}
impl<L> Ranked for Query<T1, T1, L> {
    fn above_one(self) -> Self { self.filter(T1::v.gt(1)) }
}
let rows = T1::query().above_one().all().on(db).await?;
# assert!(rows.is_empty());
# Ok(()) }
```

To make the extension visible on the query, name it with an `Extension` marker:
`T1::query().extending::<Ranking>()` records it, `.extensions()` lists the names
(Rails `extending_values`, each once, in order; `extending::<()>()` adds none, a tuple adds each),
`.is_extended_by::<Ranking>()` is `relation.is_a?(Ranking)`, and a `merge` unions the other
side's. A module made at run time has no typed form.

**What a default scope can do.** It takes a `Query<M>` and returns one: it can filter, order, join
([section 355](#355-a-default_scope-that-joins-and-joining-to-a-scoped-model)) and narrow the select list with `narrow_select`
([section 169](#169-a-scope-that-narrows-the-select-list-reselect-and-merge_select)). It cannot add a preload, because the
load list is in the query's type: name the relation in `default_load`
([section 134](#134-default-loads-and-default-joins)), or where the row is read
(`Developer::query().includes(Developer::projects)`).

`tests/suite_f/grp_d1838_dy/ds_features.rs` runs this page on SQLite and Postgres (`guide_ds_page`).

## 129. Batches ordered per column, `explain`, a join inside `from_query`

A batch walk over a composite key gives each key column its own direction. `order(o)` is one
direction for every column; `orders([..])` is one per column (`order: [:asc, :desc]`). A different
count is `Error::Configuration` before any statement is sent, and a direction that is not
`BatchOrder::Asc` / `Desc` does not compile (Rails' `order: :invalid` is a runtime `ArgumentError`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; raw::execute("CREATE TABLE bx_books (author_id INTEGER, id INTEGER, title TEXT, PRIMARY KEY (author_id, id))").run().on(&db).await?; for (a, i) in [(1, 1), (1, 2), (2, 1), (2, 2)] { Book::new().set(Book::author_id, a).set(Book::id, i).create().on(&db).await?; } run(&db).await }
# #[model(table_name = "bx_books", primary_key = (author_id, id))]
# pub struct Book { pub author_id: i32, pub id: i32, pub title: Option<String> }
# async fn run(db: &Db) -> Result<()> {
// (author_id, id) walked author ascending, id descending, two rows at a time.
Book::query().batch_size(2).in_batches().orders([BatchOrder::Asc, BatchOrder::Desc])
    .each_record(async |book| { /* .. */ Ok(()) }).on(db).await?;

// `start:` and `finish:` are keys, inclusive, in walk order.
let batches = Book::query().batch_size(2).in_batches().orders([BatchOrder::Asc, BatchOrder::Desc])
    .start((1, 2)).finish((2, 2)).load(true).all().on(db).await?;
let sizes: Vec<u64> = batches.iter().map(|b| b.len()).collect();
assert_eq!(sizes, [2, 1]); // (1, 2) (1, 1), then (2, 2)
# Ok(()) }
```

`cursor(Post::title)` or `cursor((Post::author_id, Post::id))` walks by other columns than the key:
typed columns, whose `start` and `finish` are their values (a pair for two columns, so a missing half
does not compile). The columns must include the primary key or cover a full unique index (a partial or
expression index does not count), or the walk fails with `Error::Configuration` ("`:cursor` must include a
primary key or other unique column(s)"). The indexes are read once per pool; `db.clear_schema_cache()`
makes the next walk read them again after you change one.

`in_batches().record_count()` and `.batch_count()` say how many rows and how many batches the walk hands over, with one
`COUNT`: Rails' `find_each.size` and `find_in_batches.size`.

The condition for the next batch is Rails' own: `a > ? OR a = ? AND b < ?` (strict on every column
but the last, each in its column's direction), on both databases. A query that carries an order of its
own has it dropped by the walk, with a `tracing` warning (target `loco_orm::batches`); `error_on_ignore(true)`
fails instead, and `db.set_error_on_ignored_order(true)` (`ActiveRecord.error_on_ignored_order`) makes that the
default for every walk of the pool, `find_in_batches` included (it is `in_batches(..).load(true)`). Rows already loaded are cut in memory with `loaded.in_batches(of)` (`None` after `reset`; no executor is taken, so no
statement can be sent; `.start(..)`, `.finish(..)`, `.orders([..])`, `.all()`), or `loaded_batches_by(rows, of, start, finish, &[..])`.

`query.explain().on(&db)` is `Relation#explain`: it runs the query, then answers `EXPLAIN for: <sql> [["$1", "David"]]`
(`EXPLAIN <sql> ..` on PostgreSQL; no bind list when nothing is bound), a newline, and the database's plan (SQLite `EXPLAIN QUERY PLAN`, `id|parent|notused|detail` per row; PostgreSQL `EXPLAIN`,
pretty-printed as Rails does: `QUERY PLAN` centred over a dash rule two wider than the longest line, each plan
line indented one space, an `(N rows)` footer).
Binds are named by position because a bound value carries no column name. `exec_explain(dialect, queries, plan)`
writes the same text for `(sql, binds)` pairs you collected (for instance from an `ExplainRegistry`) and
a function that answers each plan; `ExplainBind::new("wadus", Value::I32(1))` prints `[["wadus", 1]]`.

`from_query` keeps the order of binds when its subquery has a join and conditions of its own: the join's
condition, the subquery's `WHERE`, then the outer `WHERE`.

`tests/suite_i/grp_aw_correlate/bx_features.rs` runs this page on SQLite and Postgres (`guide_batches`, `cursor_sql`,
`composite_find_in_batches`, `custom_cursor`, `guide_explain`, `from_with_join`).

## 134. Default loads and default joins

Rails' `default_scope { includes(:comments) }` is a **default load list** here: the model names the
relations every `Model::query()` loads, and the output type has the accessors.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; let p = Post::new().set(Post::title, "a").create().on(&db).await?; Comment::new().set(Comment::post_id, p.id).set(Comment::body, "b").create().on(&db).await?; run(&db).await }
# #[model(table_name = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# #[model(table_name = "posts", default_load = [comments])]
# #[has_many(comments: Comment, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
let posts = Post::query().order(Post::id.asc()).all().on(db).await?;
assert_eq!(posts[0].comments().len(), 1);  // already read: no statement
let found = Post::filter(Post::title.eq("a")).first().on(db).await?;   // loaded too
# Ok(()) }
```

`Model::query()`, `filter()` and `none()` start from the list. `Model::all`, `first`, `find_by`, `count`, `exists`,
`paginate` and `ids` start from the plain query and return plain rows: they skip the list. `Post::unscoped()` and
`query().unscope_loads()` read the rows alone (Rails `unscoped` / `unscope(:includes)`), and the
type has no accessor then. `includes(..)` adds a relation to the default ones; naming one twice does
not compile. `unscope(Clause::..)` never removes the list (it is in the type); `unscope_loads()` does. The relation is a preload (a second statement), as `includes` is without a
reference; the names are identifiers of relations of the same model, never strings.

**A default scope may join.** The function returns `Query<Self, impl Sized>`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<LivePost>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; run(&db).await }
#[model(table_name = "sc_posts", default_scope = approved)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct LivePost { pub id: Id<LivePost>, pub title: String }
# #[model(table_name = "sc_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<LivePost>, pub body: String }
fn approved(q: Query<LivePost>) -> Query<LivePost, impl Sized> {
    q.joins(LivePost::comments).filter(Comment::body.eq("ok"))
}
# async fn run(db: &Db) -> Result<()> {
assert!(LivePost::query().to_sql(db.dialect())?.contains(r#"INNER JOIN "sc_comments""#));
# assert_eq!(LivePost::query().count().on(db).await?, 0);
# Ok(()) }
```

The join and its condition are part of every read, `count`, `update_all` and `delete_all` of
`LivePost`; `unscoped()` reads past them. A default scope that orders by a referenced table
(`includes(:developer).order("developers.name").references(:developer)`) is
`q.left_joins(..).order(Developer::name.asc())`. Joining an association whose target
has a default scope puts the scope in the join's `ON`.

A load read from the same statement (`eager_load`) is `default_eager_load = [..]`
([associations-loading, section 356](associations-loading.md#356-default_eager_load-the-association-comes-from-the-scopes-own-join)), and a
default `select` is `narrow_select` ([section 169](#169-a-scope-that-narrows-the-select-list-reselect-and-merge_select)).

`tests/suite_a/grp_qgen_sr/sc_default_load_features.rs` runs this page on SQLite and Postgres (`guide_sc_page`).

## 166. Date parts, `extract`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; raw::execute("INSERT INTO events (occurred_at) VALUES ('2024-05-06 07:08:09')").run().on(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{cast, extract, DatePart};

let years = Event::query()
    .select(cast::<i64, _>(extract(DatePart::Year, Event::occurred_at)))
    .all().on(db)
    .await?;
assert_eq!(years, [Some(2024)]);
# Ok(()) }
```

Rails' Arel `Arel::Nodes::Extract` (`attr.extract("year")`, `.as("y")`). `extract(DatePart::Year, col)` renders
`EXTRACT(YEAR FROM "events"."occurred_at")` on PostgreSQL, the text Arel's ToSql writes. SQLite has no `EXTRACT`, so there the
part is read with `strftime` ([connections-and-schema, section 237](connections-and-schema.md#237-portable-date-parts-sqlite-extract)). The part is a closed enum (`Year`, `Month`,
`Day`, `Hour`, `Minute`, `Second`, `DayOfWeek`, `DayOfYear`, `Epoch`, `Date`), never a string. The expression is `i64`
and nullable, as sent: PostgreSQL 14+ answers `numeric`, so wrap it in `cast::<i64, _>(..)` when you read it into an
integer. `Date` is Arel's text only: PostgreSQL has no such field and refuses it, and on SQLite it is a date, not an
integer. Use `date(..)` ([section 177](#177-the-date-of-a-timestamp-date)) for the calendar date.

## 167. `CUBE`, `ROLLUP` and `GROUPING SETS`

PostgreSQL can group by several dimensions in one pass. `cube`, `rollup` and `grouping_sets` take a tuple of
columns and go to `group`; `together` makes one parenthesised dimension out of several columns. SQLite has none
of these and answers `Error::Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::*;

// GROUP BY ROLLUP ("users"."name", "users"."active")
let totals = User::query()
    .group(rollup((User::name, User::active)))
    .select(count_of(User::id));

// GROUP BY CUBE (("users"."name"), ("users"."active", "users"."created_at"))
let cells = User::query()
    .group(cube((together((User::name,)), together((User::active, User::created_at)))))
    .select(count_of(User::id));
# Ok(()) }
```

Rails: `Arel::Nodes::Cube`, `RollUp` and `GroupingSet` over an array of attributes or `Grouping` nodes.

## 169. A scope that narrows the select list, `reselect` and `merge_select`

Rails `default_scope { select(:name) }` narrows every query of the model. In Loco a scope is still
`fn(Query<Shop>) -> Query<Shop>`; it narrows with `narrow_select`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
fn names_only(q: Query<Shop>) -> Query<Shop> {
    q.narrow_select(Shop::name)
}
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Shop>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# Shop::new().set(Shop::name, "South").create().on(db).await?;
assert!(names_only(Shop::query()).all().on(db).await.is_err()); // the query no longer reads whole records
let rows = names_only(Shop::query()).select(Shop::id).all().on(db).await?; // name, id
let ids = names_only(Shop::query()).reselect(Shop::id).all().on(db).await?; // id only
let n = names_only(Shop::query()).count().on(db).await?; // counts the name column
assert_eq!((rows.len(), ids.len(), n), (1, 1, 1));
# Ok(()) }
```

`select` adds to a narrowed list, `reselect` replaces it, and a merge or a join ignores it. **merge_select**
(`posts.merge(comments.select(:body))`) merges another projection's conditions and appends its columns:
`Shop::query().joins(Shop::items).select(Shop::name).merge_select(Item::query().select(Item::name))` reads
`(String, String)` rows. `tests/suite_c/grp_m2_q5/mg_query_features.rs` runs this page (`guide_narrowed_scope`).

A projected select can also carry loads: `Post::query().select(upper(Post::title)).eager_load(Post::comments)`
joins the relation (rows stay the projected value), while `.includes(Post::comments)` is a no-op there: a value has no record to hold the loaded rows.

## 170. Lateral joins, `join_lateral`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_owners")]
# pub struct Owner { pub id: Id<Owner>, pub name: String }
# #[model(table_name = "qc_bar", primary_key = none)]
# pub struct Bar { pub id: Id<Owner> }
# async fn run(db: &Db) -> Result<()> {
let sub = Owner::filter(Owner::name.like("a%")).select(Owner::id);
let names = Owner::query()
    .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(Owner::id))
    .select(Owner::name)
    .all().on(db)
    .await?;
# Ok(()) }
```

Rails' Arel `Arel::Nodes::Lateral` (`LATERAL (select) alias`). `join_lateral` is `join_derived` with the `LATERAL`
keyword: `INNER JOIN LATERAL (select) AS "bar" ON ..`, the alias being the table name of the shape `Bar`;
`left_join_lateral` is the `LEFT JOIN` form and makes the shape optional. It renders the same text on every dialect, as
Arel's ToSql does: PostgreSQL runs it, SQLite rejects it when the statement runs. `tests/suite_e/grp_correlated_d176/cw_lateral.rs` runs this page
(`guide_lateral`).

## 171. Named windows

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::{count_of, Window};
# async fn run(tx: Transaction<'_>) -> Result<()> {
let rows = Order::query()
    .window("w", Window::new().partition_by(Order::customer_id).order(Order::id))
    .select((Order::id, count_of(Order::id).over(Window::named("w"))))
    .all().on(&tx)
    .await?;
// SELECT .., COUNT("orders"."id") OVER "w" FROM "orders" WINDOW "w" AS (PARTITION BY .. ORDER BY ..)
# Ok(()) }
```

`window(name, def)` defines a window once for the whole select; `Window::named(name)` refers to it. A frame with
only a start (`Frame::rows_from(Bound::Preceding(5))`) renders `ROWS 5 PRECEDING`. Rails: `Arel` `window`, `over`.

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
containment test of a `Json<T>` expression (`JsonDoc::contains`, `@>`) is PostgreSQL only (`jsonb`); on SQLite it is
`Error::Unsupported`. The typed reads (`JsonPath`: `number_at`, `text_at`, `bool_at`) run on both.

Window frames: `Frame::range_from(start)` is `RANGE start` and `Frame::groups_from(start)` is `GROUPS start`, each running
from `start` to the current row. `Window::named_unquoted(name)` is `Window::named` with the name written as given instead of
quoted: `OVER name` (Arel's `over(Arel.sql("name"))`).

`set_default` returns a `DefaultFilters` guard: dropping it restores the default filters set before.

`Model::insert_select` builds an `InsertSelect`, an `INSERT … SELECT` waiting to run.

## 177. The date of a timestamp, `date`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Issue>(&db).await?; run(&db).await }
# use chrono::{NaiveDate, NaiveDateTime};
# #[model(table_name = "qc_issues")]
# pub struct Issue { pub id: Id<Issue>, pub closed_at: Option<NaiveDateTime> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::{count, date};

// Issue.group("date(closed_at)").order("date(closed_at)").pluck("date(closed_at)", "count(*)")
let per_day: Vec<(Option<NaiveDate>, i64)> = Issue::query()
    .group(date(Issue::closed_at))
    .select((date(Issue::closed_at), count()))
    .order(date(Issue::closed_at))
    .all().on(db)
    .await?;
# Ok(()) }
```

`date(expr)` is the calendar date of a timestamp or date: `date(x)` on SQLite, `CAST(x AS DATE)` on PostgreSQL. It is a
`Date` (`NaiveDate`), NULL for a NULL argument, and works in `select`, `filter`, `group` and `order`.

## 179. Left join a subquery, read its column without `Option`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Variant>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Warehouse>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Level>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Stock>(&db).await?; run(&db).await }
# #[model(table_name = "qc_variants")]
# pub struct Variant { pub id: Id<Variant>, pub sku: String }
# #[model(table_name = "qc_warehouses")]
# pub struct Warehouse { pub id: Id<Warehouse>, pub active: bool }
# #[model(table_name = "qc_levels")]
# #[belongs_to(warehouse: Warehouse)]
# pub struct Level { pub id: Id<Level>, pub variant_id: Id<Variant>, pub warehouse_id: Id<Warehouse>, pub on_hand: i64, pub reserved: i64 }
# #[model(table_name = "qc_stock")]
# pub struct Stock { #[primary_key] pub variant: Id<Variant>, pub available: i64 }
# async fn run(db: &Db) -> Result<()> {
// Variant.joins("LEFT JOIN (SELECT variant_id, SUM(on_hand - reserved) AS available
//                           FROM levels JOIN warehouses .. WHERE active GROUP BY variant_id) stock
//                ON stock.variant_id = variants.id")
//        .select("sku, COALESCE(stock.available, 0)")
use loco_orm::sql::{coalesce, coalesce_joined, sum};

let stock = Level::query()
    .joins(Level::warehouse)
    .filter(Warehouse::active.eq(true))
    .group(Level::variant_id)
    .select((Level::variant_id.as_(Stock::variant), coalesce(sum(Level::on_hand - Level::reserved), 0).as_(Stock::available)));
let rows: Vec<(String, i64)> = Variant::query()
    .left_join_derived::<Stock, _, _, _>(stock, Stock::variant.eq(Variant::id))
    .order(Variant::id.asc())
    .select((Variant::sku, coalesce_joined(Stock::available, 0)))
    .all().on(db)
    .await?;
# Ok(()) }
```

`left_join_derived` joins a select under the shape model `Stock` with an ON condition. A column of a left-joined table
projects as `Option`, and `coalesce` keeps that scope, so `coalesce(Stock::available, 0)` still reads `Option<i64>`.
`coalesce_joined(col, fallback)` is the same `COALESCE`, and the projection is the column's own type (`i64`). Declare the
shape's `SUM` column as the nullable type the select gives (`Option<i64>`), or coalesce inside the subquery as well.

## 180. Cast to a decimal

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Product>(&db).await?; run(&db).await }
# use rust_decimal::Decimal;
# #[model(table_name = "qc_products")]
# pub struct Product { pub id: Id<Product>, pub handle: String, pub price: Decimal, pub compare_at_price_cents: i64 }
# async fn run(db: &Db) -> Result<()> {
// Product.where("compare_at_price_cents > price * 100")   # integer cents against a decimal
use loco_orm::sql::cast;
use rust_decimal::Decimal;

let handles: Vec<String> = Product::filter(
    cast::<Decimal, _>(Product::compare_at_price_cents).gt(Product::price * Decimal::from(100)),
)
.order(Product::handle)
.select(Product::handle)
.all().on(db)
.await?;
# Ok(()) }
```

`cast::<Decimal, _>(expr)` renders `CAST(x AS NUMERIC)` on PostgreSQL and `CAST(x AS REAL)` on SQLite, and the value
decodes as a `Decimal` on both (SQLite reads a `REAL` back as its shortest decimal form, as `decimal` columns do).

**SQLite's precision limit.** SQLite has no exact decimal type: `REAL` is a 64-bit double, about 15-17 significant
digits, and decimal columns are stored the same way. Arithmetic is float arithmetic, so a comparison that is exact on
PostgreSQL can differ in the last bit: `1999 > 19.99 * 100` is true on SQLite (`19.99 * 100` is `1998.9999999999998`)
and false on PostgreSQL. Compare in integer cents (cast the decimal side down, or round) where equality matters.

## 188. Days between two dates, `days_between`

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Job>(&db).await?; let day = |d| Date::from_ymd_opt(2024, 5, d); Job::new().set(Job::due, day(20)).set(Job::started, day(1)).create().on(&db).await?; Job::new().set(Job::due, day(3)).create().on(&db).await?; run(&db).await }
# #[model(table_name = "jobs")]
# pub struct Job { pub id: Id<Job>, pub due: Option<Date>, pub started: Option<Date> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::sql::days_between;

let late = Job::query()
    .filter(days_between(Job::due, Job::started).gt(7))
    .count().on(db)
    .await?;
let days: Vec<Option<i64>> = Job::query().select(days_between(Job::due, Job::started)).all().on(db).await?;
assert_eq!((late, days), (1, vec![Some(19), None]));
# Ok(()) }
```

Rails writes the date subtraction by hand, per adapter (`julianday(date(a)) - julianday(date(b))` on SQLite, `a - b` on PostgreSQL).
`days_between(later, earlier)` is `later - earlier` in whole days, the same number on both: SQLite renders
`CAST(julianday(date(a)) - julianday(date(b)) AS INTEGER)`, PostgreSQL `(CAST(a AS DATE) - CAST(b AS DATE))`. The result is
`i64`, nullable, and NULL when either side is NULL. Both sides are cut to the calendar date first (on both
databases), so timestamps that straddle midnight count as one day apart however few hours separate them. Test: `tests/suite_a/grp_qgen_sr/sr_days_between.rs` (`guide_days_between`).

## 189. Trees, `descendants_of` and `ancestors_of`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Group>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "qc_groups")]
# pub struct Group { #[primary_key] pub code: String, pub parent: Option<String>, pub label: String }
# #[model(table_name = "qc_gitems")]
# pub struct Item { pub id: Id<Item>, pub group_code: String }
# async fn run(db: &Db) -> Result<()> {
let below = Query::<Group>::descendants_of(Group::code, Group::parent, "HARDWARE")
    .order(Group::code)
    .all().on(db)
    .await?;
let path = Query::<Group>::ancestors_of(Group::code, Group::parent, "BOLTM6").all().on(db).await?;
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
PostgreSQL. Test: `tests/suite_a/grp_qgen_sr/sr_tree.rs` (`guide_tree`).

## 190. Blank-padded `char` columns, `char = N`

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Part>(&db).await?; run(&db).await }
#[model(table_name = "parts")]
pub struct Part {
    #[primary_key]
    #[column(char = 6)]
    pub code: String,
    #[column(char = 4)]
    pub bin: Option<String>,
}
# async fn run(db: &Db) -> Result<()> {
Part::new().set(Part::code, "AB").create().on(db).await?;  // stored "AB    "
let part = Part::find("AB").on(db).await?;           // part.code == "AB"
let same = Part::query().filter(Part::code.eq("AB")).sole().on(db).await?;
assert_eq!((part.code.as_str(), same.code.as_str()), ("AB", "AB"));
# Ok(()) }
```

A legacy `CHAR(n)` key holds its text right-padded with spaces, and SQLite and PostgreSQL (`varchar`/`text` holding
padded text) compare it byte for byte, so `"AB"` does not match `"AB    "`. Rails leaves the padding to the app.
`#[column(char = N)]` on a `String` / `Option<String>` field does it: writes and every comparison
(`eq`, `in_list`, `find`, `find_many`, ranges) pad the value to `N` characters, and a record read trims the
trailing blanks, so the app only ever sees `"AB"`. It is a normalizer of its own and does not combine with
`normalize = ..` or `precision`. A native PostgreSQL `char(n)` pads and compares by itself; use it there without the
attribute. `find` runs the key through the model's normalizers, as the other finders do. Test:
`tests/suite_a/grp_qgen_sr/sr_char.rs` (`guide_char`).

## 209. Generate a day series with a recursive CTE

A report that shows every day, including days with no rows, needs the days themselves. Build them with a recursive CTE
over a one-column shape and `add_days`, then LEFT JOIN the facts on the day. Put the fact filters in the ON clause, so a
day with no matching row stays in the result with zero counts.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Hit>(&db).await?; raw::execute("INSERT INTO ds_hits (visitor, at) VALUES (7, '2024-05-02 10:00:00')").run().on(&db).await?; run(&db).await }
# use loco_orm::sql::{add_days, count_distinct, count_of, date, select, val};
# #[model(table_name = "ds_hits")]
# pub struct Hit { pub id: Id<Hit>, pub visitor: i64, pub at: Timestamp }
#[model(table_name = "days", primary_key = none)]
pub struct Day {
    pub day: Date,
}
# async fn run(db: &Db) -> Result<()> {
# let day = |d| Date::from_ymd_opt(2024, 5, d).unwrap();
# let (first, last) = (day(1), day(3));
let days = Query::<Day>::recursive_cte(select(val(first)), |days| {
    days.filter(Day::day.lt(last)).select(add_days(Day::day, 1))
});
let rows: Vec<(Date, i64, i64)> = days
    .left_join_on::<Hit, _, _>(date(Hit::at).eq(Day::day))
    .order(Day::day)
    .group(Day::day)
    .select((Day::day, count_of(Hit::id), count_distinct(Hit::visitor)))
    .all().on(db)
    .await?;
# assert_eq!(rows, [(day(1), 0, 0), (day(2), 1, 1), (day(3), 0, 0)]);
# Ok(()) }
```

`select(expr)` is a table-less `SELECT` used as the base case. `add_days(date, n)` moves a date by a whole number of days
(negative moves back): `date(x, '+1 day')` on SQLite, `CAST(x + INTERVAL '1 day' AS DATE)` on PostgreSQL. Use
`count_of(col)` rather than `count()` on the joined side, so an empty day counts 0.

## 232. Ordering groups, and the model-level shortcuts

A grouped query orders its groups by a grouped column or by an aggregate, with the same
`order` a plain query has (Rails `group(..).order(Arel.sql("COUNT(*) DESC"))`). It comes
before or after `having`, and its terms add to the ones already there:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_order_groups(db: &Db) -> Result<()> {
let busiest: Vec<(Id<Customer>, i64)> = Order::query()
    .group(Order::customer_id)
    .order((count().desc(), Order::customer_id.asc()))
    .select((Order::customer_id, count()))
    .limit(5)
    .all().on(db)
    .await?;
# let _ = busiest;
# Ok(()) }
```

`joins`, `left_joins`, `group` and the one-number calculations (`sum`, `minimum`, `maximum`,
`average`) are methods of a query, and a model type has the same names as shortcuts for
`Model::query().<name>(..)` (Rails `Order.joins(..)`, `Order.group(..)`, `Order.sum(..)`).
A query narrowed by `filter(..)` is still a query, so everything chains after it:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_scoped(db: &Db) -> Result<()> {
let revenue: Option<Decimal> = Order::sum(Order::total).on(db).await?;
let shipped: Option<Decimal> = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .sum(Order::total).on(db)
    .await?;
let per_customer = Order::filter(Order::status.eq(OrderStatus::Shipped))
    .group(Order::customer_id)
    .select((Order::customer_id, sum(Order::total)))
    .all().on(db)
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
and the next begins belongs to one of them. A `Timestamp` is a UTC instant (`chrono::DateTime<Utc>`);
`.date_naive()` is its `Date`.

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

Round once, at the end: summing rounded values is not the rounded sum. A field declared
`#[column(decimal(10, 2))]` is rounded half away from zero when it is written, as in Rails.
Without the attribute a PostgreSQL `numeric(10, 2)` column rounds the same way and SQLite keeps
the digits it is given.

## 235. Joining back to the table you started from

`Author.joins(books: :author)` and `Employee.joins(:manager)` read a table twice. Rails names
the second read for you; so does `joins`: it is read under the alias Rails gives it (`<association>_<table>`,
`managers_employees`), so the statement is valid and the join still narrows the rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::Dialect;
# fn main() -> Result<()> {
let sql = Employee::joins(Employee::manager).to_sql(Dialect::Sqlite)?;
# assert!(sql.contains(r#"INNER JOIN "employees" AS "managers_employees""#), "{sql}");
let back = Author::joins(Author::books).joins(Book::author).to_sql(Dialect::Sqlite)?;
# assert!(back.contains(r#"AS "authors_books""#), "{back}");
# Ok(())
# }
```

Typed columns name the table the query started from, so a condition on `Employee::name` reads the
employee, not the manager. To filter on the aliased read, join it under an alias you choose with
`join_alias` ([section 31](#31-table-aliases-and-self-joins)).

## 330. A row stream over a driver cursor, `stream(db)`

`Query::stream().on(db)` is the typed cursor: one statement, rows decoded as they arrive, no `LIMIT` batching
(Rails' `find_each` without the batches). It returns a `RowStream<M>` with `next()` (`Result<Option<M>>`) and
`each(async |row| ..)` (rows seen). The default and soft-delete scopes apply as for `all`; a query with a join, `includes`
or `readonly` has no `stream`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "stream_notes")]
# pub struct Note { pub id: Id<Note>, pub owner: String, pub qty: i32 }
# async fn run(db: &Db) -> Result<()> {
let mut rows = Note::filter(Note::owner.eq("ann")).order(Note::qty).stream().on(db).await?;
while let Some(note) = rows.next().await? {
    // another statement on `db` takes a second connection of the pool
    let again = Note::find(note.id).on(db).await?;
}
# Ok(()) }
```

- On a `Db` or `Replica` the stream owns one pooled connection until it is drained or dropped; it reads a few rows
  ahead (on PostgreSQL at most 16). Dropping the stream half read ends the statement and returns the connection.
- `on_statement` hears of the statement when it ends: at the last row, at an error, or when the stream is dropped, with the
  rows handed over until then.
- With a pool of one connection, a second pool call while the stream is open (and the read-ahead is full) fails
  `Error::PoolTimeout`; it does not hang. A second `stream` fails at the call.
- On a `Transaction` or `Savepoint` one connection cannot serve two statements, so the rows are read first and then
  iterated; writes made on the transaction inside the loop work.

## 355. A `default_scope` that joins, and joining to a scoped model

Rails' `default_scope { joins(:author).where(authors: { active: true }) }` is a `default_scope`
that joins. `#[model(default_scope = ..)]` takes a path to a function **or a closure**, and the
scope may join: `Model::query()` applies the join and its condition to every read.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; let live = Author::new().set(Author::name, "ann").set(Author::active, true).create().on(&db).await?; let gone = Author::new().set(Author::name, "bob").set(Author::active, false).create().on(&db).await?; for (a, t) in [(gone.id, "x"), (live.id, "y")] { Post::new().set(Post::author_id, a).set(Post::title, t).create().on(&db).await?; } guide_scope_join(&db).await }
#[model(table_name = "sj_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }

#[model(table_name = "sj_posts", default_scope = |q| q.joins(Post::author).filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }

#[model(table_name = "sj_comments")]
#[belongs_to(post: Post)]
pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }

// A named function works the same; its return type is `Query<Self, impl Sized>`.
fn with_live_author(q: Query<Note>) -> Query<Note, impl Sized> {
    q.joins(Note::author).filter(Author::active.eq(true))
}
#[model(table_name = "sj_posts", default_scope = with_live_author)]
#[belongs_to(author: Author)]
pub struct Note { pub id: Id<Note>, pub author_id: Id<Author>, pub title: String }

# async fn guide_scope_join(db: &Db) -> Result<()> {
let live = Post::query().count().on(db).await?;      // SELECT COUNT(*) FROM sj_posts INNER JOIN sj_authors
                                                //   ON .. WHERE sj_authors.active = ?
let all = Post::unscoped().count().on(db).await?;    // no join, no condition
let one = Post::query().find(1).on(db).await;      // NotFound for a post of an inactive author
let n = Post::query().change().set(Post::title, "x").update_all().on(db).await?;
let m = Post::query().delete_all().on(db).await?;
assert_eq!((live, all, n, m), (1, 2, 1, 1));
assert!(matches!(one, Err(Error::NotFound { .. })));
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
is `NotFound` to write (Rails answers `true` and writes nothing: `update` returns the stored record here, so there must be one; `reload` raises `RecordNotFound` in both). `reload_unscoped` and `unscoped()` skip it.

**Joining to a scoped model.** `joins`, `left_joins`, `eager_load`, `includes`, `related` and the
preloads read the target's scope: its condition goes in the ON of the join, and the scope's own
join comes with it.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; guide_scope_join_to(&db).await }
# #[model(table_name = "sj2_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub active: bool }
# #[model(table_name = "sj2_posts", default_scope = |q| q.joins(Post::author).filter(Author::active.eq(true)))]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author> }
# #[model(table_name = "sj2_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post> }
# async fn guide_scope_join_to(db: &Db) -> Result<()> {
// INNER JOIN sj2_posts ON sj2_posts.id = sj2_comments.post_id
//   INNER JOIN sj2_authors ON sj2_authors.id = sj2_posts.author_id AND sj2_authors.active = ?
let a = Comment::query().joins(Comment::post).count().on(db).await?;
let b = Comment::query().left_joins(Comment::post).count().on(db).await?;     // LEFT JOIN sj2_posts, same ON
let c = Comment::query().join_unscoped(Comment::post).count().on(db).await?;       // only sj2_posts
let d = Comment::query().left_join_unscoped(Comment::post).count().on(db).await?;  // LEFT, only sj2_posts
# let _ = (a, b, c, d);
# Ok(()) }
```

`join_unscoped` and `left_join_unscoped` drop the target's scope **including
its joins**; the STI `type IN` and the soft-delete term stay. `includes(Comment::post.unscoped())`
and `related_unscoped` do the same for a preload and a lazy read.

What this does not do, and why:

- **`left_joins` keeps the scope's own join `INNER`.** `LEFT JOIN sj_posts .. INNER JOIN
  sj_authors ..` narrows the comments to those whose post is visible, as Rails' `includes` with
  a joining scope does. A comment with no post is lost with the hidden ones. Use
  `left_join_unscoped` to keep every comment.
- **A preload of a required `belongs_to` whose target is hidden** is `Error::NotFound`
  (`includes(Comment::post)`), not a missing association; make the association optional or use
  `includes(Comment::post.unscoped())`.
- **A scope that joins the table the statement already reads** (`Author::query().joins(Author::posts)`
  with `Post`'s scope joining `sj_authors`) aliases the scope's join (`authors_sj_posts`),
  and its condition still names `sj_authors`, the outer table, as Rails leaves it.
- **A same-statement eager default** (Rails `default_scope { includes(:author).references(:author) }`)
  is `default_eager_load = [author]`, [associations-loading, section 356](associations-loading.md#356-default_eager_load-the-association-comes-from-the-scopes-own-join). `default_load = [author]` stays the two-statement form.

`tests/suite_b/grp_a1_au/ar_scope_join.rs` runs this page on SQLite and Postgres and checks the statements.

## 401. Event-sourced projections: windows, causation chains, buckets

An append-only `events` table (`stream_id`, `seq`, `payload` json, `caused_by` self-reference) is
read four ways, all typed; the `auditlog` corpus app runs each against ActiveRecord.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::expr::{Window, first_value, last_value, lag_by, lag_or, lead_or, ntile, row_number};

// every window helper takes a Window; build one per use with a macro (Window is generic)
macro_rules! per_stream { () => { Window::new().partition_by(Event::stream_id).order(Event::seq.asc()) } }

let n   = row_number().over(per_stream!());          // 1, 2, 3 .. per stream
let prv = lag_by(Event::kind, 2).over(per_stream!()); // Nullable: NULL for the first two rows
let nxt = lead_or(Event::seq, 1, -1).over(per_stream!()); // NotNull: -1 past the last row
let q   = ntile(4).over(Window::new().order(Event::id.asc())); // quartile 1..4
let _ = Event::query().select((n, prv, nxt, q));
# Ok(()) }
```

`lag_by`/`lead_by` take an offset and return a nullable column; `lag_or`/`lead_or` add a default and
return a not-null one. `last_value` needs an explicit frame, because the default
frame ends at the current row and it would just echo it:
`.frame(Frame::rows(Bound::UnboundedPreceding, Bound::UnboundedFollowing))`.

**Projection rebuild.** "Newest event per stream" is a derived table over `row_number` (a window
cannot sit in `WHERE`): `Query::<Ranked>::derived(select)` with `.as_(Ranked::rn)`, then filter
`rn = 1`. Fold the sums with `group`, upsert into `snapshots`, and rerun: the rebuild is idempotent.

**Causation chains.** `Query::<Chain>::recursive_cte(base, |q| q.join_on::<Event, _, _>(..).select(..))`
walks `caused_by` upward (ancestors of one event) or downward (descendants per root, then
`group(root).having(count > 1)`). Carry a `depth` column so the result is orderable.

**Time buckets.** `date_trunc(TruncUnit::Day, Event::occurred_at)` (unit first) with `FILTER`
sums; the same code renders `date_trunc` on PostgreSQL and a `strftime` form on SQLite.

**Append-only.** A trigger refusing UPDATE/DELETE surfaces through `Error`; match on the message
or label, not on a driver code. `seconds_between` on SQLite rounds to the millisecond before
truncating, so a whole 5 s gap is 5, not 4 (negative fractions still truncate toward zero, PG floors).

## 410. Row-value ordering, the keyset predicate

```rust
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
    .order(Book::created_at)
    .order(Book::id)
    .limit(25)
    .all().on(db)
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
`tests/suite_e/grp_correlated_d176/d1155_row_compare.rs` runs it on both backends and pins the SQL. Here the page's last
key is yours to carry; `Query::keyset` ([section 6](#6-limit-and-offset)) carries it for you, and takes mixed directions and
nullable columns.

## 411. Numeric promotion: decimal × integer, and integers of different widths

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Product>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<StockLevel>(&db).await?; run(&db).await }
# use loco_orm::sql::{min, sum};
# #[model(table_name = "kpi_products")]
# #[has_many(stock_levels: StockLevel)]
# pub struct Product { pub id: Id<Product>, pub unit_cost: Decimal, pub reorder_point: i32 }
# #[model(table_name = "kpi_stock_levels")]
# #[belongs_to(product: Product)]
# pub struct StockLevel { pub id: Id<StockLevel>, pub product_id: Id<Product>, pub on_hand: i32 }
# async fn run(db: &Db) -> Result<()> {
// Product.joins(:stock_levels).sum("products.unit_cost * stock_levels.on_hand")
let worth = Product::query()
    .joins(Product::stock_levels)
    .select(sum(Product::unit_cost * StockLevel::on_hand))   // Decimal × i32, no cast
    .first().on(db)
    .await?;

// StockLevel.group(:product_id).having("SUM(on_hand) < MIN(reorder_point)")
let low = StockLevel::query()
    .joins(StockLevel::product)
    .group(StockLevel::product_id)
    .having(sum(StockLevel::on_hand).lt(min(Product::reorder_point)))   // i64 sum < i32 column
    .select(StockLevel::product_id)
    .all().on(db)
    .await?;
# Ok(()) }
```

Rails lets an `integer` column meet a `decimal` one and leaves the promotion to the database. Loco's operators are typed, so
two things used to need `cast::<Decimal, _>(..)` and no longer do:

- **Arithmetic.** `+ - * / %` with a decimal or `f64` on the left accepts an integer (`i16`, `i32`, `i64`) column or
  expression on the right. The result is typed as the decimal or `f64` side, and the SQL is the plain `a * b` Rails writes.
- **Ordering comparisons.** `gt`, `ge`, `lt` and `le` between integer columns or expressions of different widths
  (`sum(..)` is an `i64`, a counter column an `i32`), in either direction.

The integer-first order (`on_hand * unit_cost`), `eq` and `ne` across widths, and a decimal against a `f64` are
[section 412](#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64); two integer widths in
arithmetic and literal values are [section 413](#413-mixed-integer-widths-in-arithmetic-decimal-and-f64-literals).

An integer *expression* is also accepted where a decimal or `f64` one is stored (`set(unit_cost, expr)`), and never the
reverse: a decimal or `f64` is never assigned to an integer column. A `String` against an integer does not compile.
`tests/suite_e/grp_correlated_d176/d1156_promotion.rs` runs the arithmetic and both comparison directions on SQLite and PostgreSQL and pins the SQL.

## 412. The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64`

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; raw::execute("CREATE TABLE items (id INTEGER PRIMARY KEY, qty INTEGER, big INTEGER, price NUMERIC, ratio REAL)").run().on(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<StockLevel>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<LedgerMove>(&db).await?; for (q, b, p, r) in [(3, 3, "10.50", 10.0), (4, 9, "2.00", 2.5)] { Item::new().set(Item::qty, q).set(Item::big, b).set(Item::price, p.parse::<Decimal>().unwrap()).set(Item::ratio, r).create().on(&db).await?; } run(&db).await }
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub qty: i32, pub big: i64, pub price: Decimal, pub ratio: f64 }
# #[model(table_name = "stock_levels")]
# pub struct StockLevel { pub id: Id<StockLevel>, pub on_hand: i32 }
# #[model(table_name = "ledger_moves")]
# pub struct LedgerMove { pub id: Id<LedgerMove>, pub qty: i64 }
# async fn run(db: &Db) -> Result<()> {
# let ledger = LedgerMove::query().select(loco_orm::sql::sum(LedgerMove::qty)).scalar();
// Item.where("qty * price > 30")                      integer first, decimal second
let worth = Item::filter((Item::qty * Item::price).gt(Decimal::from(30))).all().on(db).await?;
// Item.where("qty = big")                             i32 column against an i64 column
let same = Item::filter(Item::qty.eq(Item::big)).all().on(db).await?;
// Item.where("price > ratio")                         decimal column against a f64 column
let above = Item::filter(Item::price.gt(Item::ratio)).all().on(db).await?;
// StockLevel.where.not("on_hand = (SELECT SUM(qty) ...)")   a counter against a ledger sum (i64)
let drift = StockLevel::filter(StockLevel::on_hand.ne(ledger)).all().on(db).await?;
assert_eq!((worth.len(), same.len(), above.len(), drift.len()), (1, 1, 1, 0));
# Ok(()) }
```

Beside the pairs of [section 411](#411-numeric-promotion-decimal--integer-and-integers-of-different-widths), these need no `cast` either, on SQLite and PostgreSQL alike, and the SQL is the bare operator:

- **Integer on the left of a decimal or `f64`.** `qty * price` is a decimal and `qty * ratio` a `f64`, whichever side the
  integer is on. The result type follows one table: equal types stay as they are, an integer meets a decimal as a
  decimal, an integer meets a `f64` as a `f64`, a decimal meets a `f64` as a `f64`. `price * ratio` is therefore a `f64`.
  It nests (`sum(qty * price)` is a decimal sum) and keeps nullability (a nullable side makes the result nullable).
- **`eq` and `ne` take the same widenings as `gt`/`lt`.** An `i32` column equals an `i64` column or an `i64` sum, in
  either direction, and `ne` does the same.
- **Decimal against `f64`.** `gt`, `ge`, `lt`, `le`, `eq` and `ne` between a decimal and a `f64` expression or column,
  either way round, and an integer against a decimal (`qty.gt(price)`).

Integer literals take their column's type (`qty * 2`, `qty.eq(5)`). A `String` against a number does not compile.

`tests/suite_e/grp_correlated_d176/d1157_numeric_pairs.rs` runs all of it on SQLite and PostgreSQL and pins the SQL.

## 413. Mixed integer widths in arithmetic, decimal and `f64` literals

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; raw::execute("CREATE TABLE items (id INTEGER PRIMARY KEY, qty INTEGER, big INTEGER, price NUMERIC, ratio REAL)").run().on(&db).await?; for (q, b, p, r) in [(3, 3, "10.50", 10.0), (4, 9, "2.00", 2.5)] { Item::new().set(Item::qty, q).set(Item::big, b).set(Item::price, p.parse::<Decimal>().unwrap()).set(Item::ratio, r).create().on(&db).await?; } run(&db).await }
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub qty: i32, pub big: i64, pub price: Decimal, pub ratio: f64 }
# async fn run(db: &Db) -> Result<()> {
// Item.where("qty + big > 10")                  i32 column plus i64 column
let wide = Item::filter((Item::qty + Item::big).gt(10_i64)).all().on(db).await?;
// Item.where("price > 5.0")                     decimal column against a f64 literal
let priced = Item::filter(Item::price.gt(5.0_f64)).all().on(db).await?;
// Item.where("ratio < 5.00")                    f64 column against a decimal literal
let low = Item::filter(Item::ratio.lt(Decimal::new(500, 2))).all().on(db).await?;
assert_eq!((wide.len(), priced.len(), low.len()), (1, 1, 1));
# Ok(()) }
```

- **Two integer widths in arithmetic** (`+ - * / %`, either order) give the wider one: `i16` with `i32` is an `i32`, and
  anything with an `i64` is an `i64`. `sum(big * qty)` is therefore an `i64` sum. Integer *literals* still take their
  column's own type, so `qty * 2` infers as before.
- **A decimal or `f64` value** compares with a column of the other numeric type: `price.gt(5.0_f64)`,
  `ratio.ge(Decimal::new(700, 2))`, and likewise `eq`, `ne`, `lt`, `le`. A decimal value also meets an integer column.
  The SQL is the bare operator with one bound parameter, no `CAST`.

`tests/suite_e/grp_correlated_d176/d1158_mixed_widths.rs` runs it on SQLite and PostgreSQL and pins the SQL.

## 426. `#[cte]`: a common table as a type

A window-ranked or recursive select is easier to read when its result has a name. `#[cte]` declares
that name: the struct's fields are the select's columns, in order, and the struct is a read-only model
you can filter, join and order like any other.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::{row_number, Window};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; for (a, v) in [(1, 5), (1, 9), (2, 3)] { Post::new().set(Post::author, a).set(Post::views, v).create().on(&db).await?; } run(db).await }
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub author: i64, pub views: i64 }
#[cte]
pub struct Ranked { pub post_id: Id<Post>, pub author: i64, pub rank: i64 }

# async fn run(db: Db) -> Result<()> {
let top: Vec<Ranked> = Ranked::from(Post::query().select((
        Post::id,
        Post::author,
        row_number().over(Window::new().partition_by(Post::author).order(Post::views.desc())),
    )))
    .filter(Ranked::rank.eq(1))
    .all().on(&db)
    .await?;
# assert_eq!(top.len(), 2);
# Ok(()) }
```

`Ranked::recursive(base, step)` is the `WITH RECURSIVE` form (`step` receives the table so far). The
common table is called `ranked`; `#[cte(name = "top_posts")]` renames it. A select whose columns do not
match the fields' types, in order, does not compile.

## 430. Raw statements: an empty read keeps its columns, `exec_query`, `insert`

`raw::exec_query(sql)` is Rails' `exec_query`: a read returns a `ResultSet` whose `column_names()`
are right even with no rows (the columns of an empty `SELECT` are probed, on SQLite and PostgreSQL);
a write returns an empty set with `affected_rows`; a statement with `RETURNING` returns its rows.
`raw::insert(sql)` returns the new id: `.returning("id")` appends `RETURNING "id"`,
`.read_back(table, "id")` is `insert_returning: false` (the connection's counter is read after the
insert; on a pool the two run in one transaction), and `.id_value(n)` passes a caller-chosen id through.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; raw::execute("CREATE TABLE posts (id INTEGER PRIMARY KEY, title TEXT)").run().on(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let rs = raw::exec_query("SELECT id, title FROM posts WHERE 1 = 0").run().on(db).await?;
assert_eq!(rs.columns(), ["id", "title"]);
let id = raw::insert("INSERT INTO posts (title) VALUES ('a')").returning("id").run().on(db).await?;
assert_eq!(id, Some(1));
# Ok(()) }
```

## 437. `columns_for_distinct`

PostgreSQL requires every `ORDER BY` expression of a `SELECT DISTINCT` to be in the select list.
`raw::quoting::columns_for_distinct(columns, orders)` is Rails' helper for it: each order expression,
stripped of `ASC`/`DESC` and `NULLS FIRST`/`NULLS LAST` and skipping blanks, becomes `expr AS alias_N`
ahead of `columns`.

```rust
# use loco_orm::raw::quoting::columns_for_distinct;
assert_eq!(
    columns_for_distinct("posts.id", &["posts.created_at desc nulls last"]),
    "posts.created_at AS alias_0, posts.id"
);
```

A plain `Query::distinct().order(..)` on a column that is not selected is sent as written, as in Rails: SQLite
answers, PostgreSQL reports `ORDER BY expressions must appear in select list`. Only the limited-ids select of
an eager load under a limit adds the `alias_N` columns.

## 438. `distinct_on`

`Query::distinct_on(cols)` writes PostgreSQL `SELECT DISTINCT ON (cols)`: the first row of each group.
PostgreSQL requires the `ORDER BY` to start with those expressions, so when the ordering does not,
they are prepended ascending. Rails has no such relation method, only Arel's `DistinctOn`. SQLite answers
`Error::Unsupported`.

```rust
# use loco_orm::{prelude::*, Dialect};
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub author: i64, pub score: i64 }
# fn main() -> Result<()> {
// the highest-scoring post of each author
let best = Post::query().distinct_on(Post::author).order(Post::score.desc());
let sql = best.to_sql(Dialect::Postgres)?;
assert!(sql.starts_with(r#"SELECT DISTINCT ON ("posts"."author") "#));
assert!(sql.ends_with(r#"ORDER BY "posts"."author" ASC, "posts"."score" DESC"#));
assert!(matches!(best.to_sql(Dialect::Sqlite), Err(Error::Unsupported { .. })));
# Ok(()) }
```

## 510. DISTINCT with ORDER BY on another column

PostgreSQL refuses `SELECT DISTINCT title ... ORDER BY price`: an order expression must be in the select list. The
statement is sent as written, as in Rails, so it fails there and runs on SQLite. Select the order column too, which
makes it part of the distinct:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, Dialect};
# fn main() -> Result<()> {
let sent = Book::query().distinct().select(Book::title).order(Book::price.desc());
assert_eq!(
    sent.to_sql(Dialect::Postgres)?,
    r#"SELECT DISTINCT "books"."title" FROM "books" ORDER BY "books"."price" DESC"#
);
let both = Book::query().distinct().select((Book::title, Book::price)).order(Book::price.desc());
# let _ = both;
# Ok(()) }
```

## 513. Times with an offset

Rails converts times per attribute through `Time.zone`. A `Timestamp` here is always a UTC instant: convert an offset time
when you set it, and every read returns the same instant in UTC.

```rust
# use loco_orm::prelude::*;
# use chrono::{DateTime, Utc};
# #[tokio::main] async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<UtcTime>(&db).await?; run(db).await }
# #[model(table_name = "utc_times")]
# pub struct UtcTime { pub id: Id<UtcTime>, pub at: Timestamp }
# async fn run(db: Db) -> std::result::Result<(), Box<dyn std::error::Error>> {
let local = DateTime::parse_from_rfc3339("2020-01-01T12:00:00+05:00")?;
let row = UtcTime::new().set(UtcTime::at, local.with_timezone(&Utc)).create().on(&db).await?;
assert_eq!(UtcTime::find(row.id).on(&db).await?.at.to_rfc3339(), "2020-01-01T07:00:00+00:00");
# Ok(()) }
```

SQLite and `i64` overflow (as in Rails): `update_all` with `n + 1` at
`i64::MAX` stores a REAL and the write reports success; the row reads back clamped, and a `sum` over such
rows clamps too. PostgreSQL returns `ValueOutOfRange`. To refuse overflow on SQLite, add a `CHECK`
constraint to the column or use checked math in Rust before the write.

## 548. Partial records: the key, `read`, `present`, and Rails' message

A record read with `select_partial` is a `Partial<M>`. As in Rails, the primary key is always one of its attributes: `select(:name).first.id`
is nil and `attribute_names` is `["name", "id"]`, so `p.read(Topic::id)` is `None` and `p.has(Topic::id)` is true. `p.get(col)` is the
attribute reader and `p[:col]`: a column the select left out is `Error::MissingAttribute`, whose message is Rails' `missing attribute 'age' for Account`.
`p.read(col)` is `read_attribute` (a missing column is `None`, no error) and `p.present(col)` is `attribute_present?` (false for a missing one).

The stringly forms have no typed counterpart and are not built: `assign_attributes("zzz" => 1)` and its `UnknownAttributeError` (a column is its
typed marker, so a name the model lacks does not compile), `a["age"] = "42"` casting a string (a column takes its own type), and
`select("name AS shout")` under a name of its own (a partial carries at most 8 columns: the model's own, or an expression read as one of its
attributes, `val(1).read_as(Topic::virtual_field)`). By name there are `Model::has_attribute("name")` and
`Model::where_attribute("name", "value")`, a condition on a text column (`Error::UnknownAttribute` for a name the model lacks).
`tests/suite_f/grp_xc_xe/xe_partial_attrs.rs` runs it on SQLite and PostgreSQL; the corpus app `attrassign` diffs 14 steps against ActiveRecord.

## 555. Promises chained with `then`

`query.count_async().on(&db).await?.then(|n| n * 2).then(|n| n + 1)` is Rails' `Post.async_count.then { |n| n * 2 }.then { |n| n + 1 }`: each `then` is a handle for the function applied to the result. The query keeps running in the background; the functions run when the last handle is read (`wait().await`) and not at all if the query failed (the read returns its error). `is_scheduled()` is Rails' `pending?`, except that it stays true until the handle is read. `load_async` over a preload (`includes`) loads the association with the rows. `loco-orm-corpus/apps/asyncx2` matches ActiveRecord on SQLite and PostgreSQL.

## 563. Grouped `offset` and calculations over joins and eager loads

`Query::group(..)` takes `.offset(n)` next to `.limit(n)` (Rails `group(..).limit(1).offset(1)`): the groups after the first `n`, in the query's order. A calculation over a joined or `eager_load`ed query counts as Rails does: `count()` counts the joined rows, `count_distinct(Order::id)` the parents, `count_of(col)` skips NULLs (a left join's missing side), and `eager_load(..).count().on(db)` counts distinct parent keys, with a filter on the loaded table, a limit and `ids`. An empty set answers `0` (a sum, a count), `None` (average, minimum, maximum), `[]` (a group, a pluck, `ids`) and `false` (`exists`). `loco-orm-corpus/apps/calcx3` matches ActiveRecord on SQLite and PostgreSQL.

## 580. Names of bulk-write statements

A statement hook sees the model and the verb of a bulk write, as Rails' `payload[:name]` does in its log (`Book Bulk Insert (0.1ms) INSERT ...`):
`Book::insert_all(rows)` is `Book Bulk Insert`, `Book::insert_all([row]).insert()` (Rails `insert`) is `Book Insert`, `Book::upsert(row)` is
`Book Upsert` and `Book::upsert_all(rows)` is `Book Bulk Upsert`. `db.on_statement(|e| e.name())` reads them; `tests/suite_k/grp_xf_z1/xk_statement_names.rs` runs it on SQLite
and PostgreSQL.

## 581. Time zones: `Time.zone`, `TimeWithZone` and zone-aware columns

`loco_orm::zone` is Rails' `Time.zone` and `ActiveSupport::TimeWithZone`. `TimeZone::named("Pacific Time (US & Canada)")` takes Rails' friendly names (all 152 of `TimeZone::MAPPING`) and IANA names;
`TimeZone::hours(1)` is Rails' `TimeZone[1]` (the first named zone at that standard offset). `with_zone(zone, async { .. })` is `Time.use_zone`: inside it `zone::current()` is the zone, else UTC.
A column typed `Attr<ZonedAttr>` (or `Attr<ZonedTimeAttr>` for a `time` column) is a time-zone-aware attribute: assigning `cast("2012-02-20 10:00")` reads the string in the current zone (a blank or invalid one is nil, a string with an
offset keeps it), reading gives a `TimeWithZone` (`utc()`, `time()`, `time_zone()`, `to_rails_string()`), equal to any value at the same instant. A plain `Timestamp` field is the unaware attribute. `tests/suite_k/grp_xf_z1/xk_zone.rs` runs it;
`loco-orm-conformance/tests/at_attribute_methods/zone.rs` ports the Rails rows.

`raw::quoting::quote_with_timezone(&Bind::Timestamp(t), dialect, DefaultTimezone::Local)` writes the literal Rails' `quoted_date(t.getlocal)` writes (the process zone's wall time); `loco-orm-conformance/tests/misc/quoting.rs` runs the `local` rows with `Cx::in_zone`.

## 583. A relation scope that preloads, and grouped hop-by-hop preloads

```rust
# fn main() {}
# mod plain {
# use loco_orm::prelude::*;
# #[model(table_name = "tags")]
# #[has_one(tagging: Tagging)]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag, scope = |q| q.includes(Tag::tagging))]          // Rails: `-> { includes(:tagging) }`
pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Id<Tag>,
    /* .. */
}
# }
# mod inverse {
# use loco_orm::prelude::*;
# #[model(table_name = "tags")]
# #[has_one(tagging: Tagging)]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag, scope = |q| q.includes(Tag::tagging), inverse_of = tagging)] // the inverse already holds it
pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Id<Tag>,
    /* .. */
}
# }
```

Preloading `tag` also reads `Tag::tagging` for the tags that came back (one statement, merged with any sibling that reads the same
rows); `inverse_of = tagging` is Rails' automatic scope inversing: the rows already carry `tagging`, so the statement is not sent.
In a `Preloader`, a `distinct` `through` relation (`has_many :similar_posts, -> { distinct }, through: :tags, source: :tagged_posts`)
is read stage by stage with a `SELECT DISTINCT` last stage, and the stages two branches share (`mary.similar_posts` and
`mary.favorite_authors.similar_posts`) are one statement each. `loco-orm-conformance/tests/associations_preload/associations_as.rs`
(`test_preload_can_group_multi_level_ping_pong_through`) counts 9 statements, and 8 with the inverse declared, as Rails does.

A `belongs_to` over a text column (`pub author_id: Option<String>`, Rails' `postesques.author_id`) reads it as the target's integer key
(`" 12 "` is 12; a value that is not an integer reaches no row), so a preload sends `authors.id IN (12)` on SQLite and PostgreSQL. Two
includes whose scopes read the same SQL but preload different relations stay two statements (`test_preload_does_not_group_same_class_different_scope`:
2 statements, and 3 when one scope preloads `author_address`).

## 582. SQL text where the typed builders have no spelling

```rust
# use loco_orm::{prelude::*, Dialect};
# use loco_orm::raw::InsertValue;
# use loco_orm::sql::raw_expr;
# #[model(table_name = "foos")]
# pub struct Foo { pub id: Id<Foo> }
# #[model(table_name = "bar")]
# pub struct Bar { pub id: Id<Bar> }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Foo>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Bar>(&db).await?; raw::execute("CREATE TABLE users (name TEXT DEFAULT 'none', foo INTEGER, bar INTEGER)").run().on(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
// A value written as SQL text, unescaped: `INSERT INTO "users" ("name") VALUES ('david'), (DEFAULT)`.
// (PostgreSQL; SQLite has no `DEFAULT` in a row.)
let (sql, _) = raw::insert_values("users").columns(["name"])
    .row([InsertValue::literal("'david'")])
    .row([InsertValue::literal("DEFAULT")])
    .to_sql_with_binds(Dialect::Postgres)?;
assert_eq!(sql, r#"INSERT INTO "users" ("name") VALUES ('david'), (DEFAULT)"#);
raw::insert_values("users").columns(["name"]).row([InsertValue::bound("david")]).run().on(db).await?;
raw::update("users").set_sql("foo = bar").run().on(db).await?;   // UPDATE "users" SET foo = bar
// A common table named by text, no column list: WITH expr1 AS (SELECT * FROM "bar") SELECT * FROM expr1
let rows = Foo::query().from_raw("expr1").select(raw_expr::<i64>("*"))
    .with_text_cte("expr1", Bar::query().select(raw_expr::<i64>("*")));
assert_eq!(rows.to_sql(Dialect::Sqlite)?, r#"WITH expr1 AS (SELECT * FROM "bar") SELECT * FROM expr1"#);
# Ok(()) }
```

`RawCond::literal()` makes Arel's `BoundSqlLiteral` checks (mixed binds, wrong count, missing name) and `Query::joins_text("")` refuses blank text
(`Error::Configuration`, Arel's `EmptyJoinError`).
`min_distinct` / `max_distinct` join `sum_distinct` and `avg_distinct`.

## 595. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Expressions**

| Name | What it is |
|---|---|
| `ArrayFuncs` | `array_append`, `array_prepend`, `array_remove`, `array_cat` and `cardinality`, on every `Vec<T>` array expression (PostgreSQL only; on SQLite each is `Error::Unsupported`). |
| `array_append` | `array_append(self, value)`. |
| `array_cat` | `array_cat(self, other)`. |
| `array_prepend` | `array_prepend(value, self)`. |
| `array_remove` | `array_remove(self, value)`: every element equal to the value goes. |
| `cardinality` | `cardinality(self)`: the number of elements (0 for an empty array). |
| `in_list_nullable` | Rails `where(col: [1, nil])` (`ArrayHandler`): the values that are there go in `IN (..)`, and a `None` among them adds `OR self IS NULL`. |
| `in_values` | Arel's `attribute.in([..])`: always `self IN (..)`, even for one value (`in_list` writes `= v` for one, as Rails' `ArrayHandler` does). |
| `not_in_range` | Arel's `not_between`: the rows outside a Rust range. An infinite end is no bound, here and in `in_range`: `0.0..f64::INFINITY` is `>= 0.0`. |
| `not_in_values` | Arel's `attribute.not_in([..])`: always `self NOT IN (..)`, even for one value. |
| `to_dot` | The Graphviz text of this expression's node tree (Rails `Arel::Visitors::Dot`). |
| `typed_as` | Read an expression through an attribute type, with no change to the SQL, as Rails types a plucked column or a select alias by the attribute of the same name. |
| `unqualified_column` | A column named by a bare symbol that the model does not declare (Rails `Author.select(:status).joins(:books)` when `status` is a column of a joined table): written as the name alone. |

**Query builders and relations**

| Name | What it is |
|---|---|
| `BindCollector` | Rails `Collectors::Bind`: the values bound to the placeholders, in order. |
| `ExtensionSet` | What Query::extending takes: one Extension, a tuple of them, or `()`. |
| `QueryValues` | A snapshot of what a query holds (Rails `relation.values`); changing it does not touch the query. |
| `ReadAs` | An expression read into a `Partial` row under an attribute of the model; what `read_as` makes. |
| `ReadAsAttribute` | The trait that gives every expression `read_as`. |
| `Retryable` | A collector that carries the `retryable` flag. |
| `SqlString` | Rails `Collectors::SQLString`: the statement text. |
| `average_async` | Start `AVG(expr)` in the background (Rails `async_average`). |
| `create_with_values` | Rails `create_with_value`: the column values a new row of this query starts with, by column name. |
| `delete_all_dot` | The Graphviz text of the `DELETE` that `delete_all` would send for this query. |
| `first_async` | Start reading the first selected row in the background (Rails `async_pick`). |
| `first_or_fail` | The first row by key order, or `Error::NotFound` (Rails `first!`). |
| `first_or_initialize_with` | first_or_initialize whose new row is built only when no row matched. |
| `group_records` | `GROUP BY` on a query that still reads whole records, with its loads (Rails `Developer.includes(projects: :developers).group("developers.id, ..")`). |
| `group_values` | Rails `group_values`: the columns the query groups by, by name. |
| `ids_async` | Start reading the keys in the background (Rails `async_ids`). |
| `insert_dot` | The Graphviz text of an `INSERT` into this query's table (no values yet). |
| `is_empty_scope` | Rails `empty_scope?`: the query says nothing, as `unscoped()`; `false` for a model with a default scope, and for a query with a load. |
| `last_or_fail` | The last row by key order, or `Error::NotFound` (Rails `last!`). |
| `limit_value` | The row limit (Rails `limit_value`, Arel `taken`): `None` without one. |
| `maximum_async` | Start `MAX(expr)` in the background (Rails `async_maximum`). |
| `merge_with` | Merge a scope given as a closure (Rails `relation.merge(-> { select(:foo) })`): `query.merge_with(\|q\| q.select(Post::title))`. |
| `minimum_async` | Start `MIN(expr)` in the background (Rails `async_minimum`). |
| `offset_value` | The row offset (Rails `offset_value`, Arel `offset`): `None` without one. |
| `order_values` | Rails `order_values`: each order term as text. |
| `persisted` | Whether a row matched (Rails `persisted?`): the opposite of new_record. |
| `read_as` | `val(1).read_as(Topic::virtual_field)`: read an expression as an attribute of the row (Rails `select("1 AS virtual_field")` read as records). |
| `scope_opt` | A scope that may answer nothing (Rails `scope :x, -> { .. }` whose body returns `nil`): `None` keeps the query as it is. |
| `scoping_all_queries` | `scoping` that also applies to the record's own `UPDATE`, `DELETE` and reload, and to the association reads made through `Scoped::apply` (Rails `relation.scoping(all_queries: true)`). |
| `scoping_with` | A nested `inner.scoping(all_queries: ..)`; inside a scope that applies to all queries, `false` is `Error::Configuration`. |
| `select_values` | The select list as Rails' `select_values` reads it: a column by its name, an alias by its alias, a SQL fragment by its text, anything else by `"?"`. |
| `set_retryable` | Set the flag. |
| `source_text` | The source text from_raw / from_text set (Rails `Table.new(Arel.sql(..)).name`). |
| `substitute_binds` | Rails `Collectors::SubstituteBinds`: the statement text with each placeholder (`?` or `$n`, outside quotes) replaced by what `quote` makes of its value. |
| `sum_async` | Start `SUM(expr)` in the background (Rails `async_sum`). |
| `to_cte` | This select as a common table named `name` (Arel `TableAlias#to_cte`). |
| `try_update` | `update` without stopping at a failure (Rails `relation.update(attrs)`, not `update!`): every row is tried and answered with its own outcome. |
| `unscope_default_of` | Take the terms the default scope of a joined model `J` adds off this query (Rails `FirstPost.unscoped { .. }` around the read). |
| `update_all_dot` | The Graphviz text of an `UPDATE` of this query's rows (no assignments yet). |
| `where_values_in` | The lists the query's `IN` conditions pin (Rails `where_values_hash` for `where(title: [..])`): the column's name and each bound value, for every top-level `AND`ed `IN`. |
| `with_related` | Each row with the record its `belongs_to` key names (Rails `select(..).group(..).includes(:author)`), in one extra statement. |
| `with_seeded` | Keeps the query as it is: `related(..)` of an `as =` relation already hands its rows the record they came from (Rails `inverse_of`). |
| `with_text_cte_recursive` | with_text_cte as `WITH RECURSIVE` (Rails `manager.with(:recursive, ..)`). |
| `with_text_cte_sql` | with_text_cte whose body is SQL text written as is (`WITH expr1 AS (SELECT * FROM bar)`). |

**Raw SQL builders**

| Name | What it is |
|---|---|
| `Fragments` | A run of SQL fragments joined by spaces (Arel's `Nodes::Fragments`, what `Arel.sql("a") + Arel.sql("b")` builds): compared by what it renders. |
| `ListItem` | One item of RawCond::bind_items: a value, or a raw condition with its own binds. |
| `QualifiedName` | A schema-qualified name (Rails `PostgreSQL::Name`): the schema is optional, a part given quoted (`"quoted_table"`) is held unquoted, `Display` is `schema.name`. |
| `RawCompound` | Rails `Arel::Nodes::Union` / `UnionAll` over SQL texts: `( left UNION right UNION topright )`. |
| `RawDelete` | `DELETE FROM t WHERE ..` written from SQL text (Rails `DeleteManager`); built by delete_from. |
| `RawInsertValues` | `INSERT INTO t (cols) VALUES (..), (..)` where a value may be SQL text written unescaped (Rails `create_values_list([[1, Arel.sql("DEFAULT")]])`); built by `insert_values`. |
| `RawSelect` | A `SELECT` written from parts of SQL text with no model behind it (Rails `SelectManager` with a `StringJoin` and no table: `SELECT FROM 'foo'`); built by `select_text`. |
| `RawUpdate` | `UPDATE t SET <text>` where the assignment is SQL text written as is (Rails `UpdateManager#set(Arel.sql("foo = bar"))`); built by `update`. |
| `abstract_bool` | A boolean written as Rails' abstract `Quoting` writes it, in place: `'t'` or `'f'` (`quoted_true` / `quoted_false`). |
| `abstract_quote_string` | `quote_string` of Rails' abstract `Quoting` (the one an adapter without its own override inherits): the backslash is doubled first, then `'`. |
| `abstract_quote_text` | `quote` of a text value on the abstract `Quoting`: the string quoted with abstract_quote_string. |
| `bind_items` | Bind the next `?` to a list whose items are values or raw conditions with binds of their own (Rails `Arel.sql("?", [1, 2, Arel.sql("?", 3)])`, written `?, ?, ?`). |
| `bind_list` | Bind the next `?` to a list: it becomes `?, ?, ?` (Rails `where("id IN (?)", [1, 2, 3])`); an empty list is `NULL`. |
| `bind_named` | Bind the marker `:name` (Rails `where("qty > :min", min: 1)`); a `::` cast is left alone and a name used twice takes the value twice. |
| `bind_named_list` | Bind the marker `:name` to a list (`:ids` in `id IN (:ids)`); an empty list is `NULL`. |
| `bind_named_null` | Bind the marker `:name` to NULL. |
| `bind_named_sql` | bind_sql for the marker `:name`. |
| `bind_sql` | Fill the next `?` with SQL written as it is, not quoted: Rails passing a relation (`sanitize_sql_array(["id in (?)", posts])`) or an `Arel.sql` as a value. |
| `declared_type` | The type of the column the driver declared (Rails `result.column_types[name]`): `None` for an unknown column or one whose declared type is none of `CastType`'s. |
| `declared_type_at` | `declared_type` by position (Rails `result.column_types[0]`). |
| `delete_from` | Start a raw `DELETE` from `table`. |
| `distinct_on_sql` | `DISTINCT ON ( text )` (PostgreSQL; Arel `DistinctOn`), the text written as is. |
| `extract_table_ref_from_insert_sql` | Rails `extract_table_ref_from_insert_sql`: the table an `INSERT INTO <table> ..` writes to, a quoted name (`"table-with-hyphen"`) read whole and unquoted. |
| `from_sql` | The source after `FROM`, written as is. |
| `group_sql` | A grouping key written as SQL text. |
| `having_sql` | A `HAVING` condition written as SQL text, `AND`ed with the others. |
| `id_value_of` | The id the caller already chose, of any type (`insert(sql, nil, nil, "vuvuzela")`): the insert runs and run_value answers it as given. |
| `key_sql` | The key column the update selects its rows by (Rails `UpdateManager#key`): with an order or a limit the statement is `UPDATE t SET .. WHERE key IN (SELECT key FROM t .. LIMIT n)`. |
| `native_database_types` | Rails' `native_database_types` keys: the column types a migration may name (`t.<type>`), in the adapter's order. |
| `order_sql` | An ordering term written as SQL text. |
| `returning_primary_key` | `insert(sql, name)` with no key given: read the table's primary key from the schema first and take it as the `RETURNING` column. |
| `run_value` | run, answering the id as a Cast: the one id_value_of chose, whatever its type, else the new row's id as an integer. |
| `sanitized` | Rails `sanitize_sql_array`: the text with every value written in place as a literal, in the dialect's quoting, no parentheses. |
| `select_text` | Start a raw `SELECT`: `raw::select_text().joins_sql("'foo'")` is `SELECT FROM 'foo'`. |
| `set_projections` | Replace the projections (Arel `projections=`). |
| `try_to_sql` | to_sql, refusing a statement with no table (Rails' `UpdateManager` that never had `table` called raises `UnsupportedVisitError` when it compiles). |
| `try_to_sql_for` | to_sql_for, refusing what the dialect has no spelling for: `DISTINCT ON` is PostgreSQL's. |
| `valid_type` | Rails' `valid_type?(type)`: the dialect has a native type of that name. |
| `where_sql` | A condition written as SQL text, `AND`ed with the others. |
