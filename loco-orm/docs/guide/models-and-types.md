# Models and column types

Single-table inheritance, composite keys, enums, delegated types, composed_of, serialized documents, signed ids and tokens, attributes, numeric types and raw statements.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [17. Enums](#17-enums)
- [27. Keys as integers](#27-keys-as-integers)
- [53. Single-table inheritance](#53-single-table-inheritance)
- [68. `composed_of`, `implicit_order_column` and `alias_attribute`](#68-composed_of-implicit_order_column-and-alias_attribute)
- [89. Composite primary keys](#89-composite-primary-keys)
- [93. Integer-backed enums](#93-integer-backed-enums)
- [108. Relations over a composite key](#108-relations-over-a-composite-key)
- [128. Delegated types, typed events, and what Rails reads from strings](#128-delegated-types-typed-events-and-what-rails-reads-from-strings)
- [132. Signed ids and `generates_token_for`](#132-signed-ids-and-generates_token_for)
- [139. `query_constraints`, and a composite key with a NULL component](#139-query_constraints-and-a-composite-key-with-a-null-component)
- [141. Attribute predicates and `composed_of` assignment](#141-attribute-predicates-and-composed_of-assignment)
- [142. Cache keys, `to_param` and secure passwords](#142-cache-keys-to_param-and-secure-passwords)
- [143. Serialized documents: `serialize :content, type: Hash`](#143-serialized-documents-serialize-content-type-hash)
- [146. Precision and the attributes API](#146-precision-and-the-attributes-api)
- [151. Trimming a model's JSON (serializable_hash)](#151-trimming-a-models-json-serializable_hash)
- [165. `alias_attribute`, `has_attribute` and a table alias for `from`](#165-alias_attribute-has_attribute-and-a-table-alias-for-from)
- [354. Named rows: `#[derive(Row)]` for raw SQL and `#[projection]` with `select_as`](#354-named-rows-deriverow-for-raw-sql-and-projection-with-select_as)
- [431. Lenient `UuidAttr` and `ArrayAttr<T>` casts](#431-lenient-uuidattr-and-arrayattrt-casts)
- [432. `quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard](#432-quoting-quote-quote_string-type_cast-the-wide-integer-guard)
- [455. Named types you meet in signatures](#455-named-types-you-meet-in-signatures)
- [521. Another stored text for a variant: `#[also("..")]`](#521-another-stored-text-for-a-variant-also)
- [525. Time-zone-aware attributes](#525-time-zone-aware-attributes)
- [530. Blank secure tokens](#530-blank-secure-tokens)
- [534. `store` over a text column and a NULL `serialize`](#534-store-over-a-text-column-and-a-null-serialize)
- [540. Function and sequence defaults: `default_function`](#540-function-and-sequence-defaults-default_function)
- [543. `decimal(p, s)` rounds on assignment](#543-decimalp-s-rounds-on-assignment)
- [545. The password reset token](#545-the-password-reset-token)
- [554. A text enum whose key is not its stored text: `#[label]`](#554-a-text-enum-whose-key-is-not-its-stored-text-label)
- [558. A store that clears to NULL: `AsText<Serialized<T>>`](#558-a-store-that-clears-to-null-astextserializedt)
- [561. `stored_attributes` and reading a store by key](#561-stored_attributes-and-reading-a-store-by-key)
- [564. `DecimalAttr`, `BooleanAttr`, `DateAttr`, `JsonAttr`: the types Rails names](#564-decimalattr-booleanattr-dateattr-jsonattr-the-types-rails-names)
- [566. A coded column writes NULL for its default](#566-a-coded-column-writes-null-for-its-default)
- [568. Decimals: projections take the column's scale, `numericality` takes a `Decimal`](#568-decimals-projections-take-the-columns-scale-numericality-takes-a-decimal)
- [586. Asking a model about its family: `sti_name`, `base_class_name`](#586-asking-a-model-about-its-family-sti_name-base_class_name)
- [591. Reference: the remaining public names](#591-reference-the-remaining-public-names)
- [600. What a column can hold](#600-what-a-column-can-hold)

## 17. Enums

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let shipped = Order::filter(Order::status.eq(OrderStatus::Shipped)).all().on(db).await?;
let open = Order::filter(Order::status.ne(OrderStatus::Complete) & Order::status.ne(OrderStatus::Cancelled)).all().on(db).await?;

if let Some(order) = shipped.into_iter().next() {
    let order = order.change().set(Order::status, OrderStatus::Complete).update().on(db).await?;
    assert!(matches!(order.status, OrderStatus::Complete));
}
# let _ = open;
# Ok(()) }
```

A Rails `enum` generates `shipped?`, `shipped!`, `Order.shipped` and
`Order.not_shipped`. A Rust enum already has `match`, so a plain `#[db_enum]` generates only the
mapping to the stored value (`text`, `int`, `float`, or a native PostgreSQL enum type); add
`on(Order::status)` and it also generates `Order::shipped()`, `Order::not_shipped()`,
`order.is_shipped()` and `order.set_shipped()`. A stored value that is not a
variant is `Error::Decode` in a required field; an `Option` field reads it as `None`, as
Rails reads `nil`, and logs a warning. The mapping is the `DbEnum`
trait, should you need it outside a query: `status.as_db()` is the stored text and
`OrderStatus::from_db("shipped")` the way back.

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
    .one().on(db)
    .await?;
// The rows with an even key.
let even = Item::filter(Item::id.raw().bit_and(1).eq(0)).all().on(db).await?;
# assert!(highest.is_some() && total.is_some() && !even.is_empty());
# Ok(()) }
```

`raw()` works on any expression whose type is an `Id`, foreign keys included, and
keeps its nullability. Going the other way needs no helper: compare a key with
`Id::new(n)`.

## 53. Single-table inheritance

Several models can share one table. The class names Rails stores in `type` are a closed
`#[db_enum]`; the base model keeps the column as an `Option` of it, and each subtype is a model
over the same table that names its own kind and its descendants'. A subtype's every query,
`unscoped()` and association load included, adds `WHERE kind IN (..)`; its create writes its own
kind. `becomes` reads a row as a sibling, and a `#[sti_enum]` family says what a base row is.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[db_enum]
pub enum Kind { #[stored("Dog")] Dog, #[stored("Puppy")] Puppy, #[stored("Cat")] Cat }

#[model(table_name = "animals", sti(column = kind))]
pub struct Animal { pub id: Id<Animal>, pub kind: Option<Kind>, pub name: String }

#[model(table_name = "animals", sti(column = kind, kinds = [Kind::Dog, Kind::Puppy]))]
pub struct Dog { pub id: Id<Dog>, pub kind: Kind, pub name: String }

#[model(table_name = "animals", sti(column = kind, kinds = [Kind::Puppy]))]
pub struct Puppy { pub id: Id<Puppy>, pub kind: Kind, pub name: String }

#[model(table_name = "animals", sti(column = kind, kinds = [Kind::Cat]))]
pub struct Cat { pub id: Id<Cat>, pub kind: Kind, pub name: String }

#[sti_enum(base = Animal, kind = Kind, column = kind)]
pub enum AnyAnimal { #[base] Animal(Animal), Dog(Dog), Puppy(Puppy), Cat(Cat) }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Animal>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# Cat::new().set(Cat::name, "Tom").create().on(db).await?;
# Puppy::new().set(Puppy::name, "Bit").create().on(db).await?;
let rex = Dog::new().set(Dog::name, "Rex").create().on(db).await?;          // kind = 'Dog'
let dogs = Dog::query().count().on(db).await?;                    // WHERE kind IN ('Dog', 'Puppy')
assert_eq!((rex.kind, dogs), (Kind::Dog, 2));
let all = AnyAnimal::all(Animal::query().order(Animal::id)).on(db).await?;   // each row as its subtype
assert!(matches!(&all[..], [AnyAnimal::Cat(_), AnyAnimal::Puppy(_), AnyAnimal::Dog(_)]));
let cat: Cat = rex.becomes()?;                               // Rails becomes
assert_eq!(cat.kind, Kind::Dog);
let cat: Cat = rex.becomes_as()?;                            // becomes!
assert_eq!(cat.kind, Kind::Cat);
assert_eq!(Animal::find(Id::new(*rex.id.get())).on(db).await?.kind, Some(Kind::Dog));   // nothing was written
# Ok(()) }
```

Neither `becomes` nor `becomes_as` writes to the database. Unlike Rails' `becomes!`, the new kind of a `becomes_as` sibling is not a pending change: `.change()..update().on(db)` on it saves the other columns. Save the new kind with the changeset of `becomes_as_changes::<Cat>()` (Rails `becomes!` followed by `save`).

`rex.becomes_as_changes::<Cat>()?` is `becomes!` with its change tracking: the `Cat` still holds
`kind = 'Dog'` as the stored value and `kind = 'Cat'` is pending, so `attribute_change(Cat::kind)` reads
`(Dog, Cat)` (Rails `cat.kind_change`).

A base with `sti(column = kind, default = Kind::Dog)` starts a create that names no kind as a `Dog`
(Rails' `inheritance_column` default); an explicit kind, `.set(Animal::kind, None)` included, wins.

A discriminator the family does not know is `Error::Decode`, not a panic; `Dog::query()` never
selects it. The tested version is `guide_sti` in `loco-orm/tests/suite_d/grp_st_w4/t2_features.rs`.

## 68. `composed_of`, `implicit_order_column` and `alias_attribute`

Three Rails class macros that need no hidden state. `q3_features.rs` (`loco-orm/tests/suite_c/grp_m2_q5/q3_features.rs`)
is the tested version of the first two.

**`composed_of` is a trait.** A value object that lives in several columns says which, once, in
`impl Composed<Model> for Value`; `filter` takes its conditions, which are the ones Rails builds for
`where(address: addr)`, `where(address: [a, b])` and `where(address: nil)`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# use loco_orm::AggregateInfo;
# async fn run(db: &Db) -> Result<()> {
#[derive(Debug, PartialEq)]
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

# let address = |street: &str, city: &str| Address { street: street.into(), city: city.into() };
# let (home, elm) = (address("Home Rd", "Oslo"), address("Elm St", "Bath"));
# let row = Note::new().set(Note::title, "a").set(Note::archived, false).set(Note::score, 1).set(Note::street, "Home Rd").set(Note::city, "Oslo").create().on(db).await?;
let found = Note::query().filter(home.matches()).all().on(db).await?;            // street = ? AND city = ?
Note::query().filter(Address::matches_any([&home, &elm])).all().on(db).await?; // (.. AND ..) OR (.. AND ..); [] matches nothing
Note::query().filter(Address::blank()).all().on(db).await?; // both columns IS NULL
assert_eq!(found, [row.clone()]);
assert_eq!(Address::compose(&row), Some(home));                // `note.address`
# Ok(()) }
```

`matches_any` of a value held in one column is one list, `balance IN (50, 62)`, as in Rails.

**`implicit_order_column` is a model option.** `first`, `last`, `nth`, `nth_last` and `paginate`
order a query that has no order by these columns, then by the key, as Rails does. A trailing `none`
leaves the key out (Rails' `["author_name", nil]`), which is also how a composite
`query_constraints` list orders: name its columns (Rails takes them from the list itself). `reverse_order`
turns the same order round when the query has none; `find_by` has no order, as in Rails. A keyless table (`primary_key = none`) can order by one.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "notes", implicit_order_column = [title, author])]   // ORDER BY title, author, id
pub struct Note { /* .. */
#     pub id: Id<Note>,
#     pub title: String,
#     pub author: String,
}
#[model(table_name = "plain", implicit_order_column = [title, none])]     // ORDER BY title
pub struct Plain { /* .. */
#     pub id: Id<Plain>,
#     pub title: String,
}
# fn main() {}
```

**`alias_attribute` is a second const.** A column is a typed const, so a second name for it is one
more const of the same type; the SQL names the real column. `#[model(alias_attribute(heading = "title"))]` ([section 165](#165-alias_attribute-has_attribute-and-a-table-alias-for-from)) writes the const for you, and `has_attribute` then knows the name; the example below is the hand-written form.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "topics")]
pub struct Topic { pub id: Id<Topic>, pub title: String }

impl Topic {
    pub const heading: topic::title = topic::title;   // alias_attribute :heading, :title
}
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
Topic::query().order(Topic::heading.asc());
# Ok(()) }
```

Also: `unscope(column)` now removes an `OR` group whose every branch tests that column
(`where(title: ["a", nil])`), as Rails does.

## 89. Composite primary keys

A table keyed by two to four columns (`PRIMARY KEY (author_id, id)`) is a model that names them in
the struct's field order. The key of such a model is the tuple of its field types, and every
method that takes a key takes the plain tuple:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; raw::execute("CREATE TABLE books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, title TEXT NOT NULL, PRIMARY KEY (author_id, id))").run().on(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let book = Book::new().set(Book::author_id, 1).set(Book::id, 2).set(Book::title, "Beta").create().on(db).await?; // components are required columns
let found = Book::find((1, 2)).on(db).await?;                     // WHERE author_id = 1 AND id = 2
# Book::new().set(Book::author_id, 2).set(Book::id, 1).set(Book::title, "Gamma").create().on(db).await?;
assert_eq!(found, book);
let some = Book::find_many([(1, 2), (2, 1)]).on(db).await?;       // WHERE (author_id = 1 AND id = 2) OR (author_id = 2 AND id = 1)
assert_eq!(some.len(), 2);
let has = Book::query().contains((1, 2)).on(db).await?;           // Rails `include?` / `member?`
assert!(has);
let keys = Book::query().ids().on(db).await?;                       // Vec<CompositeKey<(i64, i64)>>
let renamed = found.change().set(Book::title, "Beta 2").update().on(db).await?; // WHERE author_id = 1 AND id = 2
assert_eq!(keys.len(), 2);
assert_eq!(renamed.reload().on(db).await?.title, "Beta 2");
renamed.destroy().on(db).await?;
assert_eq!(Book::query().count().on(db).await?, 1);
# Ok(()) }
```

`first`, `last` and `find_each` order by every key column. Relations over a composite key
(`has_many`, `has_one`, `belongs_to`, `through`) are built ([section 108](#108-relations-over-a-composite-key)) and so is `query_constraints`.
`db.schema().reset_pk_sequence("books")` sets a PostgreSQL key's sequence past the highest key (fixtures do it after loading); `reset_pk_sequence_named` one the key does not own.
`tests/suite_f/grp_d1838_dy/d187_features.rs` runs this page on SQLite and Postgres (`guide_composite_keys`).

## 93. Integer-backed enums

Rails' `enum :last_read, { unread: 0, reading: 2, read: 3 }` is `#[db_enum(int)]`: a unit enum
whose explicit discriminants are the stored integers. Every variant names its integer; a
missing, non-literal or repeated discriminant is a compile error.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub last_read: LastRead,
    pub before: Option<LastRead>,        // Rails' `forgotten: nil` is NULL
}

# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
Book::new().set(Book::title, "A").set(Book::last_read, LastRead::Reading).create().on(db).await?;   // INSERT .. last_read = 2
let reading = Book::filter(Book::last_read.eq(LastRead::Reading)).count().on(db).await?;    // WHERE last_read = ?  [2]
assert_eq!(reading, 1);
Book::filter(Book::last_read.in_list([LastRead::Unread, LastRead::Read])); // IN (?, ?)  [0, 3]
let states: Vec<LastRead> = Book::query()
    .select(Book::last_read)
    .order(Book::last_read.desc())                                    // ORDER BY last_read DESC (by integer)
    .all().on(db)
    .await?;
assert_eq!(states, [LastRead::Reading]);

raw::execute("UPDATE books SET last_read = 7, before = 7").run().on(db).await?;
let before = Book::query().select(Book::before).all().on(db).await?;
assert_eq!(before, [None]);                                   // no variant has 7: `None` in an `Option` field
let unknown = Book::query().all().on(db).await;               // and an error in a required one
assert!(matches!(unknown, Err(Error::Decode { .. })));
# Ok(()) }
```

Comparing the column to a string (`Book::last_read.eq("read")`) does not compile, and neither does
a name Rails would have cast: the enum is the only value the column accepts. A stored integer no
variant has is `Error::Decode` naming it (`` `7` is not a value of `LastRead` ``), on `find`, on
`select` and on a join's `pluck`; in an `Option` field such as `before` it reads as `None` and logs a warning. The enum's
`DbIntEnum::VALUES`, `as_int` and `from_int` give the mapping to code that needs it.

An integer enum is also an STI discriminator (`sti(column = kind)` on the base and
`kinds = [Kind::Special]` on a subtype): the subtype's `WHERE kind = ?` binds the integer, its
`create` writes it, and an integer outside the enum is `Error::Decode`, in an `Option` field too.
`tests/suite_f/grp_d1838_dy/d191_features.rs` runs this page on SQLite and Postgres (`guide_int_enum`, `guide_int_sti`).

## 108. Relations over a composite key

A foreign key of several columns is a tuple (Rails `foreign_key: [:shop_id, :order_id]`). On a `belongs_to` the fields
are the owner's and map onto the target's key in key order; on a `has_many` / `has_one` they are columns of the target
and map onto the owner's key. The number of fields must equal the width of the key and each field must have the key
component's type, or the model does not compile:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "receipts")]
# #[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
# pub struct Receipt { pub id: Id<Receipt>, pub shop_id: i32, pub order_id: i32, pub total: i32 }
#[model(table_name = "orders", primary_key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, order_id), dependent = nullify)]
#[has_one(receipt: Receipt, foreign_key = (shop_id, order_id))]
pub struct Order { pub shop_id: i32, pub id: i32, pub status: Option<String> }

#[model(table_name = "items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]   // nullable fields: an optional relation
pub struct Item { pub id: Id<Item>, pub shop_id: Option<i32>, pub order_id: Option<i32>, pub name: String }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Receipt>(&db).await?; raw::execute("CREATE TABLE orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, status TEXT, PRIMARY KEY (shop_id, id))").run().on(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# let order = Order::new().set(Order::shop_id, 1).set(Order::id, 1).create().on(db).await?;
# let other = Order::new().set(Order::shop_id, 1).set(Order::id, 2).create().on(db).await?;
# let item = Item::new().set(Item::shop_id, 1).set(Item::order_id, 1).set(Item::name, "pen").create().on(db).await?;
Order::query().includes(Order::items).all().on(db).await?;          // WHERE (shop_id = ? AND order_id = ?) OR (..): one statement
Item::query().joins(Item::order).all().on(db).await?;            // ON orders.shop_id = items.shop_id AND orders.id = items.order_id
let empty = Order::query().filter(Order::items.missing()).all().on(db).await?;
assert_eq!(empty, [other.clone()]);
let items = order.related(Order::items).all().on(db).await?;
assert_eq!(items, [item.clone()]);                // WHERE shop_id = ? AND order_id = ?
item.assoc(Item::order).set(&other).on(db).await?;            // sets both columns; `.clear().on(db)` nulls both
order.assoc(Order::items).create(Item::new().set(Item::name, "x")).on(db).await?;
assert_eq!(other.related(Order::items).count().on(db).await?, 1);
# Ok(()) }
```

An item with a NULL component reaches no order. `primary_key = (a, b)` names the owner fields a `has_many` link
reads instead of the key (Rails `primary_key: [..]`): `#[has_many(tags: Tag, foreign_key = (note_shop, note_code),
primary_key = (shop, code))]`. `touch` and `counter_cache` on the `belongs_to` move the parent addressed by both
columns, and `clear` on a `belongs_to` keeps a column the owner's own key shares with the link (Rails keeps the shared
primary-key column when the target is nil). A writer on a `through` relation over a composite link
writes every column of both links ([associations-loading, section 133](associations-loading.md#133-composite-keys-end-to-end-key-order-and-through-writers), [associations-loading, section 350](associations-loading.md#350-composite-through-dependent--nullify-and-a-singular-set)); a model's own `query_constraints` are [section 139](#139-query_constraints-and-a-composite-key-with-a-null-component).
`tests/suite_e/grp_correlated_d176/cr_features.rs` runs this page on SQLite and Postgres (`guide_composite_relations`).

## 128. Delegated types, typed events, and what Rails reads from strings

**`delegated_type`.** Rails' `delegated_type :entryable, types: %w[Message Comment]` is a polymorphic
`belongs_to` plus a set of methods over a string type column. Here the set is typed: the `#[polymorphic]`
field is the closed key enum, and `#[delegated_type(role(A, B), over = field)]` on the model names which
of its targets a role delegates to. The two columns are the morph field's (Rails'
`foreign_type:`/`foreign_key:`); a second declaration over the same field is Rails' second
`delegated_type` over the same columns.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "messages")]
# pub struct Message { pub id: Id<Message>, pub subject: String }
# #[model(table_name = "comments")]
# pub struct Comment { pub id: Id<Comment>, pub body: String }
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
#[model(table_name = "entries")]
#[delegated_type(entryable(Message, Comment))]
#[delegated_type(thing(Post), over = entryable)]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Comment, Post)]
    pub entryable: EntryEntryable,
}
# async fn guide_delegated_page(db: &Db, message: Message) -> Result<()> {
let entry = Entry::new().set(Entry::entryable, message.id).create().on(db).await?;
let class: EntryEntryableClass = entry.entryable_class();       // Rails `entryable_class`
assert_eq!(class.singular(), "message");                        // `entryable_name`
assert!(entry.is_message() && !entry.is_comment());             // `message?`, `comment?`
let messages = Entry::messages().all().on(db).await?;                // the scope `Entry.messages`
assert!(messages.iter().any(|m| m.id == entry.id));
let id: Option<Id<Message>> = entry.message_id();              // `message_id`
assert_eq!(id, Some(message.id));
let delegate: Option<Message> = entry.message().on(db).await?;      // `message`: one explicit load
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
take `scope:`; the loaded accessor is an explicit `entry.message().on(db)`, never an implicit load.

**Typed events.** `Db::on_statement` events carry `operation()` (`Select`, `Insert`, `Update`, `Delete`,
`Transaction`, `Other`), `is_async()` (the statement ran for a `load_async` handle) and `lock_wait()` (the
time spent taking a pooled connection, `None` on a connection you hold). `Db::on_instantiation` is Rails'
`instantiation.active_record`: `model()` and `record_count()` per result set, an eager-load JOIN
counting every joined row. Rails' `async_*` promises are `load_async`, `count_async`, `sum_async` and the others
of that shape: each starts the query early and answers a handle.

**Rows Rails reads through strings.** `includes` + `joins` that Rails turns into one JOIN is
`.joins(Post::comments).eager_load(Post::comments)` (the INNER JOIN is reused). `#[polymorphic(A = "polymorphic_a", touch = col)]`
touches `col` on the old and the new target. `RelationInfo::foreign_key_columns(Comment::blog_post)` lists every
column of a composite link; `query_constraints = (..)` on a relation does not compile, with Rails' own
advice (use `foreign_key = (a, b)`). `tests/suite_f/grp_d1838_dy/dt_features.rs` runs this page on SQLite and Postgres
(`guide_delegated_page`).

## 132. Signed ids and `generates_token_for`

Rails' `signed_id` and `generates_token_for` hand out a short string that names a record and can
not be forged. Both are built on one message verifier: HMAC-SHA256 over a JSON envelope (the
message, its purpose and its expiry), base64url, compared in constant time. As in Rails
(`ActiveRecord.message_verifiers`, derived from `secret_key_base`), the verifiers belong to the
process: `MessageVerifiers::new(secret)?.install()` sets them once at boot (a Loco app does it from
`auth.session.secret`), and signing then needs no database in scope. loco-orm never reads an
environment variable. A pool given verifiers of its own (`ConnectOptions::message_verifiers`) uses
those instead while it is in scope. With none anywhere, signing answers `Error::Configuration`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# let (url, secret) = ("sqlite::memory:", "a long random secret");
MessageVerifiers::new(secret)?.install();                 // once, at boot (or in a test)
// a database of its own, overriding the process-wide set while it is in scope:
let db = Db::connect_with(
    ConnectOptions::new(url).message_verifiers(MessageVerifiers::new("per-db secret")?),
).await?;
db.set_message_verifiers(MessageVerifiers::new("another secret")?);
# Ok(()) }
```

**Signed ids.** A stored record signs its key (a number, a string or a composite tuple). A builder has
no `signed_id`, and a keyless model has no `find_signed`, so Rails' "Cannot get a signed_id for a new
record" and `UnknownPrimaryKey` do not compile.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?; MessageVerifiers::new("a long random secret")?.install(); run(&db).await }
# use loco_orm::purpose;
# #[model(table_name = "sg_users")]
# pub struct User { pub id: Id<User>, pub name: Option<String>, pub digest: Option<String>, pub active: bool }
# async fn run(db: &Db) -> Result<()> {
# let user = User::new().set(User::digest, "d1").set(User::active, true).create().on(db).await?;
purpose!(pub Invite = "invite");                          // a purpose is a type

let token = user.signed_id()?;
let found = User::find_signed(&token).on(db).await?;
assert_eq!(found, Some(user.clone()));                     // Option<User>: None for a bad, expired or deleted one
User::find_signed_or_fail(&token).on(db).await?;             // find_signed!: InvalidSignature / NotFound

let invite = user.signed_id_with(Signing::new().purpose::<Invite>().expires_in(Duration::from_secs(3600)))?;
assert_eq!(User::find_signed(&invite).on(db).await?, None);     // another purpose
User::find_signed_with(&invite, Signing::new().purpose::<Invite>()).on(db).await?;
User::query().filter(User::active.eq(true)).find_signed(&token).on(db).await?;   // the relation form
# Ok(()) }
```

The purpose a token carries is the model's name plus yours, so a token for one model never opens
another. That holds inside a single-table family too, where Rails signs with the base class: a signed id
of a `Dog` is not found through `Animal`, nor the other way round. A generated token (below) does open for the family. `expires_in` is measured on the clock of the database in scope (`ConnectOptions::clock`,
the one that stamps `updated_at`), else the system clock; checking a token uses the clock of the
database it runs `.on`. `expires_at` takes an instant. A verifier can
rotate: `MessageVerifier::new(new)?.rotate(old)?.on_rotation(|| ..)`; `Signing::on_rotation` is
the per-call callback. `MessageVerifiers::new(root).for_model::<User>(verifier)` is Rails'
`User.signed_id_verifier = ..`.

**Generated tokens.** A token definition is a type declared for its model; the data its block returns
is embedded and checked again on use, so a changed password digest ends a password-reset token.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?; MessageVerifiers::new("a long random secret")?.install(); run(&db).await }
# use loco_orm::token_for;
# #[model(table_name = "sg_users")]
# pub struct User { pub id: Id<User>, pub name: Option<String>, pub digest: Option<String>, pub active: bool }
# async fn run(db: &Db) -> Result<()> {
# let user = User::new().set(User::digest, "d1").set(User::active, true).create().on(db).await?;
token_for!(pub Login for User = "login");
token_for!(pub PasswordReset for User = "password_reset", expires_in = Duration::from_secs(900),
    data = |user| -> Option<String> { user.digest.clone() });

let token = user.generate_token_for::<PasswordReset>()?;
let found = User::find_by_token_for::<PasswordReset>(&token).on(db).await?;          // Option<User>
assert_eq!(found, Some(user.clone()));
User::find_by_token_for_or_fail::<PasswordReset>(&token).on(db).await?;  // find_by_token_for!
User::query().filter(User::active.eq(true)).find_by_token_for::<Login>(&token).on(db).await?;

user.change().set(User::digest, "d2").update().on(db).await?;
assert_eq!(User::find_by_token_for::<PasswordReset>(&token).on(db).await?, None);   // the digest changed
# Ok(()) }
```

An unknown purpose, or a purpose another model declared, does not compile (Rails' `KeyError`); nor
does a token on a keyless model. Rails' bytes (Marshal and JSON nested in base64) are not
reproduced: a Loco token is only read by Loco.

`tests/suite_a/grp_qgen_sr/sg_features.rs` runs this page on SQLite and Postgres (`guide_signed_ids`,
`guide_generated_tokens`); the rejected spellings are `tests/ui/sg_*.rs`.

### The prepared-statement registry

`db.prepared_statements()` lists the SQL every statement the pool has sent (Rails' adapter
`@statements`), least recently used first and as sent, query-log comment included; it holds at most
`statement_cache_capacity` of them. `db.clear_statement_cache().await` is `clear_cache!`: it empties the
list and the driver's cache of every idle connection. Rails leaves an `IN (..)` list and a
`where("sql ?")` out of the registry because it inlines their values; here every value is a bind, so
every statement is listed. `tests/suite_c/grp_m2_q5/mi_features.rs` runs it (`statement_registry_*`).

### Schema cache files and the result object

`DatabaseTasks::dump_schema_cache(&db, path)` writes the tables, columns and indexes the database reports as YAML
(`version:` is the schema version the database is at, names quoted); `DatabaseTasks::cache_dump_filename(&config, None)` gives the default path and
`clear_schema_cache(path)` removes the file. `raw::select_all(sql).run().on(&db)` returns a `ResultSet`; build one with
`ResultSet::new(columns, rows, types)` and call `cast_values()`. `CopyOptions::default().on(&db)` numbers copied
migrations from the pool's clock. Errors reading or writing files are `Error::Io { path, kind, message }`.

## 139. `query_constraints`, and a composite key with a NULL component

Rails' `query_constraints :clothing_type, :color` names the columns a *row is addressed by* for
`update`, `reload`, `delete` and `destroy`, while the primary key (`id`) stays what `find` and
associations use. `#[model(query_constraints = (a, b))]` is that declaration:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Clothing>(&db).await?; run(&db).await }
# #[model(table_name = "kq_clothing", query_constraints = (clothing_type, color))]
# pub struct Clothing {
#     pub id: i64,
#     pub clothing_type: String,
#     pub color: String,
#     pub description: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
# Clothing::new().set(Clothing::id, 1).set(Clothing::clothing_type, "shirt").set(Clothing::color, "green").create().on(db).await?;
// #[model(table_name = "clothing_items", query_constraints = (clothing_type, color))]
let shirt = Clothing::find(1).on(db).await?;                         // WHERE id = 1  (the key)
shirt.clone().reload().on(db).await?;                                  // WHERE clothing_type = ? AND color = ?
shirt.clone().change().set(Clothing::description, "Lovely").update().on(db).await?;   // UPDATE .. WHERE clothing_type = ? AND color = ?
let shirt = shirt.change().set(Clothing::color, "blue").update().on(db).await?;           // SET color = 'blue' WHERE .. color = 'green'
shirt.destroy().on(db).await?;                                  // DELETE .. WHERE clothing_type = ? AND color = ?
assert_eq!(Clothing::query().count().on(db).await?, 0);
assert_eq!(Clothing::query_constraints_list(), Some(&["clothing_type", "color"][..]));
# Ok(()) }
```

A write that changes a constraint column addresses the row by the value the record was read with,
as Rails does (`test_it_is_possible_to_update_parts_of_the_query_constraints_config`). The list
takes one to six fields of the struct, written as field names, never as strings. A child that
keeps its parent's list repeats it and one that overrides it declares its own (a model is one
struct).

A constraint field may be nullable. `Sharded::Comment` is `query_constraints :blog_id, :id` and
loses its `blog_id` when it is taken off its post; the row stays addressable, matched with
`IS NULL`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "sharded_comments", query_constraints = (blog_id, id))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
}

# fn main() {}
# async fn run(db: &Db, comment: Comment) -> Result<()> {
comment.reload().on(db).await?;      // WHERE blog_id IS NULL AND id = ?   once blog_id is None
# Ok(()) }
```

A composite *key* may have a nullable component too (`Cpk::Order` is created with a NULL
`shop_id`): `primary_key = (shop_id, id)` over `shop_id: Option<i32>` is `CompositeKey<(Option<i32>, i64)>`,
and `Order::find((None, 5)).on(db)` is `WHERE shop_id IS NULL AND id = 5`. A link row is absent only
when a non-nullable component of its key is NULL; a foreign key field has to be `Option<T>`
where the key component is.

Rails derives an association's foreign key from the target's constraints and raises when the list is
longer than two or leaves out the key ("more than 2 attributes", "does not include the primary
key"). Here the foreign key is written, `foreign_key = (blog_id, blog_post_id)`, and its arity and
component types are compile-time checks (`tests/ui/cr_arity.rs`, `kq_nullable_component_fk.rs`).

A relation can also be read from a create shape, before anything is saved (Rails reads an unsaved
record's association by the key it was given, `Cpk::Book.new(id: [1, 10]).chapters`). The shape
holds the columns the relation's first link reads; a column it does not set reaches nothing:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Chapter>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "kq_cbooks", query_constraints = (author_id, id))]
# #[has_many(chapters: Chapter)]
# pub struct Book { pub id: Id<Book>, pub author_id: i32 }
# #[model(table_name = "kq_cchapters")]
# pub struct Chapter { pub id: Id<Chapter>, pub author_id: i32, pub book_id: Id<Book> }
# #[model(table_name = "kq_authors")]
# #[has_many(notes: Note, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: Option<String> }
# #[model(table_name = "kq_notes")]
# #[belongs_to(author: Author)]
# pub struct Note { pub id: Id<Note>, pub author_id: Id<Author>, pub body: Option<String> }
# async fn run(db: &Db) -> Result<()> {
let held = Book::new().set(Book::author_id, 1).set(Book::id, Id::new(10)).related(Book::chapters).all().on(db).await?;  // the chapters of book (1, 10)
let none = Book::new().set(Book::author_id, 1).related(Book::chapters).all().on(db).await?;         // no id: no rows, no statement
let owner = Note::new().set(Note::author_id, Id::new(7)).related(Note::author).first().on(db).await?;         // a belongs_to reads its foreign key
# Ok(()) }
```

It reads and never writes: the shape is not a stored row.

`tests/suite_j/grp_misc/kq_features.rs` runs this page on SQLite and Postgres (`guide_query_constraints`,
`guide_nullable_constraint`, `guide_nullable_key`, `guide_draft_reads`); the rejected spellings are
`tests/ui/kq_*.rs`.

### Carrying a key change into the children

Rails autosaves a loaded `has_one` child with the key it now reads. Here the carry is named on
the changeset, `cascade(relation)`: after the owner's `UPDATE`, in the same transaction, the
relation's rows get the new key (`UPDATE .. SET fk = new WHERE fk = old`). It runs only when a
column of the link moved.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<CrOrder>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<CrBook>(&db).await?; run(&db).await }
# #[model(table_name = "kq_cr_orders", query_constraints = (shop_id, id))]
# #[has_many(book: CrBook)]
# pub struct CrOrder {
#     #[primary_key]
#     #[column(default)]
#     pub id: i64,
#     pub shop_id: i32,
# }
# #[model(table_name = "kq_cr_books")]
# pub struct CrBook { pub id: Id<CrBook>, pub shop_id: i32, pub cr_order_id: i64 }
# async fn run(db: &Db) -> Result<()> {
# let order = CrOrder::new().set(CrOrder::shop_id, 1).create().on(db).await?;
# CrBook::new().set(CrBook::shop_id, 1).set(CrBook::cr_order_id, order.id).create().on(db).await?;
let order = order.change().set(CrOrder::shop_id, 3).cascade(CrOrder::book).update().on(db).await?;
# let mut book = CrBook::query().sole().on(db).await?;
assert_eq!(book.shop_id, 3);
// The book you hold has the new key too, as Rails' loaded child has:
order.change().set(CrOrder::shop_id, 4).update_cascading(CrOrder::book, [&mut book]).on(db).await?;
assert_eq!(book.shop_id, 4);
# Ok(()) }
```

Only a direct `has_one` / `has_many` can be named (a `belongs_to` or a `through` has no rows to
rewrite and does not compile). A NULL old key sends nothing, a polymorphic link (`as = ..`) also
matches its type column, and a scoped link its scope.

Covered by `guide_cascade_key_change` and `guide_cascade_guards` in `tests/suite_j/grp_misc/kq_features.rs`.

### A `has_one` through a `has_many`

A `has_one … through` may end on a `has_many` source; it reads the first row, as Rails does. When
the link in the middle is itself a `has_one`, a preload keeps that link's first row per owner
before the next hop, so it never reads the rest.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "kq_writers")]
# #[has_many(articles: Article, foreign_key = writer_id)]
# #[has_one(newest_article: Article, foreign_key = writer_id, scope = |q| q.order(Article::id.desc()))]
# #[has_one(first_remark: Remark, through = newest_article, source = remarks)]
# pub struct Writer { pub id: Id<Writer> }
# #[model(table_name = "kq_articles")]
# #[has_many(remarks: Remark, foreign_key = article_id)]
# pub struct Article { pub id: Id<Article>, pub writer_id: Id<Writer> }
# #[model(table_name = "kq_remarks")]
# pub struct Remark { pub id: Id<Remark>, pub article_id: Id<Article> }
# async fn run(db: &Db) -> Result<()> {
# let writer: Writer = any();
// #[has_one(first_remark: Remark, through = newest_article, source = remarks)]
let remark = writer.related(Writer::first_remark).first().on(db).await?;
# Ok(()) }
```

Covered by `guide_has_one_through_many` in `tests/suite_j/grp_misc/kq_features.rs`.

## 141. Attribute predicates and `composed_of` assignment

**Attribute predicates.** Rails' `title?` and `attribute_present?(:title)` are two methods on a record, a create
shape or any value. The column is its typed marker, never a string.

- `row.present(Topic::title)` is `attribute_present?`: `false` for NULL and for an empty string, an empty JSON
  document (`{}`, `[]`) or an empty byte string; `0` and `false` are present, and so is `"  "`.
- `row.predicate(Topic::title)` is `title?`: `false` for NULL, `false`, a zero number, a blank string and an empty
  document, array or byte string; `true` for anything else (so `"false"` and `"0"` in a text column are `true`: the column is text).
- `use loco_orm::Attribute;` gives the same two methods on a value: `value.present()`, `value.predicate()`, for
  every column type and for `Option` of one. A typed projection of a computed column (`1 = 2`) is a value,
  so `select((Topic::id, val(1).eq(val(2))))` answers `is_test?` as `.predicate()` on the second field.
- A column of another model does not compile.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "at_items")]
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

let shape = Item::new().set(Item::title, "hello there!".to_owned()).set(Item::qty, 0);
assert!(shape.present(Item::title));
assert!(shape.present(Item::qty));                 // 0 is present
assert!(!shape.present(Item::doc));                // never set
let spaces = Item::new().set(Item::title, "  ".to_owned());
assert!(spaces.present(Item::title));              // attribute_present? does not strip
assert!(!spaces.predicate(Item::title));           // title? does
# Ok(()) }
```

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "at_items")]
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
let stored = Item::new().set(Item::active, false).create().on(db).await?;
let found = Item::find(stored.id).on(db).await?;
assert!(found.present(Item::active));              // false is a value
assert!(!found.predicate(Item::active));           // and is not true
# Ok(()) }
```

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use loco_orm::{sql, Attribute};
# #[model(table_name = "at_items")]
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
# fn main() {}
# async fn run(db: Db) -> Result<()> {
for (value, expected) in [(None, false), (Some(0), false), (Some(1), true)] {
    let row = Item::new().set(Item::qty, value).create().on(&db).await?;
    assert_eq!(Item::find(row.id).on(&db).await?.predicate(Item::qty), expected);
}
let rows = Item::query()
    .select((Item::id, sql::val(1).eq(sql::val(2)), sql::val(2).eq(sql::val(2))))
    .all().on(&db)
    .await?;
assert!(!rows[0].1.predicate() && rows[0].2.predicate());
# Ok(()) }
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
and the `UPDATE` see them, and `query.change().compose(&v).update_all().on(db)` writes a value object to many rows.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Customer>(&db).await?; run(&db).await }
# use loco_orm::{ComposedNil, ComposedWrite, Convert, ConvertNil, Part};
# #[model(table_name = "at_customers")]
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
# let row = Customer::new().create().on(db).await?;
# let elm = Address { street: "Elm St".into(), city: "Bath".into(), country: "UK".into() };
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
let saved = change.update().on(db).await?;
let cleared = saved.change().compose_none::<Address>().update().on(db).await?;
assert_eq!(cleared.address_street, None);
# Ok(()) }
```

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Customer>(&db).await?; run(&db).await }
# use loco_orm::{ComposedNil, ComposedWrite, Convert, ConvertNil, Part};
# #[model(table_name = "at_customers")]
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
# let row = Customer::new().create().on(db).await?;
// impl Convert<Customer, &str> for Fullname {
//     fn convert(input: &str) -> Self { /* split at the first space */ }
// }
let change = row.clone().change().compose_from::<Fullname, _>("Barnoit Gumbleau");
assert_eq!(change.attribute(Customer::name).as_deref(), Some("Barnoit GUMBLEAU"));
let gps = row.change().compose_from_nil::<Gps, _>("");                       // "" is nil: gps_location = NULL
assert_eq!(gps.attribute(Customer::gps_location), None);
# Ok(()) }
```

Not covered: the create shape (`Customer::new().compose(..)`). `Composed` and `ComposedWrite` are written by hand.

`loco-orm/tests/suite_b/grp_a1_au/at_features.rs` runs this page on SQLite and PostgreSQL (`guide_present_on_a_create_shape`,
`guide_present_with_booleans_and_after_a_round_trip`, `guide_predicates_by_type`, `guide_predicate_of_a_computed_column`,
`guide_compose_writes_every_mapped_column`, `guide_compose_none_writes_null`, `guide_compose_from_runs_the_converter`,
`guide_a_converter_may_answer_nil_and_nil_runs_none`, `compose_in_update_all`); the refusals are the probes `tests/ui/at_*.rs`.

**A store key.** Rails' `store :settings, accessors: [:color, :homepage]` is a field of the typed document
`Json<Settings>`. Dirty tracking stays per column; a *key* is a typed projection of the document, declared once
as a const next to the model. `prefix:` and `suffix:` are the const's name.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Member>(&db).await?; run(&db).await }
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
# #[model(table_name = "at_users")]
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
// #[model(table_name = "users")]
// pub struct Member { id, settings: Option<Json<Settings>>, spouse: Option<Json<Spouse>> }
// Member::COLOR, Member::HOMEPAGE and Member::PARTNER_NAME are `Key` constants over those columns.
let _ = (Member::COLOR, Member::HOMEPAGE, Member::PARTNER_NAME);
# Ok(()) }
```

`Key::new` takes the column constant and a non-capturing accessor: a column that is not a `Json<T>` column of the
model does not compile, and a key of one model does not fit another model's changeset. The dirty methods Rails
generates per accessor are asked of a changeset (or the create shape) before the write, and of what `update_saved`
returns after it:

| Rails | loco-orm |
|---|---|
| `color_changed?` | `change.will_save_change_to_key(Member::COLOR)` |
| `color_change` | `change.attribute_change_key(Member::COLOR)`: `Some((was, now))` or `None` |
| `color_was` | `change.attribute_was_key(Member::COLOR)`: `None` when the store column is unchanged, as in Rails |
| `saved_change_to_color?` | `saved.saved_change_to_key(Member::COLOR)` |
| `saved_change_to_color` | `saved.saved_key_change(Member::COLOR)` |
| `color_before_last_save` | `saved.key_before_last_save(Member::COLOR)` |

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Member>(&db).await?; run(&db).await }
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
# #[model(table_name = "at_users")]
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
# let john = Member::new().set(Member::settings, Json(Settings { color: Some("black".into()), homepage: None })).create().on(db).await?;
let change = john.change().set(Member::settings, Json(Settings { color: Some("red".into()), homepage: None }));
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

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Member>(&db).await?; run(&db).await }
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
# #[model(table_name = "at_users")]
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
# let john = Member::new().set(Member::settings, Json(Settings { color: Some("black".into()), homepage: None })).create().on(db).await?;
# let red = Settings { color: Some("red".into()), homepage: None };
let saved = john.change().set(Member::settings, Json(red)).update_saved().on(db).await?;
assert!(saved.saved_change_to_key(Member::COLOR));
assert_eq!(saved.saved_key_change(Member::HOMEPAGE), None);
assert_eq!(saved.key_before_last_save(Member::COLOR), Some(Some("black".to_owned())));
# Ok(()) }
```

**`filter_attributes`.** A model's `Debug` is `inspect`, and `{:#?}` is `pretty_print`. A filtered, non-NULL
value shows as `[FILTERED]`; NULL is never filtered. Every model follows the process-wide default (below), and the
names whose values the SQL log hides, which are `logger.filter_parameters` in a Loco application.
`filter_attributes = [..]` lists the model's own filters, which replace the default; `filter_attributes = []`
filters nothing. A `#[transient]` field is filtered by its name.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Login>(&db).await?; run(&db).await }
# #[model(
#     table_name = "at_logins",
#     filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")]
# )]
# pub struct Login {
#     pub id: Id<Login>,
#     pub name: Option<String>,
#     pub password: Option<String>,
#     pub auth_token: Option<String>,
# }
# async fn run(db: &Db) -> Result<()> {
# let login = Login::new().set(Login::name, "David").set(Login::password, "secret").set(Login::auth_token, "t").create().on(db).await?;
// #[model(table_name = "logins", filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")])]
let shown = format!("{login:?}");   // Login { id: .., name: Some("David"), password: [FILTERED], auth_token: [FILTERED] }
assert!(shown.contains("password: [FILTERED], auth_token: [FILTERED]"));
assert_eq!(login.attribute_for_inspect(Login::password), "[FILTERED]");
# Ok(()) }
```

| Rails pattern | loco-orm |
|---|---|
| a symbol or string (partial match on the name) | `AttrFilter::name_contains("auth")`, ignoring case; or exactly one column, `AttrFilter::column(Login::password)` |
| a regexp | `AttrFilter::name_where(\|name\| re.is_match(name))` (any predicate on the name) |
| a proc | `AttrFilter::rewrite::<M>(\|column, text\| ..)`: the typed `ColumnRef<M>` and the value's `Debug` text; the result is printed as is |
| `ActiveRecord::Base.filter_attributes = [..]` | `filter::set_default([..])`, a guard that restores the previous default when dropped (`.keep()` leaves it set) |

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Plain>(&db).await?; run(&db).await }
# use loco_orm::filter;
# #[model(table_name = "at_plain", filter_attributes)]
# pub struct Plain { pub id: Id<Plain>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let plain = Plain::new().set(Plain::name, "ab").create().on(db).await?;
let _default = filter::set_default([AttrFilter::column(Plain::name)]);
assert!(format!("{plain:?}").contains("name: [FILTERED]"));
let _default = filter::set_default([AttrFilter::rewrite::<Plain>(|column, text| {
    if column.is(Plain::name) { text.chars().rev().collect() } else { text }
})]);
assert!(format!("{plain:?}").contains(r#""ba""#));
# Ok(()) }
```

The default is one process-wide value (like Rails' `Base.filter_attributes`), so code that sets it concurrently
must take turns. A real value that spells `"[FILTERED]"` prints quoted, so it is told apart from a mask.

`tests/suite_l/at_features_b.rs` runs this page on SQLite and Postgres (`guide_store_key_changes`,
`guide_store_saved_key_changes`, `guide_model_filter_attributes`, `guide_default_filter_attributes`,
`guide_name_patterns_and_rewrites`).

### Boolean enums

Rails' `enum :status, { enabled: true, disabled: false }` over a boolean column is `#[db_enum(bool)]`: every variant
names its stored value with `#[stored(true)]` or `#[stored(false)]`. `DbBoolEnum` has `as_bool` and `from_bool`, and
`Fixtures::enum_names_bool` lets a fixture name the variants.

```rust
# use loco_orm::prelude::*;
#[db_enum(bool)]
pub enum Power {
    #[stored(true)]
    Enabled,
    #[stored(false)]
    Disabled,
}
assert_eq!(Power::Disabled.as_bool(), false);
assert_eq!(Power::from_label("enabled"), Some(Power::Enabled));
```

### Float-backed enums and attribute defaults

Rails' `enum :rating, { low: 0.0, medium: 0.5, high: 1.0 }` over a float column is `#[db_enum(float)]`: every
variant names its stored value with `#[stored(0.5)]` (a float literal, optionally negative; a missing, integer
or repeated value is a compile error). The column is `Option<Rating>` when it can be NULL, where an unknown stored
float reads as `None`; in a required field it is `Error::Decode`. A value is found by exact equality as Rails' hash lookup does.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?; run(&db).await }
# use loco_orm::types::DbFloatEnum;
# #[db_enum(float)]
# pub enum Rating {
#     #[stored(0.0)] Low,
#     #[stored(0.5)] Medium,
#     #[stored(1.0)] High,
# }
# #[model(table_name = "at_rated_books")]
# pub struct Book { pub id: Id<Book>, pub rating: Option<Rating> }
# async fn run(db: &Db) -> Result<()> {
let book = Book::new().set(Book::rating, Rating::Medium).create().on(db).await?;   // INSERT .. rating = 0.5
assert_eq!(book.rating.map(|r| r.as_float()), Some(0.5));           // Rails `rating_for_database`
# Ok(()) }
```

An enum default (`enum :status, .., default: :published`) and `attribute :status, default: 2` are the same
`#[column(initial = f)]` of section 146: `new()` already holds the value.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[db_enum]
# pub enum Status { Draft, Published }
fn published() -> Status { Status::Published }

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(initial = published)]
    pub status: Option<Status>,
}
# fn main() {
assert_eq!(Book::new().attribute(Book::status), Some(Status::Published));
# }
```

A label that stands for NULL (`enum :last_read, { forgotten: nil }`) is `Option::None`; Rails prints it as
the label, and this crate prints `None`.

## 142. Cache keys, `to_param` and secure passwords

A model declares Rails' `ActiveRecord::Integration` class attributes on `#[model(..)]`, so each is fixed per
model (there is no class-level setting to flip in a test; a second model over the same table has the other
setting). The timestamp a key reads is the largest non-NULL `#[timestamp(updated)]` field, in UTC:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "bm_notes")]
# pub struct Note { pub id: Id<Note>, pub title: String, pub created_at: Timestamp, pub updated_at: Timestamp }
# #[model(table_name = "bm_notes", cache_versioning, cache_timestamp_format = number, cache_key = "bm/notes")]
# pub struct VersionedNote { pub id: Id<VersionedNote>, pub title: String, pub created_at: Timestamp, pub updated_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
# let at: Timestamp = "2026-01-08T12:34:56.123456Z".parse().unwrap();
# let note = Note::new().set(Note::title, "a").set(Note::updated_at, at).create().on(db).await?;
# let versioned = VersionedNote::find(Id::new(1)).on(db).await?;
assert_eq!(note.cache_key(), "notes/1-20260108123456123456");
assert_eq!(versioned.cache_key(), "bm/notes/1");   // stable
assert_eq!(versioned.cache_version().as_deref(), Some("20260108123456"));
assert_eq!(versioned.cache_key_with_version(), "bm/notes/1-20260108123456");
# Ok(()) }
```

A query has the same three, reading the database once (`SELECT COUNT(*), MAX(updated_at) FROM ..`, over a derived
table when the query has a limit, an offset, `DISTINCT`, a `GROUP BY` or a set operation; a select list of its own stays in it, so the order may use its names). `collection_cache_versioning` makes the key stable and
sends nothing; the version carries the size and the time. `load_keyed` keeps the rows, with what the query loads,
and then the key is read from them. `query.keyed(rows, dialect)` does the same for rows you hold, such as a preloaded
association: `post.related(Post::comments).keyed(post.comments(), db.dialect())`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "bm_notes")]
# pub struct Note { pub id: Id<Note>, pub title: String, pub created_at: Timestamp, pub updated_at: Timestamp }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let key = Note::query().cache_key().on(db).await?;    // "notes/query-<md5 of the SQL>-2-20260108123456123456"
Note::query().cache_key_with(Note::created_at).on(db).await?;   // another timestamp column of this model
let rows = Note::query().load_keyed().on(db).await?;
assert_eq!(rows.cache_key(), key);                     // no statement
# Ok(()) }
```

`to_param` is the key as text; `#[model(to_param = name)]` appends the name, parameterized and cut at 20
characters on a hyphen, and a composite key joins its parts with `param_delimiter`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Firm>(&db).await?; run(&db).await }
# #[model(table_name = "bm_firms", to_param = name)]
# pub struct Firm { pub id: Id<Firm>, pub name: Option<String> }
# #[model(table_name = "bm_orders", primary_key = (shop_id, id))]
# pub struct Order {
#     pub shop_id: i64,
#     #[column(default)]
#     pub id: i64,
# }
# async fn run(db: &Db) -> Result<()> {
# let firm = Firm::new().set(Firm::id, Id::new(4)).set(Firm::name, "Flamboyant Software").create().on(db).await?;
assert_eq!(firm.to_param(), "4-flamboyant-software");
let order = Order::query().build(Order::new().set(Order::shop_id, 1).set(Order::id, 123));
assert_eq!(order.to_param().as_deref(), Some("1_123"));   // None until the key is set
# Ok(()) }
```

`Model::model_name()` is Rails' `model_name`, with the names routes and forms use; `to_key`, `to_partial_path`, `slice` and
`values_at` are those of `ActiveModel::Conversion` and `Access`. `Model::content_columns()` is Rails' too: the columns without the
key, the subtype column and those named `.._id` or `.._count`. `#[model(model_name = "Blog::Post")]` gives the Ruby-style
name, from which a `has_many` or `has_one` without `foreign_key` derives its key (`post_id`), or a function that returns a
`ModelName` (the derived key is then the struct's):

```rust
# use loco_orm::{naming::ModelName, prelude::*};
# fn main() {}
#[model(table_name = "bm_blog_posts", model_name = blog_post)]
pub struct Post { pub id: Id<Post>, pub title: String }

fn blog_post() -> ModelName { ModelName::in_namespace("Blog::Post", "Blog") }   // the engine's routes leave `blog_` out
# fn run(post: &Post) {
Post::model_name().route_key;                         // "posts"
post.to_partial_path();                               // "blog/posts/post"
post.to_key();                                        // the key columns as a list
post.values_at((Post::title, Post::id));              // the values, typed
post.slice((Post::title, Post::id));                  // name and value pairs
# }
```

`#[column(secure_password)]` marks the digest column (bcrypt, cost 12; `secure_password(cost = 4)` in tests; `secure_password(algorithm = argon2id)` for Argon2id). `digest` writes it and refuses a password over 72 bytes (1024 with Argon2id) with a `PasswordTooLong` validation error, `authenticate` is Rails'
`authenticate(password)`, and `authenticate_by` finds by the conditions and checks every password. Every password is checked; a stored digest costing more than 16 never matches.
Digests of both kinds match whatever the setting. On an Argon2id column `authenticate_by` replaces a bcrypt digest that matched, and an Argon2id one made with less work; a bcrypt column keeps the digest it has. Every refusal does the same hashing, whatever the record, the password or the digest. A missing or
empty password answers `None` without a statement. The conditions and a password are arguments, so neither can be left out, and conditions that name no
record (an `Option` that is `None`, `Cond::always()`, `Cond::all_of([])`) are an `Error::Configuration` before anything is read, as Rails raises `ArgumentError`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub token: String,
    #[column(secure_password(cost = 4))] pub password_digest: Option<String>,
    #[column(secure_password(cost = 4))] pub recovery_password_digest: Option<String>,
}

# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let user = User::new().set(User::token, "t").set(User::password_digest, User::password_digest.digest("abc123").expect("72 bytes at most")).create().on(db).await?;
assert_eq!(User::password_digest.authenticate(&user, "abc123"), Some(&user));
let found = User::query()
    .authenticate_by(User::token.eq("t"), password(User::password_digest, "abc123")).on(db)
    .await?;
assert_eq!(found, Some(user));
# Ok(()) }
```

`#[has_secure_password]` on the struct adds the virtual `password`. Its digest is made when
something reads it (`record.attribute(User::password_digest)`), so a new record has it before it is saved, and else by the
save. An empty password changes nothing and `None` clears the digest. `user.password_salt()` is
the salt of the stored digest. A column without `cost` follows `loco_orm::password::set_cost(n)` (Rails
`BCrypt::Engine.cost =`), and `loco_orm::password::set_min_cost(true)` (Rails `ActiveModel::SecurePassword.min_cost =`) gives
every new digest the lowest cost, whatever its column says; an app booted in the test environment has it on.

**Where the hashing runs.** A write or `authenticate_by` hashes on tokio's blocking threads, never on
the threads that serve requests, and takes its database connection afterwards. Half the cores hash at
once, at least 1 and at most 8, so Argon2id uses at most 8 x 19 MiB. Further callers wait: 16 for each
one that runs, at least 64. One more gets `Error::PasswordQueueFull`, which a Loco app answers with `503`
and `Retry-After`.

Inside your own transaction the connection is already taken, and it waits with you. Hash first:
`hash_passwords()` on a create or a change does it, and the write then hashes nothing.

```rust
# use loco_orm::prelude::*;
# #[model(table_name = "users")]
# #[has_secure_password]
# pub struct User { pub id: Id<User>, pub email: String }
# fn main() {}
# async fn run(db: &Db, user: User) -> Result<()> {
let change = user.change().set(User::password, "a new one").hash_passwords().await?;
db.transaction(async |tx| {
    change.update().on(tx).await
}).await?;
# Ok(()) }
```

Some calls are not async and hash where they are called: `digest`, `authenticate`, `validate()` of a change with a
`password_challenge`, and reading the digest of a record that is built but not saved.

`tests/suite_i/grp_aw_correlate/bm_features.rs` runs this page on SQLite and Postgres (`guide_cache_keys_page`).

## 143. Serialized documents: `serialize :content, type: Hash`

Rails' `serialize :content, type: Hash` reads a NULL column as `{}`, not as `nil`. `Json<T>` reads NULL as `None`;
`Serialized<T>` is the document type whose NULL reads as `T::default()`. Declare the column `Option<..>` (it is
nullable in the table); a row that is read is always `Some`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Topic>(&db).await?; run(&db).await }
# pub type Hash = BTreeMap<String, String>;
# #[model(table_name = "at_topics")]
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
let topic = Topic::new().create().on(db).await?;          // every column is NULL in the table
assert_eq!(topic.settings, Some(Serialized(Hash::new())));
assert_eq!(topic.tags, Some(Serialized(Vec::new())));
assert_eq!(topic.blob, Some(SerializedBlob(Vec::new())));
assert_eq!(topic.plain, None);
# Ok(()) }
```

The JSON text `null` an old writer stored and an empty blob read the same way. Only absence defaults: a document of
another type is `Error::Decode`, and so is a blob that is not JSON.

A document is written as the document. In a `Serialized<T>` column `None` and the default document (`{}`, `[]`) are both
written as NULL, as in Rails, so `where(settings: nil)` finds both. A `SerializedBlob<T>` column writes the empty document
as its bytes (`[]`), where Rails writes NULL.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Topic>(&db).await?; run(&db).await }
# pub type Hash = BTreeMap<String, String>;
# #[model(table_name = "at_topics")]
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
let topic = Topic::new().set(Topic::settings, Serialized(hash(&[("color", "blue")]))).create().on(db).await?;
let cleared = topic.change().set(Topic::settings, None::<Serialized<Hash>>).update().on(db).await?;
assert_eq!(cleared.settings, Some(Serialized(Hash::new())));       // NULL in the table, `{}` when read
let same = cleared.clone().change().set(Topic::settings, None::<Serialized<Hash>>);
assert!(same.changes().is_empty());                                // NULL over NULL
let nulls = Topic::query().filter(Topic::settings.is_null()).all().on(db).await?;
assert_eq!(nulls, [cleared]);
# Ok(()) }
```

Assigning `None` or the default document to a `Serialized<T>` read from NULL is no change, as in Rails. For a
`SerializedBlob<T>`, `None` is a change. The document type needs `Default`; one without does not compile.

## 146. Precision and the attributes API

**Precision.** `#[column(precision = n)]` (n at most 6) is Rails' `precision: n` on a `datetime`/`time` column: the
value is truncated to `n` fractional digits when it is assigned, so what the draft holds is what the database
stores and what a read returns. A column without it keeps what it is given. The migration side (`precision(Some(n))`)
rejects more than six digits with Rails' message.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; run(&db).await }
# use chrono::{NaiveDate, Timelike};
# fn time_with_nanos(n: u32) -> NaiveDateTime {
#     NaiveDate::from_ymd_opt(2024, 3, 5)
#         .and_then(|d| d.and_hms_nano_opt(10, 20, 30, n))
#         .expect("a valid time")
# }
# #[model(table_name = "vi2_events")]
# pub struct Event {
#     pub id: Id<Event>,
#     #[column(precision = 3)]
#     pub starts_at: Option<NaiveDateTime>,
# }
# async fn run(db: &Db) -> Result<()> {
let event = Event::new().set(Event::starts_at, time_with_nanos(123_456_789));
assert_eq!(event.attribute(Event::starts_at).map(|t| t.nanosecond()), Some(123_000_000));
# Ok(()) }
```

**Attributes.** Rails' `attribute :name, :type, default:` has two halves here. The default is
`#[column(initial = f)]` (`f` is a path to a function returning the value, called again for every `new()`, so a counter
or a clock works like Rails' proc default; `Model::column_defaults()` lists them). The type is an
`Attr<T: AttributeType>` field: `IntegerAttr<f64>` casts `"1.9"` to `1`, `FloatAttr` to `1.9`, `StringAttr<LIMIT>` carries
a limit, `DateTimeAttr<PRECISION, LIMIT, SCALE>` carries the options Rails forwards to the type. `Attr::<T>::cast(input)`
is the user-input cast. A `#[transient]` field takes `initial` too and is not stored.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; run(&db).await }
# use loco_orm::types::{Attr, IntegerAttr, StringAttr};
# fn five_hundred() -> Attr<IntegerAttr<f64>> { Attr(500) }
# #[model(table_name = "vi2_events")]
# pub struct Event {
#     pub id: Id<Event>,
#     #[column(initial = five_hundred)]
#     pub score: Option<Attr<IntegerAttr<f64>>>,
#     pub label: Option<Attr<StringAttr<5>>>,
# }
# async fn run(db: &Db) -> Result<()> {
assert_eq!(Event::new().attribute(Event::score).map(|s| s.0), Some(500));
let event = Event::new().set(Event::score, Attr::<IntegerAttr<f64>>::cast("1.9").unwrap().unwrap());
assert_eq!(event.attribute(Event::score).map(|s| s.0), Some(1));
# Ok(()) }
```

`Model::attribute_names()` (on a model with `#[transient]` fields) is the column names, then the attributes no column backs (`#[transient]`), as Rails'
`attribute_names`. Casting follows Rails: `IntegerAttr` truncates floats and makes `NaN` / infinity nil; a number its column cannot hold fails the
write. `StringAttr` prints a float the way Ruby does (`1.0`). `DateTimeAttr` and `TimeAttr` read
`"2020-01-01 10:00:00"`, `"Wed, 04 Sep 2013 03:00:00 EAT"` and `"06:07:08+09:00"`, and apply the offset. `DecimalAttr`
rounds a float to the scale, then to the precision. `BigIntegerAttr` holds a whole number past 64 bits in a `numeric`
column. `AttributeInput` also carries a date, a fraction, JSON and bytes for custom types.

A type tells whether an assignment is a change from what was assigned as well as from the two values
(`Type::Value#changed?`):

```rust
use loco_orm::cast::DecimalAttr;
use loco_orm::types::{AttributeInput, AttributeType};

type Price = DecimalAttr<8, 2>;
let zero = Price::cast("0".into()).unwrap();
let changed = |text: &str| {
    let input = AttributeInput::from(text);
    let new = Price::cast(input.clone()).unwrap();
    Price::changed_by(zero.as_ref(), new.as_ref(), &input)
};
assert!(!changed("0.0"));
assert!(changed("free")); // casts to 0, and is not a number
```

An array attribute is `Attr<ArrayAttr<T>>` ([section 431](#431-lenient-uuidattr-and-arrayattrt-casts)); a type object for a range is
not built (known gap), except the zone-aware ones. A time-zone-aware attribute is a `zone::Zoned` field
([section 525](#525-time-zone-aware-attributes)). `write::tracked::Tracked` follows a record changed in place (`<<`).
Not ported (deliberately): subclasses overriding a parent's attribute (`Class.new(Model)`).

## 151. Trimming a model's JSON (serializable_hash)

A model has no `to_json`: derive `serde::Serialize` and, when a response needs fewer columns, wrap the value in
`Serializable` and name columns and relations by their typed constants.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::{Serializable, Spec};
# #[derive(serde::Serialize)]
# #[model(table_name = "qc_s_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[derive(serde::Serialize)]
# #[model(table_name = "qc_s_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
let body = Serializable::new(&author)
    .only(Author::name)
    .include(Author::posts, Spec::new().only(Post::title))
    .to_json()?;
# Ok(()) }
```

The keys come out as Rails lists them: in the order `only` names them, else in the model's column order, then each
included relation in the order `include` names it. A Loco model's column order is its struct's field order (Rails reads
the table), so declare the fields in the table's order, as `generate model` does. `Spec::method` names a computed key
for an included level; `root("name")` wraps the outer object only, and an included relation never gets a root.
`loco-orm-corpus/apps/jsonx2` runs these options against ActiveRecord.

`to_json` gives the text, `as_json` the same as a `serde_json::Value`, and `serializable_hash` the keys without a root.
A `Serializable` is itself `Serialize`, so a hand-written `Serialize` can hand on a narrower view of its record.
`no_columns()` is Rails' `only: []`: just the computed keys and the included relations.
`loco_orm::serializable::from_json::<Author>(text, include_root)` reads a record back, from inside the outer object when
`include_root` is true. `ValidationErrors` serializes as Rails' `errors.to_json`: `{"name":["can't be blank"]}`.

`only` beats `except`; an STI model's inheritance column is left out unless you ask for it; an included
relation is filtered by its own `Spec`, never the parent's. `.root("author")` wraps the object under a key and
`to_json_list(&authors, &spec, root)` renders a list. A relation that is nil has no key (an empty
collection stays `[]`), as in Rails. A `Json<T>` column embeds its document; for Rails' time and decimal shapes mark the
field `#[serde(serialize_with = "loco_orm::serializable::timestamp")]` (`.000Z`) or `decimal_opt` (`"12.5"`). A `Serialized<T>` column writes the
empty document (`{}`, `[]`) as NULL and reads NULL back as the empty value.

### Composite keys from strings, readonly relations, module table names

A string id is parsed at the caller boundary into the key's Rust type, then handed to the writer:
`author.assoc(CrAuthor::books).set_ids(parsed).on(&tx)` and `CrOrder::counters([parsed]).reset(CrOrder::books)` take
`(Id<CrAuthor>, i32)`, not `["1", "2"]`. A `readonly` relation yields `Readonly<T>` rows with no write API. A module's
table prefix or suffix is written on the model: `#[model(table_prefix = "global_")]`, `#[model(table_suffix = "_global")]`;
an explicit `table_name = ".."` is used as written.

## 165. `alias_attribute`, `has_attribute` and a table alias for `from`

`#[model(alias_attribute(new_name = "column"))]` names a second spelling of a column. `Model::has_attribute(name)` is
true for a column, a `#[transient]` field or an alias, and false for anything else (Rails `has_attribute?`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Company>(&db).await?; run(&db).await }
# #[model(table_name = "companies", alias_attribute(new_name = "name"))]
# pub struct Company { pub id: Id<Company>, pub name: String, #[transient] pub metadata: String }
# async fn run(db: &Db) -> Result<()> {
// #[model(table_name = "companies", alias_attribute(new_name = "name"))]
// pub struct Company { /* .. */ #[transient] pub metadata: String }

assert!(Company::has_attribute("name"));
assert!(Company::has_attribute("new_name"));
assert!(!Company::has_attribute("nope"));
# Ok(()) }
```

An alias is the column under a second name: `Topic::heading` in a condition, `order`, `group`, `select`
or a changeset's `will_save_change_to` / `attribute_was` / `attribute_change` is `Topic::title`, `.set(Topic::heading, "x")` on
`Topic::new()` and on `topic.change()` sets `title`, and an alias in a `Serializable` `only` names the column.
A record is read through its field (`topic.title`): a method `heading()` would clash with the const, which is
Rust-forced. Errors are keyed by the column the rule is on (`#[validate]` sits on the field), and
`errors.on(Topic::heading)` reads the same list; Rails keys them by the name the rule was written with.
Corpus app `aliases`; `tests/suite_k/grp_xf_z1/xj_trial.rs`.

`Query::from_alias::<A>()` reads the model's rows under a declared table alias (`FROM "t" AS "a"`), so a `from_query`
subselect or a self-join can name its own table.

Rails: `alias_attribute`, `has_attribute?`, `Model.from("t", :a)`.

## 354. Named rows: `#[derive(Row)]` for raw SQL and `#[projection]` with `select_as`

A tuple names nothing. `#[derive(Row)]` reads a raw statement's rows into a struct by column
**name**, so the select list can be in any order and can return more columns than the struct
reads. A field of type `Option<T>` reads a column that can be NULL; `#[row(rename = "..")]`
names the column when it is not the field's name, and `#[row(crate = loco_rs::orm)]` on the
struct names the ORM crate in an app that depends on `loco-rs` alone. Any type a tuple entry can be works as a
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
    .all().on(db)
    .await?;
# let _ = rows;
# Ok(()) }
```

A column the statement does not return is an `Error::Decode` that names the struct and the
column; of two columns with one name the last is read; a NULL in a field that is not an `Option` is the same error.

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
let lines: Vec<BookLine> = Book::query().order(Book::title).select_as::<BookLine>().all().on(db).await?;
let cheap: Option<BookLine> = Book::filter(Book::price.lt(Decimal::from(10)))
    .select_as::<BookLine>()
    .first().on(db)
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
    .group(Book::year_published)
    .order(Book::year_published)
    .select_as::<YearStat>()
    .all().on(db)
    .await?;
# let _ = stats;
# Ok(()) }
```

Not built: `select_as` over a column of a joined model (a projection names the columns of the
one model it is declared for; select a tuple across a join), `stream` for a named row, and
`#[derive(Row)]` on a tuple struct or enum. A common table expression as a struct is `#[cte]`, not `derive(Row)`.

## 431. Lenient `UuidAttr` and `ArrayAttr<T>` casts

`Attr<UuidAttr>::cast(text)` is PostgreSQL's uuid cast: braces, a hyphen after any group of four
digits, any case and no hyphens all give the same `Uuid`; a blank or invalid string is `None`.
`Attr<ArrayAttr<T>>::cast("{1,2,3}")` reads an array literal and casts each element by `T`
(`""` and a non-literal give `[]`; `NULL` elements are left out). `parse_uuid_lenient` and
`parse_pg_array_literal` are the underlying parsers.

## 432. `quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard

`loco_orm::raw::quoting` is Rails' adapter `Quoting`: `quote(&Bind, dialect)` writes a value as a SQL literal
(`'NaN'`, `'Infinity'` and `'-Infinity'` for non-finite floats; a bare decimal; a time of day pinned to
`'2000-01-01 12:30:00.999999'`; a boolean as `TRUE`/`FALSE` on both databases),
`quote_string` doubles `'`, `quote_column_name` / `quote_table_name` quote identifiers, `quote_rational(3, 4)`
is `3/4`, and `type_cast` hands SQLite a boolean as `1`/`0` and a decimal as its float.
`quote_integer(n, dialect, raise_wider_than_64bit)` raises `ValueOutOfRange` for a PostgreSQL integer beyond
64 bits unless the switch is false.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# use loco_orm::types::Bind;
# use loco_orm::error::Dialect;
# async fn run(db: &Db) -> Result<()> {
use loco_orm::raw::quoting::{quote, quote_integer};
assert_eq!(quote(&Bind::F64(f64::NAN), Dialect::Postgres)?, "'NaN'");
assert_eq!(quote(&Bind::Bool(true), Dialect::Sqlite)?, "TRUE");
assert!(quote_integer(i128::from(i64::MAX) + 1, Dialect::Postgres, true).is_err());
# Ok(()) }
```

## 455. Named types you meet in signatures

Twelve public names turn up in compiler messages and rustdoc before they turn up in an example. Each is a value you
already hold; naming it lets you store it, pass it on or write it in a signature.

**`KeysetQuery` and `KeysetTerm`.** `Query::keyset(&k)` returns a `KeysetQuery`; `.after(cursor)` and `.limit(n)` keep it one,
and `.into_query()` turns it into the ordinary `Query` (the `ORDER BY` and the seek condition are then plain query state, so
`.filter(..)` and `.includes(..)` apply). A `KeysetTerm` (`query::Term`) is one resolved `ORDER BY` term of the keyset.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let newest = Keyset::by((Book::created_at.desc(), Book::id.desc()));
let page: loco_orm::KeysetQuery<_, _, _, _> = Book::query().keyset(&newest).limit(10);
let plain = page.into_query().filter(Book::title.eq("Dune"));
let rows = plain.all().on(db).await?;
# let _ = rows;
# Ok(()) }
```

**`RoleDb`.** `db.connected_to(Role::Reading)` ([connections-and-schema, section 482](connections-and-schema.md#482-connected_torole)) is a `RoleDb`: an executor bound to a role. `.role()` says which.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
use loco_orm::{Role, RoleDb};
let reading: RoleDb = db.connected_to(Role::Reading);
assert_eq!(reading.role(), Role::Reading);
let n = Book::query().count().on(&reading).await?;
# let _ = n;
# Ok(()) }
```

**`Coalesced`.** `coalesce_of(a, b)` has the type `Coalesced<A, B>`: the scope of both, the type of `a`, and the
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

**`CollectionHook` and `Habtm`.** `before_add = f` / `after_add = f` on a `has_many` or habtm ([differential-tests, section 332](differential-tests.md#332-nested-filtered-and-counted-preloads-across-contexts) callbacks) take a plain
`fn(Owner<'_, S>, Member<'_, T>) -> Result<()>`; that signature is `CollectionHook<S, T>`. `Habtm` is the marker trait of a
`has_and_belongs_to_many` relation; `attach`/`detach` are bounded by it, so a `has_many` cannot be passed to them.

**`Locales::current_messages` and `scoped_locale`.** Inside `with_locale("es", ..)` ([connections-and-schema, section 490](connections-and-schema.md#490-locale-switching-for-validation-and-error-messages)), `scoped_locale()` is `Some("es")`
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

**`DataStep` and `DataFuture`.** A data step of a migration, `s.run(|db| Box::pin(async move { .. }))` ([migrations, section 3](migrations.md#3-writing-a-migration)), is stored as a
`DataStep`; the closure returns a `DataFuture<'a>`, which is `Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>`. A helper that
builds the future is written with that return type:

```rust
# use loco_orm::prelude::*;
use loco_orm::{exec::Connection, migrate::DataFuture};
fn backfill(db: &Connection) -> DataFuture<'_> {
    Box::pin(async move { let _ = db; Ok(()) })
}
```

**`raw::ExecQuery` and `raw::RawInsert`.** `raw::exec_query(sql)` ([querying, section 430](querying.md#430-raw-statements-an-empty-read-keeps-its-columns-exec_query-insert)) builds an `ExecQuery` and `raw::insert(sql)` a `RawInsert`;
each takes `.bind(v)` once per placeholder and ends in `.run().on(db)`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
use loco_orm::raw::{self, ExecQuery, RawInsert};
# async fn run(db: &Db) -> Result<()> {
let update: ExecQuery = raw::exec_query("UPDATE books SET title = ? WHERE id = ?").bind("Dune").bind(1_i64);
let insert: RawInsert = raw::insert("INSERT INTO books (title) VALUES (?)").bind("Emma").returning("id");
# let _ = (update, insert, db);
# Ok(()) }
```
### 339.5 Fixes from the size cells

`Model::find_many` with a composite key sends the list in chunks of `30000 / key width`, so a list past
the driver's variable limit no longer fails (`Query::filter_keys` is one statement in your query, so a
list past the limit there is still the driver's error: use `find_many`). `check_schema` on SQLite no
longer reports `NullabilityMismatch` for a single-column `INTEGER PRIMARY KEY [AUTOINCREMENT]`, which is
the rowid alias and never holds NULL even when the DDL leaves out `NOT NULL`.

## 521. Another stored text for a variant: `#[also("..")]`

Rails maps a stored `type` to a class with `find_sti_class`, so a table can hold names the class family no longer writes (`Legacy` rows that are cars).
A `#[db_enum]` variant takes `#[also("Legacy")]` (any number of them): that text reads as the variant and is never written. A subtype's query
still filters on the primary text only, as Rails' `type IN (sti_name, ..)` does.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[db_enum]
pub enum Kind {
    #[stored("Car")]
    #[also("Legacy")]
    Car,
    #[stored("Lorry")]
    Truck,
}
# fn main() {}
```

`loco-orm/tests/suite_k/grp_xf_z1/xf_db_enum_also.rs` runs this page on SQLite and Postgres.

## 530. Blank secure tokens

A `#[column(secure_token)]` column given an empty or whitespace-only string gets a generated token on create, like an absent one (Rails `has_secure_token`: `new_record? && !query_attribute(attribute)`). A non-blank value is kept. `loco-orm-corpus/apps/tokensx2` matches ActiveRecord on SQLite and PostgreSQL.

## 534. `store` over a text column and a NULL `serialize`

Rails' default `store :settings, accessors: [:color], coder: JSON` keeps the hash in a `text` column. Declare the column
`Option<AsText<Json<Settings>>>` and each accessor as `Key::text_json(Profile::settings, |s| s.color.clone())` (a json
column takes `Key::new`, an `hstore` column `Key::hstore`): `will_save_change_to_key`, `attribute_was_key`,
`attribute_change_key`, `saved_key_change` and `key_before_last_save` are `color_changed?`, `color_was`, `color_change`,
`saved_change_to_color` and `color_before_last_save`. `prefix:` / `suffix:` name the Rails method, so here they are the
name of the const. A NULL `serialize :prefs, type: Hash` column (`Option<AsText<Serialized<Map>>>`) is `{}` for
`attribute_was` as well as for a read.

## 540. Function and sequence defaults: `default_function`

A column the database fills with a function or a sequence (`DEFAULT CURRENT_DATE`, `nextval(..)`) is `#[column(default_function)]`: `new()` holds nil, `create` leaves it out of the `INSERT` and reads the value back through `RETURNING` (not on SQLite for a generated column). Assigning nil is no change, as in Rails (partial inserts), so `.set(Widget::code, None)` does not override the default. A static default is `#[column(default, initial = f)]` (an explicit nil is then NULL). `loco-orm-corpus/apps/dbdefaults` matches ActiveRecord on SQLite and PostgreSQL.

## 543. `decimal(p, s)` rounds on assignment

`#[column(decimal(12, 2))]` on a `Decimal` (or `Option<Decimal>`) field does what Rails' decimal cast does with the column's
scale: an assigned value is rounded to `s` digits, half away from zero (`BigDecimal#round`: `2.675` is `2.68`, `-0.005` is `-0.01`,
not banker's rounding), on `create`, `update` and `insert_all`. The record `create` returns holds the rounded value. NULL stays
NULL. Without the attribute a `Decimal` is stored as given (an unbounded `numeric`, `t.decimal_unbounded`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model]
pub struct Price {
    pub id: Id<Price>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
}
# fn main() {}
```

A value with more than `p - s` digits before the point is `Error::ValueOutOfRange` naming the column, on both databases, before
anything is sent. `tests/suite_k/grp_xf_z1/xf_decimal_scale.rs` runs this on SQLite and PostgreSQL.

## 545. The password reset token

Every `#[column(secure_password)]` column has Rails 8's reset token unless it says `reset_token = false`: `User::password_digest.reset_token(&user)` is `user.password_reset_token`, `User::password_digest.find_by_reset_token(token).on(db)` is `User.find_by_password_reset_token(token)` (`None` for a bad, expired or superseded token; `find_by_reset_token_or_fail` raises `InvalidSignature` or `NotFound`). With `#[has_secure_password]` these are `user.password_reset_token()`, `user.password_reset_token_expires_in()`, `User::find_by_password_reset_token(token)` and `User::find_by_password_reset_token_or_fail(token)`. The token lives 15 minutes (`secure_password(reset_token(expires_in = 3600))` changes it) and carries the last ten characters of the digest's salt, so a new password, even the same text, ends it. A second attribute has its own purpose (`recovery_password_reset`). `ResetToken<user::password_digest>` is the same token as a `find_by_token_for` purpose. `reset_token = false` leaves the column without `ResetsPassword`: calling it does not compile (Rails: NoMethodError). `loco-orm-corpus/apps/securepass2` matches ActiveRecord on SQLite and PostgreSQL.

## 525. Time-zone-aware attributes

`loco_orm::rails_time::Zone` is Rails' `Time.zone` as a value (no ambient zone). The database keeps the UTC
instant; the zone converts at the edges, as `time_zone_aware_attributes` does.

```rust
use loco_orm::rails_time::Zone;
# fn main() -> Result<(), loco_orm::rails_time::ZoneError> {
let pacific = Zone::named("America/Los_Angeles")?;
let stored = pacific.parse("2016-07-01 10:15:00")?;            // assign: read in the zone, 17:15 UTC
assert_eq!(pacific.local(stored).to_rfc3339(), "2016-07-01T10:15:00-07:00"); // read: shown in the zone
# Ok(()) }
```

A field that converts by itself is `zone::Zoned` (`Attr<ZonedAttr>`): it is read and assigned in the zone set with
`zone::with_zone(zone, future)`, Rails' `Time.use_zone`, and in UTC outside one. `zone::TimeZone::named` also takes Rails' names.

`parse` follows `Time.zone.parse`: a string with its own offset keeps it; a wall time that happens twice is the
earlier one and one that never happens moves on by the gap. A `Zone`'s name is an IANA one. Tested on SQLite and PostgreSQL (scalar and
`timestamptz[]`) in `tests/suite_f/grp_d1838_dy/d1838_time_zone.rs`.

## 554. A text enum whose key is not its stored text: `#[label]`

Rails' `enum :tag, { red: "r", blue: "b" }` keys a variant by one word and stores another. `#[stored("r")]` is the stored text; `#[label("red")]`
is the key `EnumLabels` answers with (`label()`, `from_label`, `LABELS`, the mapping `Post.tags`). A variant without `#[label]` keeps the stored text as its key.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[db_enum]
pub enum Tag {
    #[stored("r")] #[label("red")]  Red,
    #[stored("b")] #[label("blue")] Blue,
}
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub tag: Tag }
# fn main() {
assert_eq!(Tag::from_label("red"), Some(Tag::Red));
assert_eq!(Tag::Red.as_db(), "r");      // what the column holds (`DbEnum`)
Item::filter(Item::tag.eq(Tag::Red));   // WHERE tag = 'r'
# }
```

An integer enum's key is the snake_case variant name, as before. Rails' generated names (`level_high?`, `Post.level_high`, `paid_tier`, `phase_late!`,
`blue_tag`) are generated for the columns named in `#[db_enum(.., on(Post::level))]`; without it the typed form is `Post::level.eq(Level::High)` and an assignment `.set(Post::level, Level::High)`.
`loco-orm/tests/suite_k/grp_xf_z1/xi_enum_label.rs` runs this on SQLite and Postgres; the corpus app `enumprefix` (16 steps) diffs prefixes, suffixes, shared labels, the array form,
`default:`, `validate:` and `scopes: false` against ActiveRecord.

## 558. A store that clears to NULL: `AsText<Serialized<T>>`

Rails' `store :settings, coder: JSON` dumps an empty store as NULL. A typed store is `Option<AsText<Serialized<Settings>>>` (a text column) or `Option<Json<Options>>` (a json column, `store_accessor`): `Serialized<T>` writes `T::default()` as NULL and reads NULL as `T::default()`. A key is `Key::text_serialized(Account::settings, |s| s.color.clone())` (text) or `Key::new(Account::options, |o| ..)` (json), and its dirty forms (`will_save_change_to_key`, `attribute_change_key`, `saved_key_change`, ..) are `color_changed?`, `color_change`, `saved_change_to_color`. `Key::text_json` is the key of an `AsText<Json<T>>` column, which keeps `{}`. A store with arbitrary keys is `AsText<Serialized<Map>>`. `loco-orm-corpus/apps/storex` matches ActiveRecord on SQLite and PostgreSQL.

## 561. `stored_attributes` and reading a store by key

`#[column(stored(color, size))]` on a store column names its keys (Rails `store :settings, accessors: [:color, :size]` / `store_accessor :options, :language`); `Account::stored_attributes()` answers the list, `[("settings", ["color", "size"]), ..]`, in declaration order, like Rails' `stored_attributes`. The `Stored` trait (in the prelude) reads a store by key name, the counterpart of `record.settings[:color]` (a typed store has one spelling of a key, so symbol/string indifference is the `&str`): `account.settings.stored("color")` is the JSON value or `None` (absent, null, or a NULL store), and `stored_keys()` lists the keys the document holds. It works on `Serialized<T>`, `AsText<..>`, `Json<T>` and an `Option` of them. `loco-orm-corpus/apps/storex` (Z06) matches ActiveRecord on SQLite and PostgreSQL.

## 564. `DecimalAttr`, `BooleanAttr`, `DateAttr`, `JsonAttr`: the types Rails names

`attribute :price, :decimal, precision: 5, scale: 2`, `:boolean`, `:date` and `:json` over a column are `Attr<T>` fields of these types:

| Rails | loco-orm | casts |
|---|---|---|
| `:decimal, precision: P, scale: S` | `Attr<DecimalAttr<P, S>>` | an integer or text is exact; a float is first rounded to the scale, then to `P` significant digits (at most 16); then half up to the scale (`"12.345"` is `12.35`, `"abc"` is `0`, `""` is nil) |
| `:decimal` | `Attr<ExactDecimalAttr>` | as above, but nothing is rounded: the float `12.3` is `12.3` |
| `:boolean` | `Attr<BooleanAttr>` | `0 f F false FALSE off OFF` and the integer 0 are false, `""` is nil, anything else true (`0.0` and `BigDecimal(0)` are true: Rails tests a Set) |
| `:date` | `Attr<DateAttr>` | `cast::date` (ISO, `YYYY/MM/DD`, `DD/MM/YYYY`, `YYYYMMDD`, `D Mon YYYY`), a time keeps its day, an impossible date is nil |
| `:json` over text | `Attr<JsonAttr>` | a value is the document it encodes (a string stays a string); the column holds its JSON text; text that is not JSON reads as `null`; key order is no change |

**An attribute default is a change.** `#[column(initial = f)]` on a column the database does not fill (no `default`) is `attribute :x, default: ..`: the new
record's `changes` list it from NULL to the default, as Rails' `Post.new.changed` does. With `#[column(default, initial = f)]` the default is the database's and
equal values are not a change (as before).

Not mirrored: Rails' `:date` returns an Integer assigned to it unchanged (`born = 20260304`); a typed `Date` cannot hold it.
`loco-orm/tests/suite_k/grp_xf_z1/xi_attr_builtin.rs` runs this on SQLite and Postgres; the corpus app `attrtypes2` (12 steps) diffs it against ActiveRecord.

**Attributes declared while the program runs.** A `#[model]` fixes its attributes when it is compiled. When they are only known
at run time (a form an administrator edits, the columns of an import), `loco_orm::attributes` has Rails'
`ActiveModel::Attributes` without the class: `AttributeRegistration` holds the declarations, and each
`default_attributes()` is a new `AttributeSet`.

```rust
use loco_orm::attributes::{AttributeRegistration, Typed};
use loco_orm::types::{AttributeInput, IntegerAttr, StringAttr};

# fn main() -> loco_orm::Result<()> {
let form = AttributeRegistration::new();
form.attribute("seats", Typed::<IntegerAttr<i64>>::new())
    .attribute("title", Typed::<StringAttr<{ usize::MAX }>>::new())
    .default_value("title", "Untitled");

let mut answers = form.default_attributes();
answers.write_from_user("seats", "4.4")?;                     // cast as Rails casts it
assert_eq!(answers.fetch_value("seats")?, &AttributeInput::Int(4));
assert_eq!(answers.fetch_value("title")?, &AttributeInput::Text("Untitled".to_owned()));
assert!(answers.attribute("seats").changed()?);
assert!(answers.write_from_user("color", "red").is_err());    // Error::UnknownAttribute
# Ok(()) }
```

`form.inherit()` starts from the declarations of `form`, as a subclass does. A type of your own implements `ValueType`;
`alias_attribute`, `decorate_attributes` and `type_for_attribute` are Rails' methods of those names.

| Name | What it is |
|---|---|
| `assign` | `assign_attributes`: several names and values; it stops at the first unknown name. |
| `UserDefault` | A default: a value, or a function called for each new set (`default: -> { .. }`). |
| `attribute_untyped`, `attribute_shared` | A declaration without a type, and one with a type that is already shared. |
| `AttributeTypes`, `attribute_types`, `cast_types`, `value_type` | Types by name (a `Value` for a name that has none); the types of the declarations; the types of a set; the type of one attribute. |
| `Builder`, `build_from_database` | Makes a set of what a query returned. A name with a type but no value takes its default, or is `uninitialized`. |
| `Attribute`: `original_value`, `value_before_type_cast`, `value_for_database`, `value_mut`, `value_or` | The value before any assignment, before the cast, as stored, to change in place, or a fallback when it was not loaded. |
| `initialized`, `has_been_read`, `changed_in_place` | Whether it was loaded or assigned, was cast, and differs from what the database holds. |
| `with_value_from_user`, `with_value_from_database`, `with_cast_value`, `with_type`, `with_shared`, `with_user_default`, `forgetting_assignment` | The attribute with another value, type or default, or no longer changed. |
| `AttributeSet`: `attribute_mut`, `fetch_value_or`, `to_hash`, `accessed`, `values_before_type_cast`, `values_for_database` | One attribute to change in place, a value or a fallback, and all names with their values. |
| `write_from_database`, `write_cast_value` | Writes a value the database returned, or one its type does not cast. |
| `ValueType`: `serialize_value`, `assert_valid_value`, `serialize_cast_value`, `changed_in_place`, `downcast_ref`, `equals` | Make what the database stores (Rails `serialize`), refuse a value before it is assigned, skip work for a cast value, compare with the stored value; the type as a concrete type, and the same type with the same options. |

## 566. A coded column writes NULL for its default

Rails' `serialize` writes NULL for a value equal to what the coder loads from NULL (`Type::Serialized#serialize`: `return if default_value?(value)`): an empty `Hash` for a JSON coder, and for a custom coder whatever `load(nil)` answers (`[]` for a CSV coder is NULL, not `""`). `Coded<C>` follows: a value whose `dump` equals the dump of `C::load(None)` is bound as NULL, so a cleared column and a never-set one are the same row; a codec with `NULL_FOR_DEFAULT = false` (`JsonText`, `JsonEscaped`) writes its text instead. A stored document of the wrong type fails the read, a plain model over the table reads the stored text, `update_all` and `select(col)` go through the coder. `loco-orm-corpus/apps/serializex2` matches ActiveRecord on SQLite and PostgreSQL.

## 568. Decimals: projections take the column's scale, `numericality` takes a `Decimal`

A `#[column(decimal(p, s))]` column casts what a projection reads to its scale, as Rails casts a plucked value with the column type:
`Line::query().select(Line::price)` and a `group` tuple read `19.995` (which SQLite keeps when an expression wrote it) as `19.99`
(the model read already did). `numericality(greater_than = Decimal::ZERO, less_than_or_equal_to = d("99.99"))` works on a `Decimal` column, and so
does a plain `greater_than = 0`; the message names the bound (`must be greater than 0`; a `Decimal` bound shows its fraction, `0.0`). `serializable::decimal_opt` is the `serialize_with` that
writes a decimal as Rails' `as_json` does (`"20.0"`).

`sum` of a decimal column is a `Decimal` (`Some(0)` over no rows), `avg_decimal(col)` a `Decimal` (SQLite averages in floating point), `average` an `f64`; a raw SQL expression sum (`sum(price * qty)`) is a `Decimal` here on both dialects, where Rails answers a `Float` on SQLite and a `BigDecimal` on PostgreSQL.
Text that is not a number (`"abc"`) is never a `Decimal`: `cast::decimal` reads it as `0`. Keep the text in a `String` field with `numericality` for Rails' `is not a number`.
`loco-orm/tests/suite_k/grp_xf_z1/xi_decimal_read.rs` runs this on SQLite and Postgres; the corpus app `decimalx` (10 steps) diffs rounding on write, reads, aggregates, `where`
with text / decimals / floats, numericality, expressions in `update_all`, ordering and grouping, and JSON against ActiveRecord.

## 586. Asking a model about its family: `sti_name`, `base_class_name`

`Dog::sti_name()` is what a `Dog` writes in the inheritance column: the kind's `#[stored("..")]` text (`"Namespaced::Company"` if the kind says so, which is Rails' `store_full_sti_class` as a declaration), or the model's name for a model that is not a subtype. `Puppy::base_class_name()` is the root of the family (`"Animal"`, from `within = [Animal]`); `Dog::base_class()` and `Dog::descends_from_base()` are `false` for a subtype and `true` for a base model (Rails `base_class?`, `descends_from_active_record?`). An abstract class is a type that implements `model::AbstractModel` ([section 591](#591-reference-the-remaining-public-names)). `types::compute_type::<Kind>("Company", "Firm")` reads a stored class name as its kind, and a name no kind has is `Error::Configuration` with Rails' `uninitialized constant` message; it does not look up a model by a string.

## 591. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Coded attributes**

| Name | What it is |
|---|---|
| `JsonEscaped` | `JsonText` with `encode_options: { escape: true }`: `<`, `>`, `&` and the line separators are written as `\uXXXX` escapes, as ActiveSupport's JSON encoder does. |
| `JsonText` | Rails' `ActiveRecord::Coders::JSON` over a `text` column: the document is compact JSON text and a blank text reads as nil (JSON `null`). |
| `Yaml` | Rails' `serialize :content` with its YAML coder (the `Psych` document form: `--- text` for a scalar, `---\n- a\n- b` for a list). |

**Integrity**

| Name | What it is |
|---|---|
| `disable_referential_integrity_pinned` | disable_referential_integrity on one connection taken from `db`: the block gets that connection and runs every statement on it, so SQLite's per-connection `PRAGMA foreign_keys` switch covers them. |

**Model traits and columns**

| Name | What it is |
|---|---|
| `AbstractModel` | Rails `self.abstract_class = true`: a parent that maps no table. |
| `ByKey` | A model with a single-column primary key. |
| `Instantiable` | A class that can be instantiated (Rails `new`): every writable `#[model]`. |
| `NPlusOneRecord` | A record in Rails' `strict_loading!(mode: :n_plus_one_only)`. |
| `attribute_inspect` | Rails' `attribute_for_inspect(:name)`: the column's value as `inspect` writes it (a string over 50 characters is cut and ends in `...`, a NULL is `nil`, a filtered column `[FILTERED]`). |
| `attributes_for_inspect` | Rails `Model.attributes_for_inspect`: the columns `inspect` and `pretty_print` list, in order; `None` is Rails' `:all` (every column, the default). |
| `bind_is_blank` | Whether a bound value is a blank string (Rails `blank?`: empty or only whitespace): a secure token column given one is generated, as Rails' `query_attribute` is false for it. |
| `declared_query_constraints` | Rails `query_constraints_list` for a model that may have no primary key: the declared `#[model(query_constraints = (..))]` columns, else `None`. |
| `decrement_now` | Rails `decrement!(:views, by)`: increment_now by `-by`. |
| `delete_by` | One `DELETE` of the rows matching a condition, no hooks (Rails `Post.delete_by(..)`). |
| `destroy_by` | destroy_all of the rows matching a condition (Rails `Post.destroy_by(..)`). |
| `destroy_with` | destroy with the parent record in hand (Rails `reply.destroy` of a reply whose `belongs_to :topic, counter_cache: true, touch: true` target is loaded): the counter goes down silently, and the given parent runs its touch callbacks. |
| `find_present` | The rows with these keys that exist (Rails `where(id: ids)`): a missing key is no row, not an error, and a repeated key is one. |
| `fourth` | The fourth row in primary-key order (Rails `Post.fourth`). |
| `full_inspect` | Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists. |
| `increment_now` | Rails `increment!(:views, by)`: one `UPDATE .. SET views = COALESCE(views, 0) + by` of this row, without validation, hooks or `updated_at`. |
| `inspect_class` | Rails' `Model.inspect` (the class): `Topic(id: integer, title: string, ..)`, each column of the live table with Rails' type name, or `Topic(Table doesn't exist)`. |
| `instantiate` | `Model.new` (the same as the model's own `new()`). |
| `into_change` | change for a record you own and no longer need: starts the changeset without cloning it (the record becomes the baseline). |
| `set_attributes_for_inspect` | Rails `Model.attributes_for_inspect = [:id, :title]`: `inspect` and `pretty_print` list only these columns, in this order (`full_inspect` still lists every one). |
| `set_attributes_for_inspect_all` | Rails `Model.attributes_for_inspect = :all`: every column (the default). |
| `take_n` | Any `n` rows, no order added (Rails `Post.take(n)`). |
| `toggle_now` | Rails `toggle!(:published)`: toggle written at once the way `update_attribute` writes it, hooks and `updated_at` included and validation skipped. |
| `where_attribute` | Rails `Model.where("name" => value)` / `find_by("name" => value)`: a condition on the column a *string* attribute name resolves to at run time (an `alias_attribute` name included). A name no column answers to is `Error::UnknownAttribute`. |

**MessagePack columns**

| Name | What it is |
|---|---|
| `MessagePackRecord` | `ActiveRecord::MessagePack`: a record as MessagePack, with the relations a query loaded: `load::<post::With<(post::author,)>>(&dump(&row)?)`. A `#[polymorphic]` reference cannot be written. |
| `RailsYaml` | Rails' YAML text of a record (`active_record_yaml_version: 2`). |
| `dump_as` | dump under another class name (a record whose class has since been removed). |
| `dump_tracked`, `load_tracked` | The YAML of a `Tracked` record: its values and the ones it was loaded with, so `changes` survives. |
| `dump_unsaved`, `load_unsaved` | The YAML of a record that is not saved, which is still new when it is read. |
| `dump_binds` | The YAML of column values in column order (`new_record` is true for a record not yet saved). |
| `extension_types` | The extension types dump uses for `record`, sorted: Rails' `registered_types`. |
| `load_binds` | The column values (in column order) a document holds, for a record that is not saved and so is not a model value. |

**Serializable attributes**

| Name | What it is |
|---|---|
| `include_root` | Rails `ActiveRecord::Base.include_root_in_json = true`: the root key is the model's `model_name.element`, its underscored name without the module (`Admin::NamespacedContact` is `namespaced_contact`). |
| `timestamp_opt` | timestamp for an optional column (`None` is `null`). |

**Value types**

| Name | What it is |
|---|---|
| `Casted` | A value together with the text it came from (Rails `<attr>_before_type_cast` and `<attr>_came_from_user?`): the text, the typed value it casts to, and whether the text is a user's or the database's. |
| `HashLookupTypeMap` | Registrations by exact key; a lookup carries extra arguments for the registration. |
| `Matcher` | What a registration matches (Rails' `key === lookup_key`: a string, a case-insensitive pattern, a number, a range, or a predicate). |
| `RangeError` | A number out of range for the column's size (Rails `ActiveModel::RangeError`). |
| `TypeMap` | Registrations matched against a lookup key, with an optional parent. |
| `TypeRegistry` | A set of named, optionally adapter-specific, constructors of `T`. |
| `add_modifier` | `add_modifier({ key: value }, wrap, adapter:)`: lookups that carry these keywords build the type without them and pass it through `wrap`. |
| `assembled` | A value assembled from several parameters (Rails `written_on(1i)` ..): the text is the value's own, and the user typed no single piece of it, so `came_from_user` is false. |
| `before_type_cast` | Rails `<attr>_before_type_cast`. |
| `came_from_user` | Rails `<attr>_came_from_user?`. |
| `fetch` | `fetch(key, *args) { default }`: memoised per key and arguments. |
| `force_override` | `override: true`: this registration wins over an adapter-specific one of the same name. |
| `from_database` | A value read from the database: its text, and no user. |
| `from_user` | Text from a user (a request parameter) cast by `cast`. |
| `integer_for_write` | The value an assignment writes: the cast value (`"abc"` is 0, as `Post.new(views: "abc")` holds 0) checked against the column's size (Rails `serialize_cast_value`). |
| `integer_serialize` | `ActiveModel::Type::Integer#serialize` of text itself (a value in a `where`, not an assignment: `"abc"` is NULL) for a column of `bytes` bytes (4 for `integer`). |
| `lookup_for` | lookup for a connection's dialect (Rails' default `adapter:`). |
| `lookup_kw` | lookup with keyword arguments: modifiers whose keywords are all present (and whose adapter applies) wrap the result, the first registered outermost; the keywords they consume are not passed on. |
| `no_override` | `override: false`: a more specific registration of the same name wins over this one. |
| `register_with` | `register_type(key) { \|key, *args\| .. }`. |
| `unsigned_integer_serialize` | `ActiveRecord::Type::UnsignedInteger#serialize` of a number for a column of `bytes` bytes (4 for `int unsigned`): the value written to the database. |
| `with_parent` | An empty map that asks `parent` for what it does not know. |

**Time zones**

| Name | What it is |
|---|---|
| `Zoned` | A zone-aware `datetime` field. |
| `InfinitableZoned` | A zone-aware `datetime` field that may be PostgreSQL's `infinity` or `-infinity`. |
| `ZonedRange` | A range of zone-aware times (`self.time_zone_aware_types += [:tsrange, :tstzrange]`): each bound is a TimeWithZone in current, and an open end stays open. |
| `ZonedTimeOfDayAttr` | A time-zone-aware attribute over a database `time` column (no date): the column holds the UTC time of day, read as that time on `2000-01-01` in the current zone. |
| `ZonedTsRangeAttr` | A zone-aware `tsrange` column: the column holds UTC wall times. |
| `ZonedTsRangesAttr` | A zone-aware `tsrange[]` column. |
| `ZonedTstzRangeAttr` | A zone-aware `tstzrange` column. |
| `ZonedTstzRangesAttr` | A zone-aware `tstzrange[]` column. |
| `in_time_zone` | The same instant in another zone (`in_time_zone`). |
| `offset_hours` | The zone's UTC offset in whole hours at this instant (`utc_offset / 3600`). |
| `parse_range` | `Time.zone`-aware cast of a range assigned from strings (`"2017-09-26 07:30:59 -0700"..`): each bound is read with `TimeZone::parse`; a bound that is not a time is an open end, as in Rails. |
| `parse_time_of_day` | A time of day (`"10:00:00"`) on `2000-01-01`, read in the zone (a Rails `time` column). |
| `with_zone_sync` | `Time.use_zone` for synchronous code. |

## 600. What a column can hold

What a write stores reads back equal, and `eq` finds it. A value the database cannot give back is refused before
the statement is sent, with an error that names the column, so a write that answers `Err` stores nothing.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Offer>(&db).await?; run(&db).await }
#[model(table_name = "offers")]
pub struct Offer {
    pub id: Id<Offer>,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub weight: Option<f64>,
}
# async fn run(db: &Db) -> Result<()> {
let offer = Offer::new().set(Offer::price, "19.995".parse::<Decimal>().unwrap()).create().on(db).await?;
assert_eq!(offer.price.to_string(), "20.00");

let big = Offer::new().set(Offer::price, Decimal::from(100_000_000)).create().on(db).await;
assert!(matches!(big, Err(Error::ValueOutOfRange { column: Some(c), .. }) if c == "price"));
assert_eq!(Offer::query().count().on(db).await?, 1);
# Ok(()) }
```

| Value | SQLite | PostgreSQL |
|---|---|---|
| `Decimal` | whole numbers in the `i64` range, others up to about 15 digits; more is `Error::UnstorableValue` | every `Decimal` |
| `Decimal` in `decimal(p, s)` | rounded to `s` places with `#[column(decimal(p, s))]`, otherwise kept as written | rounded to `s` places |
| NaN in a float | `Error::NotNullViolation`, in a nullable column too | stored |
| infinity in a float | stored | stored |
| JSON nested more than 127 deep, or a NaN or infinity in a `Json<T>` | `Error::UnstorableValue` | `Error::UnstorableValue` |
| JSON number past the `i64` range | `Error::UnstorableValue` when the whole document is that number | stored |
| U+0000 in text or JSON | stored | `Error::UnstorableValue` |
| a date or timestamp of a year before 0 or after 9999 | `Error::UnstorableValue` | stored, from 4713 BC |
| leap second (`23:59:60`) | stored | `Error::UnstorableValue` |
| text longer than `limit(n)` | stored | `Error::ValueTooLong` |
| time finer than a microsecond | cut to the microsecond | cut to the microsecond |

- A SQLite decimal column holds numbers, as in Rails, so ranges, ordering and sums work. Rows stored before a value
  was refused still load, rounded as they were stored. For more digits on SQLite, store the amount as an integer in its smallest unit.
- PostgreSQL cuts blanks past the limit of a `varchar(n)` without an error, and pads a `char(n)` with blanks.
  `create()` answers the row as stored. Put `#[column(char = n)]` on a `char(n)` field.
- `#[column(decimal(p, s))]` casts on assignment, so the record has the stored value before it is saved, as in Rails.
  Without it `create()` and `update()` answer the value the database kept.
- An enum label the type does not know reads as `None` in an `Option` field, as Rails reads `nil`, and logs a
  warning with the column. In a required field it is `Error::Decode`.
- A document that is only a number, such as `1.0`, reads back as `1` from a SQLite `json` column.
