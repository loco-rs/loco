# Writing records

Creating, updating and deleting rows: single and bulk writes, upserts, counters, touch and timestamps, dirty tracking, nested attributes, autosave, transactions and soft delete.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [19. Find or create](#19-find-or-create)
- [28. Inserting without reading back](#28-inserting-without-reading-back)
- [34. Insert from a select](#34-insert-from-a-select)
- [51. Autosave: saving a record with what it owns](#51-autosave-saving-a-record-with-what-it-owns)
- [59. Dirty tracking and `create_with`](#59-dirty-tracking-and-create_with)
- [60. Nested attributes: saving what a form sends](#60-nested-attributes-saving-what-a-form-sends)
- [69. Forcing, clearing and locking a changed column](#69-forcing-clearing-and-locking-a-changed-column)
- [71. Counter updates: `update_counters`, `increment_counter`, `reset_counters`](#71-counter-updates-update_counters-increment_counter-reset_counters)
- [72. `annotate` and `create_all`](#72-annotate-and-create_all)
- [79. `to_sql`, grouped and joined `update_all`, row values](#79-to_sql-grouped-and-joined-update_all-row-values)
- [81. Persistence recipes](#81-persistence-recipes)
- [98. `excluding`, `in_order_of`, and a composite-key bulk delete](#98-excluding-in_order_of-and-a-composite-key-bulk-delete)
- [101. `new`, `build` and `first_or_initialize` on a relation, `find_or_create_by` that survives a race](#101-new-build-and-first_or_initialize-on-a-relation-find_or_create_by-that-survives-a-race)
- [103. A draft that reads back, and a hook that writes](#103-a-draft-that-reads-back-and-a-hook-that-writes)
- [115. Soft delete](#115-soft-delete)
- [119. Rows that cannot be written, values that tidy themselves, tokens, and touches that wait](#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait)
- [144. Write SQL, touches and the remaining STI rows](#144-write-sql-touches-and-the-remaining-sti-rows)
- [150. Drafts from a record and table-name settings](#150-drafts-from-a-record-and-table-name-settings)
- [178. A bulk expression update without the `updated_at` stamp](#178-a-bulk-expression-update-without-the-updated_at-stamp)
- [208. Set a column from a subquery](#208-set-a-column-from-a-subquery)
- [450. A record that is not stored yet](#450-a-record-that-is-not-stored-yet)
- [604. Assigning what a form sends: `assign`, `assign_parts`](#604-assigning-what-a-form-sends-assign-assign_parts)
- [605. Saving what changed in place, and one key of a document](#605-saving-what-changed-in-place-and-one-key-of-a-document)

## 19. Find or create

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
// SELECT, then INSERT if nothing matched, then SELECT again if a unique index
// refused the insert. Best when the row is usually there.
let (tag, created): (Tag, bool) = Tag::query()
    .find_or_create_by(Tag::name.eq("rust"), Tag::new().set(Tag::name, "rust")).on(db)
    .await?;

// INSERT, and SELECT if a unique index refused it. Best when the row is usually new.
// Inside a transaction both run the insert in a savepoint, so a refused insert
// leaves the transaction usable.
let (tag, created): (Tag, bool) = Tag::query()
    .create_or_find_by(Tag::name.eq("rust"), Tag::new().set(Tag::name, "rust")).on(db)
    .await?;
# let _ = (tag, created);
# Ok(()) }
```

Both return `(Tag, bool)`; the bool says whether the row is new.

Both need a **unique index** on the columns of the condition. With it, two callers at once get the
same row. Without it nothing refuses the second insert, and both callers create a row.

A model that also has `#[validate(uniqueness)]` can answer a caller in a race with
`Error::Validation` ("has already been taken"): the other row was committed after the first `SELECT`
and before the rule looked. Rails does the same: `find_or_create_by` returns the record unsaved with
that error, and `find_or_create_by!` raises `RecordInvalid`. Call it again to get the row, or leave
the rule off and let the index decide.

A row that is found hashes no password: `Tag::new()..` is only hashed when it is inserted.

Rails `find_or_initialize_by` is `find_or_initialize_by(condition, new).on(db)`
([section 101](#101-new-build-and-first_or_initialize-on-a-relation-find_or_create_by-that-survives-a-race)):
it answers the row, or the unsaved one to `create`.

## 28. Inserting without reading back

`create` sends `INSERT … RETURNING` and gives the stored record. When the record is
not needed there are two cheaper forms, and both return the number of rows inserted.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::sql::*;
# async fn guide_insert_many(db: &Db, shop: &Shop) -> Result<()> {
// One row, without reading it back.
let one = Item::new()
    .set(Item::shop_id, shop.id)
    .set(Item::name, "Saucer")
    .set(Item::price, 30)
    .set(Item::flags, 0)
    .insert().on(db)
    .await?;
// Many rows: one statement; a list too long for one is several, all or nothing.
let many = db
    .transaction(async |tx| {
        let rows = ["Spoon", "Fork", "Knife"].map(|name| {
            Item::new()
                .set(Item::shop_id, shop.id)
                .set(Item::name, name)
                .set(Item::price, 15)
                .set(Item::flags, 0)
        });
        Item::insert_all(rows).run().on(tx).await
    })
    .await?;
# assert_eq!((one, many), (1, 3));
# Item::filter(Item::price.le(30)).delete_all().on(db).await?;
# Ok(()) }
```

`insert` exists on a create shape exactly when `create` does: once every required
column is set. `Item::insert_all(rows)` takes any iterator of such shapes — each is
a `NewRow` — and gives an `InsertMany`:

| Method | Result |
|---|---|
| `.run().on(db)` | `u64`, the rows inserted |
| `.returning().on(db)` | `Vec<Item>`, the stored rows in input order |
| `.returning_keys().on(db)` | the keys of the rows inserted, in input order |
| `.on_conflict_ignore()` | rows that would break a unique constraint are skipped (`ON CONFLICT DO NOTHING`) instead of failing the statement; they are not counted and not returned |

Every row sets the same columns as the first one, as in Rails; another list is
`Error::Configuration` ("All objects being inserted must have the same keys"). A row starts with
the values of the model's default scope, and a type of a shared table writes its type. The columns
the rows do not set are left to the database default, and `created_at` and
`updated_at` are filled in as `create` does. Hooks do not run. The `#[validate]` rules that need no
query do (Rails runs none); `.skip_validation()` on a shape leaves them out. No rows means no
statement and `Ok(0)`.

The rows go out as `INSERT INTO … VALUES (…), (…), …`. One statement can carry
32,766 binds on SQLite and 65,535 on PostgreSQL, so a long list is split. Several statements on a `Db` run in a transaction of their
own, and inside a transaction they join it: either every row is inserted or none is.

## 34. Insert from a select

Laravel's `insertUsing` copies rows from one query into a table without bringing them into the
program (Rails has no such method). Here it is
`Model::insert_select(columns, select)`: `columns` is one column of the target model or a
tuple of up to eight, and `select` is a query projected onto one expression per column.
The statement is a single `INSERT INTO … (…) SELECT …`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "drafts")]
# pub struct Draft { pub id: Id<Draft>, pub name: String, pub qty: i32 }
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub name: String, pub qty: i32, pub created_at: Timestamp, pub updated_at: Timestamp }
# async fn guide_insert_select(db: &Db) -> Result<()> {
// Copy every draft with stock into `items`, in one statement.
let copied = Item::insert_select(
    (Item::name, Item::qty),
    Draft::filter(Draft::qty.gt(0)).select((Draft::name, Draft::qty)),
)
.run().on(db)
.await?;
# let _ = copied;
# Ok(()) }
```

The selected types must be the columns' types exactly, `Option` for a nullable column; a
select that does not fit does not compile. An expression is fine when its type fits
(`upper(Draft::name)`, `Draft::qty + 100`). The managed timestamps the columns do not
name (`created_at`, `updated_at`) are set to the clock's now, as `create` does, and a type of a shared
table (`sti(..)`) writes its own discriminator; other columns the
statement does not name keep their database defaults. `run` returns the number of rows
inserted, and a select that can return nothing sends nothing. Hooks and validations do
not run. `.on_conflict_ignore()` skips the rows that hit a unique
constraint (`ON CONFLICT DO NOTHING`), and `run` counts the ones that went in.

## 51. Autosave: saving a record with what it owns

Rails' `post.comments.build(..); post.save` has no counterpart that hides state in the
parent. Here the caller attaches what is to be saved to a `Graph`: `has_one`, `has_many` and
`belongs_to` are checked against the relation's kind. A save runs in one transaction (a pool
opens it): the `belongs_to` targets first, their key going into the record's write, then the
record, then the children with its key. Only what was attached is touched; nothing is loaded. Parents
and children are each saved in the order they were attached (Rails goes by the order in which the relations are declared). The
record a save answers holds the counts and the lock version its children moved.

A relation's `autosave` says how much of an attachment is saved: written without it, only new
records (a create shape or a nested `Graph`); `autosave`, also the changes of a stored record
(`Graph::update(..)`) and a `Destroy(record)`; `autosave = false`, nothing. `validate` /
`validate = false` decide whether the attached records' rules count (default: a `has_many`, or
any relation with `autosave`).

`graph.validate()` (and the start of `save`) checks the rules before any statement. A failure
is filed on the record: `errors.on_assoc(Captain::ship, Ship::name)` with `autosave`
(`on_assoc_at(rel, i, col)` after `.index_errors()`), `errors.on_relation(rel)` (`is invalid`), `errors.of_child(rel, i)` (what the record at place `i` itself failed on)
without it. A record queued with `Destroy` is not validated. A record you destroyed yourself and still hold is attached as
`Destroyed(record)`: it is neither validated nor saved, as Rails skips a `destroyed?` record. `.skip_validation()` is
`save(validate: false)`: the owner and what it autosaves are written without their rules, and a new record of a
relation without `autosave` keeps its own (it can skip them itself).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Captain>(&db).await?;
# loco_orm::guide::bookstore::worlds::create_table::<Ship>(&db).await?;
# loco_orm::guide::bookstore::worlds::create_table::<Bird>(&db).await?;
# run(&db).await }
#[model(table_name = "captains")]
#[has_one(ship: Ship, autosave)]
#[has_many(birds: Bird, autosave)]
pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
let hook = Graph::create(Captain::new().set(Captain::name, "Hook"))
    .has_one(Captain::ship, Ship::new().set(Ship::name, "Jolly Roger"))
    .has_many(Captain::birds, Bird::new().set(Bird::name, "Polly").set(Bird::color, "green"))
    .save().on(db)
    .await?;
# let ship = Ship::query().sole().on(db).await?;
# let polly = Bird::query().sole().on(db).await?;
Graph::of(&hook)
    .has_one(Captain::ship, Graph::update(ship.change().set(Ship::name, "Black Pearl")))
    .has_many(Captain::birds, Destroy(polly))
    .save().on(db)
    .await?;
assert_eq!(Ship::query().sole().on(db).await?.name.as_deref(), Some("Black Pearl"));
assert_eq!(Bird::query().count().on(db).await?, 0);
# Ok(()) }
```

## 59. Dirty tracking and `create_with`

A record never changes in place, so "dirty" lives on the changeset that would change it.
`record.change().set(Record::title, "x")` knows what differs from the stored row; nothing is sent until
`update`. Columns are the typed constants; a setter that gives a column the value it
already has is not a change.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Bird>(&db).await?;
# run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# let bird = Bird::new().set(Bird::name, "hen").set(Bird::legs, 2).create().on(db).await?;
let (hen, cock, grey) = (Some("hen".to_owned()), Some("cock".to_owned()), Some("grey".to_owned()));
let change = bird.clone().change().set(Bird::name, "cock").set(Bird::legs, 2);   // legs already 2
assert!(change.has_changes_to_save());
assert!(change.changed().len() == 1 && change.changed()[0].is(Bird::name));      // typed ColumnRef
assert!(change.will_save_change_to(Bird::name));
assert_eq!(change.attribute_was(Bird::name), hen);
assert_eq!(change.attribute_change(Bird::name), Some((hen.clone(), cock.clone())));
let change = change.restore(Bird::name);      // take it back: nothing left to write
assert!(!change.has_changes_to_save());

let saved = bird.change().set(Bird::name, "cock").set(Bird::color, "grey").update_saved().on(db).await?;
assert!(saved.has_saved_changes());
assert_eq!(saved.saved_change_to(Bird::color), Some((None, grey)));
assert!(saved.saved_change_from(Bird::name, "hen") && saved.saved_change_into(Bird::name, "cock"));
assert_eq!(saved.attribute_before_last_save(Bird::name), hen);
assert_eq!(saved.name, cock);                 // the record, as stored
# Ok(()) }
```

`update_saved` and a create shape's `create_saved` answer a `Saved<M>`, which dereferences
to the record. After a create the saved changes are the columns the row was given, its key
and its managed timestamps. A `Saved` also knows whether a rollback took its write back:
[The state after a rollback](connections-and-schema.md#131-dirty-tracking-remainders-raw-connections-optimizer-hints-and-like-escapes).

A model without a table, or any record you change in place, is wrapped in `Tracked` (Rails'
`ActiveModel::Dirty`). It holds the record and its original values. `tracked.change()` is the changeset that writes what
changed (Rails `post.body << "!"; post.save`): `let post = tracked.change().update().on(&db).await?`. For a model without a
table, a `save` of your own calls `changes_applied`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use loco_orm::write::tracked::Tracked;
#[model(primary_key = none)]
pub struct Signup { pub name: Option<String>, pub color: Option<String> }

# fn main() {
let mut signup = Tracked::new(Signup { name: None, color: None });
signup.name = Some("Ann".to_owned());
assert!(signup.changed());
assert_eq!(signup.changed_names(), ["name"]);
assert_eq!(signup.attribute_change(Signup::name), Some((None, Some("Ann".to_owned()))));
assert!(signup.attribute_changed_from(Signup::name, None));        // `name_changed?(from: nil, to: "Ann")`
assert!(signup.attribute_changed_into(Signup::name, "Ann"));

signup.changes_applied();
assert!(!signup.changed());
assert!(signup.attribute_previously_changed(Signup::name));

signup.name = Some("Bo".to_owned());
signup.restore(Signup::name);                 // `restore_all` takes every change back
assert_eq!(signup.name.as_deref(), Some("Ann"));
# }
```

`signup.set(Signup::name, "Ann")` assigns as a changeset does, through the column's `normalize` function.
A field written directly is a change in place: `validate()` normalizes what changed in place, once, and then runs
the model's rules; `normalize_attribute(Signup::name)` normalizes one column. A value that already went through its function
does not go through it again. `Signup::normalize_value_for(Signup::name, value)` is what an
assignment would store, without a record.

A changeset answers one column with `attribute(Product::name)`, and the whole record with its values set, nothing written,
with `unsaved()`: a method of your model reads the new values from it.

`Tracked::change()` is the changeset of everything that differs, so a stored record changed in place is saved with
`product.change().update()`; `product.change().attribute_change_key(..)` reads one key of a document that way.

`changed_attributes()` lists the original value of every changed attribute. After `changes_applied`,
`previous_changes()` lists what it applied, and `attribute_previous_change(Signup::name)` answers the
values before and after for one column.

`will_change` marks an attribute changed whatever its value, and `clear_changes` accepts the present
values and forgets the previous changes (Rails `clear_changes_information`).

A query is also where a new row starts. Its equality conditions are the row's first values,
`create_with` goes over them (a later call replaces earlier ones per column), and what
`create` is given goes over both:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Bird>(&db).await?;
# run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let green = Bird::query().filter(Bird::color.eq("green"));
let parrot = green.clone().create(Bird::new().set(Bird::name, "parrot")).on(db).await?;
assert_eq!(parrot.color.as_deref(), Some("green"));
let scope = green.create_with(Bird::new().set(Bird::color, "red"));
assert_eq!(scope.scope_for_create().get(Bird::color).as_deref(), Some("red"));
let (bird, created) = Bird::query()
    .filter(Bird::name.eq("bob"))
    .create_with(Bird::new().set(Bird::color, "teal"))
    .first_or_create(Bird::new()).on(db)                     // find bob, else create him teal
    .await?;
assert!(created && bird.color.as_deref() == Some("teal"));
# Ok(()) }
```

`record.related(Post::comments).filter(Comment::body.eq("hi")).create(..)` creates a child
with the owner's key and the condition's values.

## 60. Nested attributes: saving what a form sends

`accepts_nested_attributes_for` is a relation option plus a serde shape. Declare it where the
relation is declared, and put `params` on the target so `#[model]` writes `<Model>Params`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "ships", params)]
# #[belongs_to(captain: Captain)]
# pub struct Ship { pub id: Id<Ship>, pub name: Option<String>, pub captain_id: Option<Id<Captain>> }
#[model(table_name = "captains", params)]
#[has_many(birds: Bird, foreign_key = captain_id,
           nested(allow_destroy, limit = 10, reject_all_blank, index_errors))]
#[has_one(ship: Ship, foreign_key = captain_id, nested(update_only))]
pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }

#[model(table_name = "birds", params)]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: Option<String>,
    pub color: String,
#   pub captain_id: Option<Id<Captain>>,
}
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Ship>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

`BirdParams` is one nested record as a form or JSON body sends it: `id` (an existing record of
this owner; `""` counts as none), `_destroy` (`1`, `"1"`, `true`, `"true"` are true, as in
Rails), and one optional field per column. Unknown keys do not deserialize (Rails'
`UnknownAttributeError`). A collection arrives as a list, as Rails' `{"0": {..}, "1": {..}}` hash
(read in the order written), or as one record's attributes. Apply them to a `Graph`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "captains", params)]
# #[has_many(birds: Bird, foreign_key = captain_id, nested(allow_destroy, limit = 10, index_errors))]
# pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }
# #[model(table_name = "birds", params)]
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
    .save().on(db)                                          // one transaction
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
  `loco_orm::set_index_nested_attribute_errors(true)` at start-up is `index_errors` for every collection
  (Rails `ActiveRecord.index_nested_attribute_errors`), also for records attached without `nested`.
  Nothing is written when any of them fails, also inside your own transaction;
  `Graph::validate()` reports the owner and the new records together, an update by id is read
  at `save`.

A `has_and_belongs_to_many` takes `nested(..)` too: a new record is created and linked. When the
target has `nested` `has_many` or `has_one` relations of its own, its params carry them as `<relation>_attributes`
(`parts_attributes: [{trinkets_attributes: ..}]`). `limit_fn = path` (`fn() -> usize`) computes the limit and
`limit_of = path` (`fn(&Captain) -> usize`) reads it from the stored owner; `reject_if_of = path` is a
`fn(Option<&Captain>, &BirdParams) -> bool` that sees the owner (`None` when it is new).

## 69. Forcing, clearing and locking a changed column

`attribute_will_change!` and `clear_attribute_change` are small methods on the changeset, and
`attr_readonly` is a column option. Every `update` here goes through `change()`; nothing mutates
the record.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Pirate>(&db).await?;
# run(&db).await }
# async fn run(db: &Db) -> Result<()> {
// `pirate.catchphrase_will_change!`: the column is a change with the same value on both sides,
// and the update writes it (one statement, only that column).
let pirate = Pirate::new().set(Pirate::catchphrase, "arr").set(Pirate::ship, "Pearl").create().on(db).await?;
let forced = pirate.clone().change().will_change(Pirate::catchphrase);
assert!(forced.will_save_change_to(Pirate::catchphrase));
forced.update().on(db).await?; // UPDATE "d2_pirates" SET "catchphrase" = ? WHERE ..

// `pirate.clear_catchphrase_change`: keep "Ahoy!" readable, send nothing.
let cleared = pirate
    .clone()
    .change()
    .set(Pirate::catchphrase, "Ahoy!")
    .clear_change(Pirate::catchphrase);
assert_eq!(cleared.attribute(Pirate::catchphrase).as_deref(), Some("Ahoy!"));
assert!(!cleared.has_changes_to_save());
# Ok(()) }

// `attr_readonly :ship`: the create shape sets it; the changeset refuses it,
// so `pirate.change().set(Pirate::ship, "Revenge")` is a compile error.
#[model(table_name = "d2_pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    #[column(readonly)]
    pub ship: Option<String>,
}
```

A readonly foreign key is kept by the association writers too. `post.assoc(Post::author).set(&other)`,
`author.assoc(Author::posts).push(&post)` with a stored `post`, nested attributes and a `Graph` that would
move a stored record return `Error::ReadonlyAttribute` and write nothing. As in Rails, letting children of
a `has_many` go (`remove`, `clear`, `dependent = nullify`) still sets the key to NULL.

`Pirate::query_constraints_list()` is `None` for a model with one key column, and the columns of
`#[model(query_constraints = (..))]` or of a composite key otherwise. A class-level verb inside `scoping { }` is an
explicit query: `Topic::filter(scope).filter(Topic::id.eq(id)).first().on(db).await.required()`.

## 71. Counter updates: `update_counters`, `increment_counter`, `reset_counters`

Rails' class-level counter methods are one builder on the keys of the rows, `Model::counters(keys)`.
A delta is `col = COALESCE(col, 0) + n`, never a read-modify-write, and a
`#[lock_version]` moves with it. `updated_at` does not move unless `touch` says so.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let topic: Topic = any();
# let t: chrono::DateTime<chrono::Utc> = any();
// Topic.update_counters(id, replies_count: 2)       Topic.increment_counter(:replies_count, id)
Topic::counters([topic.id]).add(Topic::replies_count, 2).update().on(db).await?;
// Topic.decrement_counter(:replies_count, id, by: 2, touch: true)
Topic::counters([topic.id]).add(Topic::replies_count, -2).touch().update().on(db).await?;
// touch: :written_on  (updated_at too)       touch: { time: t }
Topic::counters([topic.id]).add(Topic::replies_count, 1).touch_columns(Topic::written_on).update().on(db).await?;
Topic::counters([topic.id]).add(Topic::replies_count, 1).touch_at(t).update().on(db).await?;
# Ok(()) }
```

Several keys are one `IN`; a key with no row is not an error.

**`reset_counters` takes the relation.** A `has_many` names its owner's count column with
`counter_cache = col` (Rails reads it from the child's `belongs_to`, so the column is named on both
sides here); `reset` counts the related rows through the relation (a `through` relation too) and
writes the count. One relation or a tuple of them.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "replies")]
# #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Reply { pub id: Id<Reply>, pub parent_id: Id<Topic> }
#[model(table_name = "topics")]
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
Topic::counters([id]).reset(Topic::replies).touch().update().on(db).await?;

// Topic.counter_cache_column?("replies_count")
assert!(Topic::counter_cache_columns().contains(&"replies_count"));
# Ok(()) }
```

`reset_counters(id, :undefined_count)` is a compile error (the relation is not an item of the
model); a string name or a string id is not a form here. `increment_counter`/`decrement_counter`
are `add(col, n)` with the sign of `n`. A `counter_cache` over a composite foreign key is kept too.

## 72. `annotate` and `create_all`

**`annotate` writes a SQL comment.** `Query::annotate("note")` (and the same on a projected
`Select`) adds `/* note */` after the select's own clauses and before `ORDER BY`, `LIMIT` and a lock,
as Rails does. Repeats and blank notes are dropped, `merge` appends the other query's notes, and `/*` or `*/`
inside a note are spaced apart (`/ *`, `* /`); a note that is already a comment loses its own
delimiters. A query's `update_all` and `delete_all` carry the comment at the end of the statement.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
Bird::query().filter(Bird::name.eq("x")).annotate("from the aviary").order(Bird::id).limit(2);
// SELECT .. FROM "birds" WHERE "birds"."name" = ? /* from the aviary */ ORDER BY "birds"."id" ASC LIMIT ?
```

A relation scope may annotate. The comment is written on every statement that reads the rows
the relation reaches (`related`, a preload, a `has_many through` read), and not on a `joins`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub name: String, pub color: Option<String> }
#[model(table_name = "nests")]
#[has_many(birds_with_note: Bird, foreign_key = nest_id, scope = |q| q.annotate("that sing"))]
pub struct Nest { pub id: Id<Nest>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
nest.related(Nest::birds_with_note).all().on(db).await?;
# Ok(()) }
```

**`create_all` is `create` over a list.** `relation.create([{..}, {..}])` in Rails is
`query.create_all(shapes).on(db)`: one `create` per shape, in order, each starting with the query's
equality conditions and `create_with` values (so a `related(..)` query sets the owner's key). It
answers the rows created; the first error stops the loop, rows already inserted stay.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "nests")]
# #[has_many(birds: Bird, foreign_key = nest_id)]
# pub struct Nest { pub id: Id<Nest>, pub name: String }
# #[model(table_name = "birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub name: String, pub color: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
nest.related(Nest::birds)
    .filter(Bird::color.eq("blue"))
    .create_all([Bird::new().set(Bird::name, "first"), Bird::new().set(Bird::name, "second")]).on(db)
    .await?;
# Ok(()) }
```

## 79. `to_sql`, grouped and joined `update_all`, row values

`to_sql_inline(dialect)` is Rails' `to_sql`: the SQL with each value written in place, for logs and
tests (`to_sql` keeps the placeholders). `update_all` over `group`/`having` writes the
groups' key subselect; over joins it writes Rails' `UPDATE .. FROM`, so a SET value can read a
joined table (`joined` says the query joins it). Tuples of columns compare as row values.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use loco_orm::{Dialect, sql::{count_of, joined}};
# #[model(table_name = "pets")]
# pub struct Pet { pub id: Id<Pet>, pub name: String }
# #[model(table_name = "toys")]
# #[belongs_to(pet: Pet)]
# pub struct Toy { pub id: Id<Toy>, pub name: String, pub pet_id: Id<Pet> }
# #[model(table_name = "treasures")]
# pub struct Treasure { pub id: Id<Treasure> }
# #[model(table_name = "cars")]
# pub struct Car { pub id: Id<Car> }
# #[model(table_name = "price_estimates")]
# pub struct PriceEstimate {
#     pub id: Id<PriceEstimate>,
#     #[polymorphic(Treasure, Car)]
#     pub estimate_of: Estimated,
# }
# fn main() {}
# async fn run(db: &Db, a: String, b: String, c: String, d: String, treasure: Treasure, car: Car) -> Result<()> {
let sql = Post::filter(Post::author_id.eq(Id::new(1))).to_sql_inline(Dialect::Sqlite)?;
// SELECT "posts".* FROM "posts" WHERE "posts"."author_id" = 1

// `Post.joins(:comments).group("posts.id").having("count(comments.id) >= 2").update_all(title: "ig")`
Post::query().joins(Post::comments).group(Post::id)
    .having(count_of(Comment::id).ge(2))
    .change().set(Post::title, "ig").update_all().on(db).await?;

// `Toy.joins(:pet).update_all("name = pets.name")`
Toy::query().joins(Toy::pet).all_rows()
    .change().set(Toy::name, joined::<Toy, _>(Pet::name)).update_all().on(db).await?;

// `Topic.where([:title, :author_name] => [[a, b], [c, d]])`
Topic::filter((Topic::title, Topic::author_name).in_list([(a, b), (c, d)])).all().on(db).await?;

// `PriceEstimate.where(estimate_of: [treasure, car])`
PriceEstimate::filter(PriceEstimate::estimate_of.any_of([Estimated::Treasure(treasure.id), Estimated::Car(car.id)]));
# Ok(()) }
```

## 81. Persistence recipes

Rails' `Topic.destroy(1)` is a find and a `destroy` of the record (its `dependent = delete` replies go
with it); `Topic.delete(1)` is a delete by key that touches no dependents; `where("1=0").scoping { .. }` is the
explicit query. A timestamp column that is not managed takes the instant you give it, which is Rails'
`update_columns(.., updated_at: t)`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "topics")]
# pub struct Topic {
#     pub id: Id<Topic>,
#     pub title: String,
#     #[timestamp(none)]
#     pub updated_at: Timestamp,
# }
# async fn run(db: &Db) -> Result<()> {
# let at: Timestamp = any();
let topic = Topic::find(Id::new(1)).on(db).await?;
topic.clone().destroy().on(db).await?;                                          // `Topic.destroy(1)`
Topic::filter(Topic::id.eq(Id::new(1))).delete_all().on(db).await?;    // `Topic.delete(1)`
let none = Topic::filter(Topic::id.is_null()).filter(Topic::id.eq(Id::new(1))).first().on(db).await.required(); // `where("1=0")`
let topic = topic.change().set(Topic::updated_at, at).set(Topic::title, "super_title").update().on(db).await?;
# Ok(()) }
```

## 98. `excluding`, `in_order_of`, and a composite-key bulk delete

`excluding` leaves records out (Rails `excluding` / `without`): `id != ?` for one, `id NOT IN (..)`
for several, `NOT (a = ? AND b = ?)` per record of a composite key, and nothing for no records
(`None`, an empty list). `excluding_query` takes another query and reads its keys in a subquery.
A loaded query is its rows: pass them to `excluding`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String, pub format: Option<String> }
# #[model(table_name = "orders", primary_key = (shop_id, id))]
# pub struct Order { pub shop_id: i64, pub id: i64, pub status: String }
# async fn run(db: &Db) -> Result<()> {
# let first: Book = any();
# let second: Book = any();
# let order: Order = any();
let rest = Book::query().excluding([&first, &second]).all().on(db).await?;      // id NOT IN (?, ?)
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

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?; run(&db).await }
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String, pub format: Option<String> }
# async fn run(db: &Db) -> Result<()> {
Book::query().in_order_of(Book::format, [Some("ebook"), None, Some("paperback")]);
Post::query().in_order_of(Post::id, [Id::new(3), Id::new(4), Id::new(1)]);
Post::query().in_order_of_unfiltered(Post::id, [Id::new(3)]);              // the rest follow
# Ok(()) }
```

`delete_all` over a model with a composite key and a join, a group or a limit selects the key row
value: `DELETE FROM t WHERE (a, b) IN (SELECT a, b FROM t JOIN ..)`. A grouped query
(`group(..).having(..)`) has `delete_all` too.

## 101. `new`, `build` and `first_or_initialize` on a relation, `find_or_create_by` that survives a race

`Query::build(new)` is Rails' `relation.new(attrs)`: an unsaved row that starts as `Query::create`
would start it (the values you give, over `create_with`, over the query's equality conditions). It is a
`Built<M>`: it reads what it holds (`get(Model::column)`), checks the model's `#[validate]` rules
(`validate()`, Rails `valid?`), and `create().on(db)` writes it. `build_many` is `relation.new([..])`.
`first_or_initialize(new).on(db)` and `find_or_initialize_by(condition, new).on(db)` answer an `OrNew<M>`:
`Found(row)`, or `New(built)` when nothing matched (`new_record()` is Rails `new_record?`). `find_or_initialize_by`
reads with no implicit order (Rails `find_by`), `first_or_initialize` orders by the key (Rails `first`).

`find_or_create_by` is Rails' `find_by(..) || create_or_find_by(..)` (`relation.rb`): it reads first with no implicit order, and when it inserts a
row that another transaction committed in between, the unique violation is answered by reading that
row back, not an error. It takes a unique index to have a violation, and a `uniqueness` rule that sees the
other row first is a validation error (§19). `Grouped::records()` reads a grouped query as whole records (Rails
`Post.group(:id)`: `SELECT posts.* .. GROUP BY posts.id`); on PostgreSQL the grouping must cover the key.

```rust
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
    .build_many([Bird::new().set(Bird::name, "parrot"), Bird::new().set(Bird::name, "canary")]);
assert_eq!(birds[0].get(Bird::color), Some("green".to_owned()));
// `Bird.where(color: "green").first_or_initialize` is not valid: `validates_presence_of :name`
let blank = Bird::filter(Bird::color.eq("green")).first_or_initialize(Bird::new()).on(db).await?;
assert!(blank.new_record());
blank.validate().unwrap_err();
// `Post.where(title: t).having(id: 1).group(:id)`
let rows = Post::filter(Post::title.eq(t)).having(Post::id.eq(id)).group(Post::id).records().all().on(db).await?;
# Ok(()) }
```

## 103. A draft that reads back, and a hook that writes

A create draft answers `attribute(column)` with what it holds (Rails' reader on an unsaved
record, `Topic.build(title: "x").title`); a column the draft leaves unset, or sets to NULL, is
`None`. Nothing is sent: an unsaved record is simply one the table does not hold yet.

A callback hook can write too. `after_write` runs on the executor of the write that triggered it,
which is a transaction; the typed `update` cannot prove that to the compiler, so a hook uses
`update_in_hook` (Rails' `update_attribute` inside `after_create` / `after_update`). A hook that
updates its own model is called again for that update, so guard it the way Rails guards with
`saved_change_to_title?`: write only while the stored row lacks the value.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "notes", callbacks)]
# pub struct Note { pub id: Id<Note>, pub title: String, pub tag: Option<String> }
# async fn run(db: &Db) -> Result<()> {
let draft = Note::new().set(Note::title, "first");
assert_eq!(draft.attribute(Note::title).as_deref(), Some("first"));
assert_eq!(draft.attribute(Note::tag), None);

impl Callbacks for Note {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            self.clone().change().set(Note::tag, "hooked").update_in_hook().on(db).await?;
        }
        Ok(())
    }
}
# Ok(()) }
```

A hook that must lock a row (Rails `after_save { with_lock { } }`) implements `after_write_in` instead: it receives a `Primary + Lockable` executor, so `lock` is available inside the write's own transaction.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Frog>(&db).await?; run(&db).await }
# use loco_orm::{Lockable, Primary};
# #[model(table_name = "frogs", callbacks)]
# pub struct Frog { pub id: Id<Frog>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Frog {
    async fn after_write_in<E: Primary + Lockable>(&self, _op: Op, db: &E) -> Result<()> {
        Self::query().lock().find(self.id).on(db).await?;
        Ok(())
    }
}
# Ok(()) }
```

## 115. Soft delete

A model with one `#[soft_delete] deleted_at: Option<Timestamp>` field is soft-deleted: `destroy`
and `delete` set the marker instead of removing the row, and every query leaves marked rows out. Rails has no
soft delete (people reach for `default_scope`, which leaks into every association); here it is
built in, and a default scope you write stays a separate, explicit thing.

```rust
use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "posts")]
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
# #[model(table_name = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db, post: Post, id: Id<Post>) -> Result<()> {
// in hand: `post`: Post, `id`: Id<Post>
// #[model(table_name = "posts")]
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

post.destroy().on(db).await?;                          // UPDATE posts SET deleted_at = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL
Post::find(id).on(db).await;                        // Err(NotFound): WHERE deleted_at IS NULL AND id = ?
Post::query().with_deleted().count().on(db).await?;   // no filter
Post::query().only_deleted().all().on(db).await?;     // deleted_at IS NOT NULL
let back = Post::query().only_deleted().sole().on(db).await?.restore().on(db).await?;   // deleted_at = NULL, updated_at = now
back.force_destroy().on(db).await?;                    // DELETE FROM posts WHERE id = ?
Post::filter(Post::author_id.eq(Id::new(1))).delete_all().on(db).await?;        // one UPDATE of the rows still live
Post::filter(Post::author_id.eq(Id::new(1))).force_delete_all().on(db).await?;  // DELETE of the rows still live
# Ok(()) }
```

**Where the filter applies.** On every read and bulk write of the model: `find`, `query`, `count`
and the aggregates, `exists`/`any`/`none`, `update_all`, `delete_all`, a `joins` (the filter is in
the join's `ON`), a preload and an association load (`related`, `eager_load`, `dependent`). It is
built where a default scope is: `Query::new`, `Query::raw` and the link a relation reads. So it
is not repeated at call sites, and a relation to a soft-deleted model never reads marked rows.
`eager_load(Author::posts.with_deleted())` and `.only_deleted()` change the join's `ON` the same
way, and `join_on::<N>` / `join_as` add the filter to the `ON` you write. On a `through` relation
`with_deleted()` lifts every soft link of the chain, `only_deleted()` flips the target link.
`eager_load` reads one join, so a `filter`, `order` or `available` on its relation
(`eager_load(Author::posts.filter(..))`) is `Error::Configuration` ("`eager_load` reads the
join .."); use `includes(..)` for those.
`with_deleted()` removes exactly the soft-delete term (a condition of your own on `deleted_at`
stays), and `only_deleted()` removes it and asks for `deleted_at IS NOT NULL`. On a relation,
`Author::posts.with_deleted()` loads marked rows in a `.includes(..)`; `related(..).with_deleted()`
reads them from a record.

**What does not change.**
- `Model::unscoped()` and `unscope(..)` lift a `default_scope`, **not** the soft-delete filter
  (as a single-table-inheritance `type` condition survives them): the only way to read
  marked rows is to say so with `with_deleted()` or `only_deleted()`. A model with
  `default_scope = mine` and `#[soft_delete]` reads `owner = 'me' AND deleted_at IS NULL`;
  `unscoped().with_deleted()` reads everything.
- A reload is by key: `record.reload().on(db)` finds the row whatever its marker.
- The unfiltered-write guard still holds: `Post::query().delete_all().on(db)` is
  `Error::UnfilteredWrite` even though the soft term is on the query; `.all_rows()` says it is meant.

**Writes.** `destroy` sets `deleted_at` and `updated_at` to the connection's clock
(`ConnectOptions::clock`, the one `created_at` uses) in one `UPDATE`, checked against `#[lock_version]` and
bumping it. A row already marked is not stamped again (a second `destroy` is `NotFound`/`Stale`,
as destroying a deleted row is). `record.delete()` is the same `UPDATE` without callbacks, `dependent`, counters or
the lock check, as Rails' `delete` is, and `Ok` for a row already marked. `delete_all` does it in bulk, and `restore` is an update
that clears the marker and sets `updated_at`: its update hooks run, no validation does.
`restore` moves a `counter_cache` back up by one, as `destroy` moved it down. `force_destroy` and
`force_delete_all` really delete; `force_delete_all` keeps the query's own filter, so a marked
row is outside it unless the query says `with_deleted()`.
`restore`, `force_destroy`, `force_delete_all` and `delete_all` need the primary: they do not
compile on a `Replica`. `restore` and `with_deleted` exist only on a model with `#[soft_delete]`.

**Callbacks and `dependent`.** A soft `destroy` runs the destroy callbacks (`before_destroy`,
`after_destroy`, commit hooks) like a plain one. Its row is still there, so of the `dependent` options only these act: a
child that is itself soft-deleted is marked too (`dependent = delete` runs the child's `destroy`,
`dependent = delete_all` is one `UPDATE`), and the `restrict` options refuse when there is a live child. Children
of a model that is not soft are left as they are, and `nullify` does nothing.
`force_destroy`, and the `destroy` of a model that is not soft, take the
children with them for real (marked ones included), so a foreign key never points at a missing
parent. `restore` does not restore the children: they were soft-deleted by their own marker, and
restoring them is a decision for the caller.

**Two things a soft delete does not do.** A `has_and_belongs_to_many` join row stays (a soft delete is
an `UPDATE`, as it would be in Rails, so `restore` hands the record its labels back; `force_destroy` removes
them), and the bulk `Query::delete_all` is one `UPDATE` that moves no `counter_cache`, as Rails'
`delete_all` does not: after it, `Project::counters([id]).reset(Project::issues).update().on(db)` recounts, or
delete the rows one by one when the counter must follow (`record.destroy().on(db)` moves it).

**Unique keys that ignore deleted rows** are partial indexes ([migrations, section 3.6](migrations.md#36-indexes-checks-and-foreign-keys)), which the migration DSL
builds with `where_`: a deleted post's title can be used again, a live one's cannot. `#[validate(uniqueness)]`
looks at deleted rows too, as Rails' does without a default scope. Narrow it the same way with
`uniqueness(conditions = live)`, where `fn live(_: &Draft<Post>) -> Cond<Post> { Post::deleted_at.is_null() }`.

```rust
# fn run(s: &mut loco_orm::migrate::Schema) {
s.add_index("posts", ["title"]).unique().where_("deleted_at IS NULL");
// CREATE UNIQUE INDEX index_posts_on_title ON posts (title) WHERE deleted_at IS NULL
# }
```

## 119. Rows that cannot be written, values that tidy themselves, tokens, and touches that wait

Five Rails record features that a record-as-value model can state in types.

**`readonly` is a row type.** `Query::readonly()` hands back `Readonly<M>` rows. A `Readonly` row can
be read (`attribute(col)`, `Serialize`, `Debug`) and has no `change`, `delete`, `touch` or
association writer, so Rails' `ReadOnlyRecord` is a compile error. `.writable()` is `readonly(false)`;
a `clone` stays readonly, as Rails' `dup` does, and `into_writable()` is the one explicit way out.

<!-- no_run: needs rows or schema the fence does not set up (a seeded table, a unique index or other models) -->
```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let rows = Widget::query().order(Widget::id).readonly().all().on(db).await?;   // Vec<Readonly<Widget>>
let code = rows[0].attribute(Widget::code);                                    // Option<String>
// rows[0].change();         // error: no method `change` on `Readonly<Widget>`
let plain = Widget::query().readonly().writable().first().on(db).await?;           // readonly(false)
# Ok(()) }
```

**`normalizes` is `#[column(normalize = f)]`.** `f` runs on every value a create shape or a changeset
writes to the column (a nullable column's `f` may return `None`); `Model::normalize_<field>(v)` is the
value a finder compares with. `attribute(..)` and `changes()` of a create shape or a changeset answer the
normalized value. A row read from the database is not normalized; every write through the model
is (`create`, a changeset's `update` and `update_all`, `insert_all`, as Rails' `insert_all` and `update_all` go through the type).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Widget>(&db).await?; run(&db).await }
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
# #[model(table_name = "rr_widgets")]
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

Widget::new().set(Widget::name, "fly HIGH").set(Widget::code, "  ab1 ").create().on(db).await?;   // "Fly High", "AB1"
Widget::query().filter(Widget::code.eq(Widget::normalize_code(" ab1"))).sole().on(db).await?;
# Ok(()) }
```

A normalizer of a nullable column returns an `Option` (`None` stores NULL). Rails' `apply_to_nil: true` is
`#[column(normalize = f, apply_to_nil)]` on an `Option` column, with `f: fn(Option<T>) -> Option<T>`: an explicit
`.set(Model::nick, None::<String>)`, on a create shape or a changeset, goes through `f`; a column the create shape never
sets stays NULL, and `Model::normalize_nick(None::<String>)` is `normalize_value_for(:nick, nil)`. `normalizes`
over an `Option<Encrypted<S>>` column takes `fn(Encrypted<S>) -> Option<Encrypted<S>>` and runs before the value
is sealed.

**`has_secure_token` is `#[column(secure_token)]`.** A `String` column gets a random base58 token on
create unless the caller set one; `secure_token(length = 36)` sets the length (under 24 does not
compile), `secure_token(initialize)` puts it in `Model::new()` already, and a save then makes no other, even when a blank one was `set` since (as after `user.token = ""` in Rails; Rails' `new(token: "")` makes one). `record.regenerate(Widget::token).on(db)`
replaces it.

```rust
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
# #[model(table_name = "rr_widgets")]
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
let again = widget.regenerate(Widget::token).on(db).await?;
# Ok(()) }
```

**`touch(time:)` and `touch_later`.** `touch_at(time).on(db)` and `touch_columns_at(cols, time).on(db)` stamp
`time`. `touch_later().on(db)` inside a transaction queues the `UPDATE`: it goes out once, just before the commit (a savepoint release sends nothing), and a rollback of the savepoint drops it; rows read meanwhile still hold the
old stamps, the row it returns holds the new ones. `belongs_to(.., touch = happy_at)` also stamps the
parent's `happy_at`. `touch_columns` refuses a `#[column(readonly)]` column at compile time.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db, touched: Topic, then: Timestamp) -> Result<()> {
let tx = db.begin().await?;
touched.touch_later().on(&tx).await?;                    // no statement yet
assert_eq!(touched.reload().on(&tx).await?.updated_at, then);
tx.commit().await?;                                  // the one UPDATE
# Ok(()) }
```

**Guards, not blocks.** `Model.no_touching { .. }` and `Model.suppress { .. }` are executors you hold:
`let quiet = db.no_touching::<Widget>();` then `widget.touch().on(&quiet)` leaves the stamps alone, and
`db.suppress::<Widget>()` makes a `create`/`update` through it answer `Error::Suppressed`. Code that
holds another executor is not affected, and there is no thread state to restore.

**`#[transient]` and `readonly` relations.** `#[transient] #[validate(length(minimum = 1))] nickname: String`
is a field with no column: the create shape and changeset set it, the rules read it, nothing stores it. The record a
create or an update returns keeps the value, as in Rails, so `valid()` and a later change still see it; a record read
from the database holds the field's default.
`#[has_many(frozen_toys: Toy, foreign_key = pet_id, readonly)]` (Rails `-> { readonly }`) loads
`Readonly<Toy>` rows. `#[column(normalize = f)]` columns normalize in `eq`, `ne`, `in_list`, `update_all`
and `insert_all` as well. A virtual `attribute :x, :decimal` with precision and scale is
`#[transient(decimal(precision = p, scale = s))]`, and a hook that writes is
[section 103](#103-a-draft-that-reads-back-and-a-hook-that-writes).

## 144. Write SQL, touches and the remaining STI rows

**`remove_column` and indexes.** On PostgreSQL `remove_column` drops every index that contains the column. On SQLite, as in Rails, an index over several columns stays on those that are left, under its old name, and a unique one stays unique: the migration fails when two rows differ only in the removed column. Remove the index first to have one schema on both. Rolling back `remove_column_with` brings the column back, and not the indexes that held it: add them again in the migration's `down`.

**Long `IN` lists.** A statement that would bind more variables than the driver accepts (SQLite 32766, PostgreSQL 65535; this is the driver's limit, not Rails' `bind_params_length`) is written again with the values of its `IN` lists as typed literals, and with every value as one if that is still too many. The count is the whole statement's: two lists, or a list plus other binds, switch it together. `Num::filter(Num::id.in_list(ids))` and `not_in_list` work for any length and every value type; `find_many` of composite keys sends several statements. A list of more than 2000 rows or composite keys is `(a, b) IN (VALUES ..)`, which the database plans quickly.

**Unbounded decimals.** `t.decimal_unbounded("value_of_e")` declares `numeric` (PostgreSQL) / `decimal` (SQLite) with no precision and scale, and a model declares the column as `Option<Decimal>`.

**Queued parent touches.** In a transaction (a `Db::transaction` closure, a `transaction` block or a `begin_savepoint` guard) the `UPDATE` of a `belongs_to(touch)` parent is queued (Rails `touch_later`): several writes that touch one parent send one `UPDATE` before the outer commit, for a parent with no callbacks. A test harness's fixture transaction sends it with the write. Touches that name different columns are one `UPDATE` with their union and the latest stamp, and a parent deleted in the transaction is not touched. Inside the block the parent still reads its old stamp (`invoice.reload().on(&block)`), and the `UPDATE` goes out when the block commits; a parent with callbacks or `touch` parents of its own is touched at once, and only the first touch of a transaction moves its lock version.

**Counter and touch in one `UPDATE`.** `belongs_to(topic, counter_cache = replies_count, touch)` (and `#[polymorphic(.., counter_cache = c, touch = col)]`) keeps the count, the stamps and the lock in one statement: `UPDATE cars SET wheels_count = COALESCE(wheels_count, 0) + 1, lock_version = COALESCE(lock_version, 0) + 1, updated_at = ?, wheels_owned_at = ? WHERE id = ?`. A wheel update that does not move its car (`size = 42`) touches alone, as before; moving the reference counts and stamps both cars, one `UPDATE` each.

## 150. Drafts from a record and table-name settings

`Model::new_from(&record)` is Rails' `dup`: a create shape with the record's values but for the key, the managed timestamps
and the lock version, ready to change and create. The create shape is `Clone`, as a new Rails record is. A column equal to its
`#[column(initial = f)]` value is not a change, so `will_save_change_to` answers as Rails does for a column
default.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "developers")]
# pub struct Developer { pub id: Id<Developer>, pub name: String }
# fn main() {}
# async fn run(db: &Db, developer: Developer) -> Result<()> {
let copy = Developer::new_from(&developer).set(Developer::name, "Bjorn");
let saved = copy.create().on(db).await?;
# Ok(()) }
```

Rails' `table_name_prefix`, `table_name_suffix` and `pluralize_table_names = false` are written on the model:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_prefix = "test_", table_suffix = "_x")]   // test_categories_x
pub struct Category { pub id: Id<Category> }
#[model(singular)]                                      // category
pub struct Category2 { pub id: Id<Category2> }
# fn main() {}
```

There is no run-time setter and a subclass does not inherit a prefix; an explicit `table_name = ".."` wins.

`cast::<T>(e)` (`use loco_orm::sql::cast`) is `CAST(e AS T)`: `cast::<i64, _>(Client::account_id)` joins a 32-bit foreign key to a 64-bit key.

`AsText<Json<T>>` (or `AsText<Serialized<T>>`) is a document in a `text` column, Rails' `serialize :content` over `text`: it binds as the JSON text, so `Topic::content.eq(AsText(Json(doc)))` and `in_list` compare text with text on PostgreSQL (a bare `Json<T>` binds `jsonb`, and `text = jsonb` does not exist).

`loco_orm::after_all_commit(&[&outer, &inner], f)` is Rails' `ActiveRecord.after_all_transactions_commit`: the blocks (a `Transaction` or `Savepoint`, of any `Db`) are named because there is no ambient connection to ask; `f` runs once every one has committed, is dropped if any rolls back, and runs at once for an empty list. A transaction PostgreSQL has ended (a deadlock, a serialization failure) is not waited for.

A hook that writes other rows (`before_save { Book.create; throw :abort }`) is `Callbacks::before_save_in`; it gets an executor that can write, and an `Err` stops the save. On a pool the rows the hook wrote go back with it. Inside a transaction of yours they stay until you roll it back, as in Rails, unless it was begun with `joinable(false)`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub title: Option<String> }
# #[model(table_name = "shelves", callbacks)]
# pub struct Shelf { pub id: Id<Shelf>, pub name: Option<String> }
# impl Callbacks for Shelf {
async fn before_save_in<E: loco_orm::Primary>(_d: &mut Draft<'_, Self>, op: Op, db: &E) -> Result<()> {
    Book::new().create().on(db).await?;
    Err(Error::aborted::<Self>(op))
}
# }
# fn main() {}
```

A commit callback that saves is `before_commit_in(&self, op, tx)` (inside the committing transaction, so its write commits or rolls back with it) or `after_commit_in(&self, op, db)` (on the pool, after the COMMIT). The write an `after_commit_in` makes runs its own `after_commit_in`: guard on `op`, as Rails guards with `on:`.

A hook gets `&self`, so what it writes to its own row goes to the database, not into `self`. The write that called it returns the record with those columns (`update`, `update_columns` and `touch` of the row in `after_write`, `after_write_in`, and, when the write opened its own transaction, `before_commit_in` and `after_commit_in`), as Rails' callbacks change the record in hand. In a transaction of your own the commit comes after the call returned: `reload` the record there.

`chain.before_destroy_by(|row, by_association| ..)` registers a `before_destroy` hook that is told whether the row is being destroyed by its owner's `dependent: :destroy` (a cascade, or a has_one/has_many replace or clear) rather than directly. The hook is a plain `fn` without a record, so the answer is an argument, not ambient state.

A `has_one` with `touch` stamps the owned row at the end of the save, so a child the same graph save inserts is touched too: the owner is inserted, then the child, then the child's `updated_at` is written.

A time in the record dump is `2006-08-01T00:00:00` (a `NaiveDateTime`) or RFC 3339 at full precision (a `Timestamp`), not Rails' `to_json` shape `2006-08-01T00:00:00.000Z`. Changing the dump would change every response, so Rails' shape is opt-in per field: `#[serde(serialize_with = "loco_orm::rails_time::serialize_opt")]` (`serialize` for a non-`Option` field) writes RFC 3339 with milliseconds and a `Z`, a naive time taken as UTC.

`#[model(ignored_columns = ["first_name", "last_name"])]` records the columns the table has and the struct leaves out (Rails `ignored_columns`); `Model::IGNORED_COLUMN_NAMES` reflects them, and a read lists its columns in `to_sql_inline` instead of `"table".*`. `Query::from_table("developers")` (Rails `Developer.from("developers")`) reads `FROM "developers" AS "<model table>"`, so the columns and conditions still name the model's table.

A statement event names its transaction: `StatementEvent::transaction()` is `None` for a statement outside a block and, inside one, the `id` of the `TransactionEvent::Started` the block reported (Rails `payload[:transaction]`). Register `Db::on_transaction` before the block begins; without it the id is not tracked and stays `None`.

## 178. A bulk expression update without the `updated_at` stamp

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
// User.where(id: 1).update_all("sign_in_count = sign_in_count + 1")  (no updated_at, like update_columns)
User::filter(User::id.eq(Id::new(1)))
    .change()
    .set(User::sign_in_count, User::sign_in_count + 1)
    .update_all().on(db)
    .await?;
# Ok(()) }
```

`update_all` is a bare `UPDATE` (Rails `relation.rb:602`), so it does not stamp `updated_at`; setters take
expressions, so a counter bump needs no raw SQL. Add `.touch()` to the chain to move every `#[timestamp(updated)]`
column as well.

## 208. Set a column from a subquery

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Visit>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; run(&db).await }
# #[model(table_name = "visits")]
# pub struct Visit {
#     pub id: Id<Visit>,
#     pub started_at: Timestamp,
#     pub ended_at: Option<Timestamp>,
#     pub duration_s: Option<i64>,
# }
# #[model(table_name = "visit_events")]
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
    .set(Visit::ended_at, last_event())
    .set(Visit::duration_s, seconds_between(last_event(), Visit::started_at))
    .update_all().on(db)
    .await?;
# Ok(()) }
```

`Query::correlate::<Outer>()` opens a subquery that may read the outer table; `.scalar(expr)` closes it as one value,
`(SELECT expr FROM child WHERE ..)`, of the expression's type and always nullable (NULL when no row matches). Call
`correlate` before `filter`, since the filter is what reads the outer table. `seconds_between(later, earlier)` is whole
seconds: `CAST(ROUND((julianday(later) - julianday(earlier)) * 86400000.0) / 1000 AS INTEGER)` on SQLite (to the
millisecond, then truncating toward zero) and `CAST(FLOOR(EXTRACT(EPOCH FROM later - earlier)) AS BIGINT)` on PostgreSQL. NULL when either side is NULL.

## 450. A record that is not stored yet

A new owner has no key, so a read through it reaches nothing. Build the shape and read the relation: with
no key set the read is empty and sends no statement; with the key set (`Subscriber::new().set(Subscriber::nick, "x")`)
it is the one statement Rails sends. What the owner collects before its save is a `Graph::create(..)`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "firms")]
# #[has_many(clients_of_firm: Client, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm>, pub name: Option<String> }
# #[model(table_name = "clients")]
# #[belongs_to(firm: Firm)]
# pub struct Client { pub id: Id<Client>, pub firm_id: Option<Id<Firm>>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let client: Client = any();
let graph = Graph::create(Firm::new()).has_many(Firm::clients_of_firm, Client::new().set(Client::name, "New"));
graph.includes(Firm::clients_of_firm, &client); // checked in memory, no statement
# Ok(()) }
```

Finding through a loaded owner keeps the back-reference: `human.related(Human::interests)
.with_owner(Interest::human, &human).find(id).on(&db)` returns a child whose `human()` is the owner with no
read. A `through` whose source key is the join model's own `id` (`foreign_key = id, primary_key =
category_id`) reads like any other `through`.

## 604. Assigning what a form sends: `assign`, `assign_parts`

`set` takes a value of the column's type. `assign` takes any value and casts it as Rails does when a parameter is assigned:
`"12"` is 12 in an integer column, `"0"` is `false` in a boolean one, and an enum takes its label or its stored value (blank is
nil). It is there on `Model::new()` and on `record.change()`.

```rust
# use loco_orm::{prelude::*, ComposedParts, NewRow};
#[db_enum(int)]
pub enum Status { Proposed = 0, Published = 2 }

#[model(table_name = "form_books")]
pub struct Book {
    pub id: Id<Book>,
    pub pages: Option<i32>,
    pub status: Option<Status>,
    pub printed_on: Option<Date>,
}

# fn main() -> Result<()> {
let form = [("printed_on(1i)", "2004"), ("printed_on(2i)", "6"), ("printed_on(3i)", "24")];
let book = Book::new()
    .assign(Book::pages, "240 pages")?
    .assign(Book::status, "published")?
    .assign_parts(Book::printed_on, form)?;
assert_eq!(book.attribute(Book::pages), Some(240));
assert_eq!(book.before_type_cast(Book::pages), "240 pages".into()); // what the form sent
assert_eq!(book.attribute(Book::printed_on).unwrap().to_string(), "2004-06-24");
assert!(!book.came_from_user(Book::printed_on)); // no one typed this value

assert!(Book::new().assign(Book::status, "gone").is_err()); // Rails: ArgumentError
let book = Book::new().assign_validated(Book::status, "gone")?; // `enum .., validate: true`
assert_eq!(book.validate().unwrap_err().full_messages(), ["Status is not included in the list"]);
# Ok(()) }
```

- A column type that `assign` takes implements `CastInput`; `Status::cast_input("published".into())` is the cast alone. An enum has it, and
  so has every `Attr<..>` with its type's own `cast`.
- `assign_parts` reads the pairs of its column and leaves the others, so the whole form can be given. All parts blank is NULL, and parts that
  make no value are `Error::MultiparameterAssignment`. A `Zoned` column reads them in the current zone, any other in UTC (`AssembledInput`).
- `assign_composed_parts::<Address, _, _>(form)` does it for a value object, from `("address(1)", ..)`, `("address(2)", ..)`. The value object
  says how many parts it takes and what they make (`ComposedParts`).

## 605. Saving what changed in place, and one key of a document

A document column is often changed in place (Rails `user.settings[:color] = "red"`). `Tracked` compares the record with what it was, and
`tracked.change()` is a changeset of everything that differs:

```rust
# use loco_orm::{prelude::*, Key, NewRow};
# use loco_orm::write::{dirty::Writes, tracked::Tracked};
# #[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
# pub struct Settings { pub color: Option<String>, pub size: Option<i64> }
# #[model(table_name = "key_users")]
# pub struct User { pub id: Id<User>, pub settings: Option<Json<Settings>> }
impl User {
    pub const COLOR: Key<Self, Settings, Option<String>, Writes> =
        Key::new(Self::settings, |s: &Settings| s.color.clone()).writes(|s, color| s.color = color);
}

# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?; let db = &db;
let user = User::new().set(User::COLOR, Some("red".to_owned())).create().on(db).await?;

let mut user = Tracked::new(user);
user.settings.as_mut().unwrap().0.size = Some(4);
assert!(!user.attribute_changed_key(User::COLOR));
let user = user.change().update().on(db).await?;

let user = user.change().set(User::COLOR, Some("blue".to_owned())).update().on(db).await?; // `size` stays
assert_eq!(user.settings.unwrap().0.size, Some(4));

let mut draft = User::new().unsaved(db).await?;
draft.change_in_place(User::settings, |settings| settings.0.size = Some(1));
draft.into_build().create().on(db).await?;
# Ok(()) }
```

- `Key::writes` makes a key one that `set` takes: the other keys of the document stay as they are. A NULL document starts from
  `Default`. Without `writes` a key is read only, and `set` of it does not compile.
- `Tracked` answers `attribute_changed_key`, `attribute_change_key`, `attribute_was_key` and, after `changes_applied`,
  `attribute_previous_change_key`.
- A record that is not stored yet is an `Unsaved`: change it with `set` and `change_in_place`, and save it with `into_build().create()`.

## 529. update_attribute, toggle!, increment!

`save(validate: false)` and `update_attribute` are `.skip_validation()` on the changeset: callbacks still run and every pending change is written. `toggle!` is `record.toggle_now(col).on(db)`: that with the flag flipped. `increment!` / `decrement!` are `record.increment_now(col, n).on(db)` and `decrement_now`, which answer the stored row; `counters([id]).add(col, n)` is the same statement for keys, where `updated_at` moves only with `.touch()` or `.touch_columns(..)`. Neither runs callbacks. `toggle`, `increment` and `decrement` without `_now` give the changeset. Saving a changeset with no change sends no statement.

## 537. `normalizes` with `apply_to_nil`

`#[column(normalize = f, apply_to_nil)]` is Rails' `normalizes :nickname, with: f, apply_to_nil: true`. `f` takes and returns an
`Option` (`fn(Option<String>) -> Option<String>`), so it also runs when the value assigned is NULL: `.set(User::nickname, None::<String>)` stores
what `f(None)` returns (`"anon"`), and `User::normalize_nickname(None::<String>)` is Rails' `normalize_value_for(:nickname, nil)`.
Like Rails, only an assigned value is normalized: a column the create shape never sets stays NULL, and a finder asked for `is_null()` looks
for NULL. Without `apply_to_nil` a nil is never passed to `f`. A normalizer on an encrypted column takes and returns the column's type
(`fn(Encrypted<Ssn>) -> Option<Encrypted<Ssn>>`) and the deterministic lookup compares normalized values.

## 547. `create_or_find_by` and a failed validation

Rails' `create_or_find_by` is `transaction(requires_new: true) { create(attributes) } rescue RecordNotUnique { find_by!(attributes) }`.
Only the database's unique violation reads the row back. A model whose `#[validate(uniqueness)]` already says `taken` never reaches the INSERT:
Rails' `create` returns the invalid record (`create_or_find_by!` raises `RecordInvalid`), and Loco returns the validation error, the
same one `create` returns, with no row read back. `find_or_create_by` reads first, so it finds the existing row before any validation.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "users")]
# pub struct User { pub id: Id<User>, pub email: Option<String>, pub name: Option<String> }
# #[model(table_name = "tags")]
# pub struct Tag { pub id: Id<Tag>, #[validate(uniqueness)] pub name: String }
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?;
# loco_orm::guide::bookstore::worlds::create_table::<Tag>(&db).await?;
# raw::execute("CREATE UNIQUE INDEX i_users ON users (email)").run().on(&db).await?;
# raw::execute("CREATE UNIQUE INDEX i_tags ON tags (name)").run().on(&db).await?;
# raw::execute("INSERT INTO users (email, name) VALUES ('a@x.io', 'Ann')").run().on(&db).await?;
# raw::execute("INSERT INTO tags (name) VALUES ('rust')").run().on(&db).await?;
# run(&db).await }
# async fn run(db: &Db) -> Result<()> {
// Tag has `#[validate(uniqueness)]` on `name`, and the table has a unique index on it.
let refused = Tag::query().create_or_find_by(Tag::name.eq("rust"), Tag::new()).on(db).await;
assert!(refused.unwrap_err().validation().is_some());      // Rails: an invalid, unsaved Tag
// A model with only the index: the INSERT fails and the row is read back.
let (user, created) = User::query().create_or_find_by(User::email.eq("a@x.io"), User::new().set(User::name, "Dup")).on(db).await?;
assert!(!created && user.name.as_deref() == Some("Ann"));
# Ok(()) }
```

`Select::exactly_one` is Rails' `select(..).one?` (counts at most two rows), next to `many` and `is_empty`. A column that has a database
default shows that default on an unsaved row in Rails (`User.new.logins` is 0); Loco does not read the schema, so the model says it with
`#[column(default, initial = zero)]`.

## 565. A partial unique index as the upsert target, and a given `created_at`

`upsert_all(..).on_conflict(Item::sku).target_where_sql("active")` is Rails' `upsert_all(rows, unique_by: :index_items_on_sku_active)` over a partial unique index: the SQL text is the index's own predicate (`WHERE active`), which SQLite and PostgreSQL have to find again in the statement. A typed `target_where(cond)` binds its values and only matches an index whose predicate has none. `update_all_columns()` updates the columns the rows give, as Rails' `updatable_columns = keys - readonly - unique_by`: a `created_at` you give (usually with `record_timestamps(false)`) is updated on a conflict; the `created_at` Loco stamps itself is not.

## 557. `clear_changes()`: Rails' `clear_changes_information`

`change.clear_changes()` keeps every value the changeset holds as the one in memory and drops every pending write: `changes()` and `changed()`
are empty, `attribute(col)` still reads what was assigned, and the update writes nothing (`saved_changes()` is empty). `clear_change(col)` does it for
one column (Rails `clear_attribute_changes([:title])`); `will_change(col)` is the other direction (`title_will_change!`: the column is a change with the same value
and the update writes it); `restore(col)` and `restore_all()` drop the assigned values (`restore_attributes`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?;
# run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# let note = Note::new().set(Note::title, "stored").set(Note::archived, false).set(Note::score, 1).create().on(db).await?;
let c = note.change().set(Note::title, "memory").set(Note::score, 99).clear_changes();
assert!(!c.has_changes_to_save());
assert_eq!(c.attribute(Note::score), Some(99));
let saved = c.update_saved().on(db).await?;   // no UPDATE
assert!(!saved.has_saved_changes());
# Ok(()) }
```

Values that Rails mutates in place (`title << "!"`, `meta["c"] = 3`, `list << "z"`) are new values here: a JSON value is a change when it differs from the stored
document (key order and whitespace are not), a string that is built back to the stored text is no change.

## 562. Nested transactions and failing callbacks

A `requires_new` block (`tx.transaction(..)`) is a savepoint, as deep as you nest it: the innermost failing rolls back only itself, the blocks around it commit, and each rolled-back record runs `after_rollback` once. A block that returns `Err(Error::RolledBack)` is Rails' `raise ActiveRecord::Rollback`: the savepoint rolls back and the caller drops the error with `.ok()` (Rails' nil). An `after_rollback` that raises (`try_after_rollback`) stops the callbacks of the records after it, and its error is the error of the transaction (Rails `rollback_records`); an `after_commit` that raises leaves the transaction committed and is the error of the write. On SQLite an isolation level other than `read_uncommitted` is `TransactionIsolation` ("SQLite3 only supports the `read_uncommitted` transaction isolation level"), and `read_uncommitted` without shared cache says "You need to enable the shared-cache mode in SQLite mode .."; inside a transaction any level is refused. `Db::flush_idle(0)` is `disconnect!`: the next transaction reconnects.

## 599. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Write builders and tracking**

| Name | What it is |
|---|---|
| `AttributeHandler` | What an attribute method answers: the attribute's name and the call's arguments. |
| `AttributeMethods` | Attribute methods called by name (Rails `attribute_method_prefix`, `attribute_method_suffix`, `attribute_method_affix`, `respond_to?`, `public_send`). |
| `AttributeMethodMatch` | An attribute method name taken apart: the attribute and the method that answers for every attribute. |
| `ChangeRow` | The `PostChanges` struct `#[model]` generates: the columns an update sets, for `Record::update`. |
| `ChangeSet` | A model's changeset type: a `Changes` that carries the column setters. |
| `ChangeSetMany` | The changeset of every row a query matches (`PostChangeset<ManyRows>`). |
| `ChangeSetOne` | The changeset of one stored record (`PostChangeset<OneRow>`). |
| `JoinHooks` | Hooks of a join model that has no primary key (`#[model(primary_key = none, join_hooks)]`), whose rows an association removes by their column values. |
| `LoadedTarget` | What `Graph::load_target` answers: the stored rows, then the records built and not saved. |
| `NewRecord` | A finished create shape — every required column set — as one row of InsertMany. |
| `ScopedMany` | A `has_many` proxy narrowed by a scope (`post.comments.where(..)`). |
| `Shared` | One new record that two paths of a graph reach: it is written once, by whichever path saves first. |
| `Sibling` | A record another attachment of the same graph saves first; made with `Graph::saved_into`. |
| `TargetMember` | A member of a collection's target: a stored row, or a new record built into it. |
| `Tracked` | A record and the values it had when it was wrapped. |
| `affix` | `attribute_method_affix prefix:, suffix:`. |
| `after_find_with` | `after_find` of a row loaded through `inverse`'s owner (Rails sets the inverse instance before `after_find` runs, so the callback may read it): `callback` gets the row and its owner. |
| `after_initialize_with` | `after_initialize` of a row loaded through `inverse`'s owner; see after_find_with. |
| `around_destroy_or_skip` | `around_destroy` that may not yield (Yield::Skip): the row stays and the destroy is `NotDestroyed`. |
| `assigned_link` | The foreign-key columns a `belongs_to` attachment sets on the owner, readable before any save. |
| `assigned_morph` | The type and key columns a polymorphic `belongs_to` attachment sets on the owner, readable before any save. |
| `association_changed_on` | `association_changed` as a call that reports a deprecated association to `db`. |
| `association_previously_changed_on` | association_previously_changed as Rails' method call: a deprecated association reports `tire_previously_changed?` to `db`. |
| `attribute_binds` | Every column's value as the builder holds it, in column order (Rails `attributes_for_database` of an unsaved record). |
| `attribute_changed` | Rails `title_changed?` for the column `C`. |
| `build_through` | A create shape for a target of a `through` over one singular link (Rails `organization.posts.build`). |
| `contains_built` | Rails `include?` of a record added with `build`. |
| `habtm_loaded` | Attach a record that is already one of the owner's `has_and_belongs_to_many` targets: it is saved when it changed and is not linked again. |
| `ids_with_built` | Rails `ids_reader` of a collection with new records: a stored child's key, and `None` for each new record. |
| `inverse_loaded` | Whether the records attached under a `has_one` / `has_many` have their parent set in memory. |
| `inverse_size` | How many records the inverse collection of the parent attached under a `belongs_to` holds. |
| `last_entry` | The last member of the target (Rails `last`). |
| `match_name` | The attribute and the declared affix an attribute method name is made of (what Rails hands to `attribute_missing`). |
| `morph_target` | The record attached under a polymorphic `belongs_to` as a `T`, before the save; `None` when none was attached. |
| `nested_morph` | Nested attributes for a polymorphic `belongs_to` (a delegated type): a new `T` built from the params and saved before the owner. |
| `nested_target` | What the nested entries of the `has_many` / `has_one` / habtm relation `R` became when the graph saved, in the order they were given (Rails `association(:r).nested_attributes_target`); `None` for one that was rejected. |
| `normalize_changed_in_place` | Rails `normalize_changed_in_place_attributes` (run before `validate`): every attribute that changed in place since it was loaded or assigned is normalized again. |
| `patterns` | Rails `attribute_method_patterns`: the declared prefix and suffix pairs. |
| `primary_key_values_present` | Rails `primary_key_values_present?`: every part of the key is set. |
| `replace_in_memory` | Rails' in-memory `replace` of a loaded target whose rows are the same records: no statement is sent. |
| `responds_to` | Rails `respond_to?(name)` for the attribute methods. |
| `run_dependent_async` | `dependent: :destroy_async` (Rails `DestroyAssociationAsyncJob`): the owner's children are not destroyed in its transaction; a DestroyJob naming them goes to the pool's destroyer once it commits. |
| `run_dependent_async_ensuring` | `dependent: :destroy_async, ensuring_owner_was: :method`: like run_dependent_async, but an owner that still exists is no error when the method answers true for it. |
| `save_built` | Save the new records of the target in one transaction, each with its validations and callbacks (Rails `posts.concat(new, other)`). |
| `saved_into` | Hand the record this graph saves to a `Sibling`, so another attachment of the same owner can refer to it. |
| `set_tracked` | `pirate.ship = ship` for a `ship` changed in place: the changed attributes are written in one `UPDATE`. |
| `stale_target` | Rails `stale_target?` of a collection through a `belongs_to`: the owner's link key changed since the target was loaded. |
| `through_one` | Attach a record to a `has_one … through` over one plain link (Rails `member.club = club`): the target is saved, then the join row. |
| `through_parent` | Assign the target of a `has_one … through` a `belongs_to`: the join record is built new and holds the target as its parent. |
| `through_targets` | The records a `through` relation reaches among the new records of the graph. |
| `touch_all_columns` | `touch_all(:created_at, time:)`: the named timestamp columns and `updated_at` set in one `UPDATE`. |
