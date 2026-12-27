# Callbacks and validations

The callback chain, commit and rollback callbacks, validations and their contexts, error messages.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [45. Unique values and validation contexts](#45-unique-values-and-validation-contexts)
- [62. Callback chains](#62-callback-chains)
- [94. Commit and rollback callbacks that fail, `BEGIN IMMEDIATE`](#94-commit-and-rollback-callbacks-that-fail-begin-immediate)
- [102. Deleting join rows moves the join's counter, `numericality`](#102-deleting-join-rows-moves-the-joins-counter-numericality)
- [110. `through` in a graph, where an autosave runs, association callbacks](#110-through-in-a-graph-where-an-autosave-runs-association-callbacks)
- [120. What loco-orm refuses that Rails refuses](#120-what-loco-orm-refuses-that-rails-refuses)
- [121. Model-level validation, `valid()` and `validates_associated`](#121-model-level-validation-valid-and-validates_associated)
- [137. Decimal transients, `find` messages, validating children in a context](#137-decimal-transients-find-messages-validating-children-in-a-context)
- [149. Updating each row of a query through its callbacks](#149-updating-each-row-of-a-query-through-its-callbacks)
- [152. Nested entries as targets, and their add callbacks](#152-nested-entries-as-targets-and-their-add-callbacks)
- [160. Association callbacks on built records, and `after_initialize` with the key](#160-association-callbacks-on-built-records-and-after_initialize-with-the-key)
- [520. Numericality options and the order of validation errors](#520-numericality-options-and-the-order-of-validation-errors)
- [533. Callback order, `prepend`, and halting](#533-callback-order-prepend-and-halting)
- [535. Numericality order, `in_range`, and `when` / `unless` on a field](#535-numericality-order-in_range-and-when--unless-on-a-field)
- [542. Saved changes, inherited and skipped callbacks, destroy order](#542-saved-changes-inherited-and-skipped-callbacks-destroy-order)
- [544. Rollback callbacks run once per row](#544-rollback-callbacks-run-once-per-row)
- [546. Callback order that follows declaration order](#546-callback-order-that-follows-declaration-order)
- [551. Message catalogs: formats, `%{value}`, `%{model}`, scopes and plural names](#551-message-catalogs-formats-value-model-scopes-and-plural-names)
- [552. Errors as objects](#552-errors-as-objects)
- [553. Commit callback order: `run_after_transaction_callbacks_in_order_defined`](#553-commit-callback-order-run_after_transaction_callbacks_in_order_defined)
- [559. An around callback that does not yield, and when a parent is touched](#559-an-around-callback-that-does-not-yield-and-when-a-parent-is-touched)
- [570. `allow_nil`, `allow_blank` and `strict` beside the rules of a field](#570-allow_nil-allow_blank-and-strict-beside-the-rules-of-a-field)
- [594. Reference: the remaining public names](#594-reference-the-remaining-public-names)

## 45. Unique values and validation contexts

`#[validate(uniqueness)]` asks the database whether another row holds the value. The query runs
on the write's own executor, so inside its transaction, and an update leaves the record itself
out. `uniqueness(scope = org)` or `uniqueness(scope = (org, kind))` narrows it to rows that agree on
the scope columns, `uniqueness(case_insensitive)` compares `LOWER(..)` on both sides, and
`uniqueness(allow_null)` skips a `None`. A taken value is `ErrorKind::Taken`
("has already been taken"). On a type of a shared table (`sti(..)`) the rule looks, as in Rails, at the rows of the class that
declares it and the types under it. A type repeats the rules of its base here, so a rule that a model of its
`within = [..]` list has too (the same column, `scope` and case) is that model's rule, and looks at that model's rows; a rule none of them has is
the type's own. `uniqueness(within = Model)` says where to look instead, the type itself included. `validate()` stays synchronous and skips `uniqueness`;
`validate_with(&db)` is the same check with the queries.

The rule alone does not keep a value unique. Two writes at once can both look, both find nothing and
both insert, as in Rails. Add a unique index on the same columns (`email:string^` in a generator, or
`unique` in the migration): the database then refuses the second row with `Error::UniqueViolation`,
a `409` in a Loco app. Keep the rule for its message on the field.

`on = create`, `on = update` or `on = import` limits a rule to a context. A write runs the
rules without `on`, plus the ones of its context: `create` for an insert, `update` for an
update. `.context(UserContext::Import)` adds a named one (Rails `valid?(:import)`).
`.context(validate::Context::None)` runs the rules without `on` alone, as Active Model's `valid?` does.

A refused create gives its record back: `invalid.record::<User>()` on the `ValidationErrors` is Rails'
`invalid.record`, a new record to correct and create again.

```rust
# fn main() {}
# use loco_orm::error::ErrorKind;
# use loco_orm::prelude::*;
# #[model(table_name = "v1_users")]
# pub struct User {
#     pub id: Id<User>,
#     #[validate(uniqueness)]
#     pub email: String,
#     pub org: i64,
#     #[validate(uniqueness(scope = org))]
#     pub handle: String,
#     #[validate(uniqueness(case_insensitive))]
#     pub nick: String,
#     #[validate(uniqueness(allow_null))]
#     pub code: Option<String>,
#     #[validate(presence, on = create)]
#     pub password: Option<String>,
#     #[validate(presence, on = update)]
#     pub note: Option<String>,
#     #[validate(presence, on = import)]
#     pub source: Option<String>,
#     #[validate(uniqueness(scope = (org, handle), message = "is taken here"))]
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
#         User::new().set(User::email, $email).set(User::org, 1).set(User::handle, $email).set(User::nick, $email).set(User::password, "secret")
#     };
# }
# async fn guide_unique_and_contexts(db: &Db) -> Result<()> {
let ann = user!("ann@example.com").create().on(db).await?;
// A second row with the same email is `taken`, and nothing is inserted.
let dup = user!("ann@example.com").create().on(db).await.unwrap_err();
assert_eq!(kinds(&dup, User::email), vec![ErrorKind::Taken]);
// Updating the record itself does not count its own row.
ann.clone().change().set(User::email, "ann@example.com").update().on(db).await?;
// `on = update` runs only on an update.
let no_note = ann.clone().change().set(User::note, " ").update().on(db).await;
assert_eq!(kinds(&no_note.unwrap_err(), User::note), vec![ErrorKind::Blank]);
# Ok(()) }
```

An update through `change()` on a loaded record validates the whole merged record, as Rails does
on every `save`: the stored values and the ones the changeset sets, every rule of the update context
(`on = update` included) over columns the changeset leaves alone too, so a stored row that breaks a
rule cannot be saved until it is fixed. The one query rule, `uniqueness`, leaves its query out when the
changeset changes neither the value nor a scope column, none of them is `NULL` and a unique index already covers them; with
`conditions`, `case_sensitive` or `case_insensitive` it always asks (Rails `validation_needed?`). A bulk
write with no record in hand (`update_all`) validates nothing.

## 62. Callback chains

`#[model(callbacks)]` plus `impl Callbacks for Note` is where the application joins a write. Besides
the five single-purpose functions, `Callbacks::callbacks` registers any number of callbacks per
point, in Rails' order: `before_validation`, the rules and `validate`, `after_validation`,
`before_save`, `around_save`, `before_create` / `before_update`, the statement, the after
halves, `after_create` / `after_update`, `after_save`, and once the transaction commits
`after_commit` (in the order written, as a new Rails 8.1 app runs them; `ConnectOptions::run_after_transaction_callbacks_in_order_defined(false)` or a chain's `commit_in_reverse_order()` gives ActiveRecord's own reverse). A
callback halts the write by returning `Err` (`Error::aborted::<Note>(Op::Create)` is Rails'
`throw :abort`). An `around_*` callback is the `yield` split in two: it runs its before half and
returns the closure that is the after half. `Graph::save` is atomic (a savepoint inside an open
transaction), so a child that halts takes the parent back out.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# use std::time::Instant;
# #[model(table_name = "notes", callbacks)]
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
                Ok(Box::new(move |note| { if let Some(note) = note { audit_took(note.id, started); } Ok(()) }))
            })
            .after_commit_on(&[Op::Create], |note, _| publish(note.id));
    }
}
# Ok(()) }
```

The tested version is `guide_example` in `loco-orm/tests/suite_i/grp_aw_correlate/callbacks_chain.rs`.

**Callbacks on a type that is not a model.** `ModelCallbacks` is Rails' `ActiveModel::Callbacks`: name a step with
`define`, register callbacks around it, and run the step between them. An `around` callback gets the `Rest` of the chain and calls it.

```rust
use loco_orm::model_callbacks::{Kind, ModelCallbacks, Stop};

struct Import { rows: usize, log: Vec<&'static str> }

# fn main() -> loco_orm::Result<()> {
let mut callbacks = ModelCallbacks::<Import>::new();
callbacks.define("run").define_only("load", &[Kind::After]);   // define_model_callbacks :load, only: :after
callbacks.before("run", |i| if i.rows == 0 { Err(Stop::Abort) } else { Ok(()) })?;
callbacks.around("run", |i, rest| {
    i.log.push("open");
    rest(i)?;                                                  // Ruby's `yield`
    i.log.push("close");
    Ok(())
})?;
callbacks.after("run", |i| { i.log.push("mail"); Ok(()) })?;

let mut import = Import { rows: 2, log: vec![] };
assert!(callbacks.run("run", &mut import, |i| { i.log.push("run"); Ok(true) })?);
assert_eq!(import.log, ["open", "run", "close", "mail"]);
# Ok(()) }
```

`Stop::Abort` is `throw :abort`: `run` answers `false`, and neither the step nor the `after` callbacks run. They are also left
out when the step answers `false`.

## 94. Commit and rollback callbacks that fail, `BEGIN IMMEDIATE`

A Rails `after_commit { raise }` is not swallowed: the exception leaves the `save!` or the
`transaction` block that committed. The chain registers such callbacks with
`try_before_commit`, `try_after_commit` and `try_after_rollback`. A `before_commit` error rolls
the transaction back and is the write's error. An `after_commit` error comes after the commit
(the row is stored) and stops the chain: the callbacks that would run after it do not.
An `after_rollback` error is the error of the block that rolled back (`set_rollback_only`); a
block that returned its own `Err` keeps that error. Either way it stops the chain too: the
`after_rollback` callbacks that would run after it, those of later rows included, do not.
`after_commit` and `after_rollback` stay infallible for a callback that cannot fail.

On SQLite a transaction begins with `BEGIN IMMEDIATE`, as Rails' SQLite adapter does, so the
write lock is taken first and a read-then-write transaction cannot fail on the upgrade. A
transaction that only reads takes it as well, so transactions are serialised (a writer on another
connection waits for the lock); `TxOptions::new().deferred()`, given to `transaction_with` or
`begin_with`, sends a plain `BEGIN` instead. An error of a rolled-back savepoint's
`try_after_rollback` is returned when the transaction that holds it ends.
`db.after_commit(f)` outside a transaction runs `f` at once.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
# #[model(table_name = "notes", callbacks)]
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

## 102. Deleting join rows moves the join's counter, `numericality`

Rails' `post.tags.delete(tag)` (and `clear`, `replace`) deletes the join rows in one `DELETE` and still moves the counter the join model keeps on
its owner (`tags_count`). The join row is deleted by key and counted down, as `has_many ... dependent: :delete_all` does:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "ab_posts")]
# #[has_many(taggings: Tagging, as = taggable)]
# #[has_many(tags: Tag, through = taggings, source = tag)]
# pub struct Post { pub id: Id<Post>, #[column(default)] pub tags_count: Option<i32> }
# #[model(table_name = "ab_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table_name = "ab_taggings")]
# #[belongs_to(tag: Tag)]
# pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Option<Id<Tag>>,
#     #[polymorphic(Post, counter_cache = tags_count)]
#     pub taggable: TaggingTaggable,
# }
# async fn run(db: &Db, post: &Post) -> Result<()> {
// Tagging: #[polymorphic(Post, counter_cache = tags_count)] taggable   (or belongs_to(.., counter_cache))
let tag = post.assoc(Post::tags).create(Tag::new().set(Tag::name, "doomed")).on(db).await?;   // posts.tags_count + 1
post.assoc(Post::tags).delete(&tag).on(db).await?;                                  // DELETE taggings; posts.tags_count - 1
# Ok(()) }
```

`#[validate(numericality)]` is `validates_numericality_of`. A number column holds nothing but a number, so there the rule
fails on `NULL` only, as `ErrorKind::NotANumber { value: None }` (`not_a_number`, "is not a number"). A `String` column must
hold the text of a number, read as Rails reads it ([section 520](#520-numericality-options-and-the-order-of-validation-errors)).
Used on a child of an indexed `has_many`, it files under `tuning_pegs[1].pitch`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "propellers")]
pub struct Propeller {
#   pub id: Id<Propeller>,
    #[validate(numericality)]
    pub pitch: Option<f64>,
}
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

`tests/suite_b/grp_a1_au/ab_features.rs` runs this page on SQLite and Postgres (`guide_through_counter_page`), with the statements as sent snapshotted.

## 110. `through` in a graph, where an autosave runs, association callbacks

A parent saved after children were built in memory is a `Graph` carrying the unsaved children ([writes, section 51](writes.md#51-autosave-saving-a-record-with-what-it-owns)): a record is a row and an
association is a query, so there is no in-memory target for `save` to discover, and the caller says which children belong to the
save. A `has_many … through` over one plain link is attached with `Graph::through`. The target is saved as `has_many` saves it
(a new one is inserted, a stored one is linked as it is, or saved with its changes under a new owner or an `autosave` relation), and
the join row that links the two is written in the same save with both keys:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "au_posts")]
# #[has_many(readers: Reader, foreign_key = post_id)]
# #[has_many(people: Person, through = readers, source = person)]
# pub struct Post { pub id: Id<Post>, pub title: Option<String> }
# #[model(table_name = "au_people")]
# pub struct Person { pub id: Id<Person>, pub name: Option<String> }
# #[model(table_name = "au_readers")]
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
let post = Graph::create(Post::new().set(Post::title, "Hello"))
    .through(Post::people, Person::new().set(Person::name, "Sean"))
    .save().on(db)
    .await?;                      // INSERT posts, INSERT people, INSERT readers (post_id, person_id)

Graph::of(&post).through(Post::people, Graph::of(&sean)).save().on(db).await?;   // linked once, however often it is saved
Graph::of(&post).through_with(Post::people, Person::new().set(Person::name, "Bob"), Reader::new().set(Reader::skimmer, true)).save().on(db).await?;
Graph::of(&post).through(Post::people, Destroy(sean)).save().on(db).await?;     // the join rows go, the person stays
# Ok(()) }
```

The join record's own rules count: when `Reader` (or `Categorization`) is invalid the save fails with `Error::Validation` and
`ValidationErrors` says `Readers is invalid` (Rails' `RecordInvalid`, `Categorizations is invalid`); nothing is written. What a
graph holds is not an association in memory: `Graph::attached(rel)` counts it, and `post.assoc(Post::people).size()` counts the
stored rows. A callback that builds a child for the save to insert is `before_save_with_children` or `before_create_with_children`:
it gets the draft and a `Pending` to `build` into.

**Where an autosave runs.** Rails saves a `has_one` / `has_many` as an `after_create` / `after_update` callback at the position the
association is declared, so a callback declared before it sees the child unsaved and one declared after sees it saved. A chain
callback is sync and has no executor, so the position is a marker: `Chain::autosave(Eye::iris)` stands where `has_one :iris` stands,
and a `Graph` save runs that relation's attached records there. A relation with no marker is saved after the whole chain, and
`after_save` always follows the autosave.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "irises")]
# pub struct Iris { pub id: Id<Iris>, pub eye_id: Option<Id<Eye>>, pub color: Option<String> }
# fn trace(_: &str) {}
#[model(table_name = "eyes", callbacks)]
#[has_one(iris: Iris, foreign_key = eye_id, autosave)]
pub struct Eye { pub id: Id<Eye>, pub name: Option<String> }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Iris>(&db).await?; run(&db).await }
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

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use loco_orm::{Member, Owner};
# #[model(table_name = "readers")]
# #[belongs_to(post: Post, foreign_key = post_id)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Option<Id<Post>> }
# fn note_after_remove(_: Owner<'_, Post>, _: Member<'_, Reader>) -> Result<()> { Ok(()) }
#[model(table_name = "posts")]
#[has_many(watchers: Reader, foreign_key = post_id, autosave, before_add = note_before_add, after_remove = note_after_remove)]
pub struct Post { pub id: Id<Post>, pub title: Option<String> }

fn note_before_add(owner: Owner<'_, Post>, member: Member<'_, Reader>) -> Result<()> { /* Err(Error::aborted::<Post>(Op::Create)) vetoes */ Ok(()) }
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Reader>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# Ok(()) }
```

Rails runs the add callbacks at `build`. A `Graph::create` attachment under a new owner runs both at the attach, at the start of `save`
and before anything is written, with `Owner::New` and `Member::New` (a stored record attached is `Member::Stored`); under a stored owner
`before_add` runs before the child's insert and `after_add` after it. `Graph::attached(rel)` counts what a graph holds under a relation
(`category.categorizations.size` of the join records a through attach builds) before it is saved, and `Graph::detach(rel, shape)` takes back a
record that was attached as a create shape and not saved yet (Rails `post.people.delete(built)`).

`before_add_in`, `after_add_in`, `before_remove_in` and `after_remove_in` name an `async fn` that also gets the database, to
read or write other rows (Rails' `before_add` that does `post.readers.to_a`). They run right after the option of the same name without `_in`:

```rust
# use loco_orm::prelude::*;
# use loco_orm::{Member, Op, Owner};
# #[model(table_name = "readers")]
# #[belongs_to(post: Post, foreign_key = post_id)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Option<Id<Post>> }
#[model(table_name = "posts")]
#[has_many(readers: Reader, foreign_key = post_id, before_add_in = seats_left)]
pub struct Post { pub id: Id<Post>, pub title: Option<String> }

async fn seats_left<E: Primary>(owner: Owner<'_, Post>, _: Member<'_, Reader>, db: &E) -> Result<()> {
    if let Owner::Stored(post) = owner
        && post.related(Post::readers).count().on(db).await? >= 2
    {
        return Err(Error::aborted::<Post>(Op::Create));
    }
    Ok(())
}
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?;
# loco_orm::guide::bookstore::worlds::create_table::<Reader>(&db).await?;
# let post = Post::new().create().on(&db).await?;
post.assoc(Post::readers).create(Reader::new()).on(&db).await?;
post.assoc(Post::readers).create(Reader::new()).on(&db).await?;
assert!(post.assoc(Post::readers).create(Reader::new()).on(&db).await.is_err());
# Ok(()) }
```

What they write is undone with the operation. They always run at the write, so under a new owner of a `Graph` they are told
`Owner::Stored`, and `build_added`, which has no database, does not run them.

`tests/suite_b/grp_a1_au/au_features.rs` runs this page on SQLite and Postgres (`guide_example` and the checks around it), with the statements as sent snapshotted.

## 120. What loco-orm refuses that Rails refuses

Rails finds these mistakes when the line runs; here the compiler finds them. Each is a trybuild probe (`tests/ui/sa_*.rs`), and `tests/suite_a/grp_qgen_sr/sa_features.rs` runs the page below on SQLite and Postgres (`guide_sa_page`).

**A first or last with no order.** `Edge.all.first` raises `MissingRequiredOrderError` when `Edge` has no key and no `implicit_order_column`. A model with neither (`primary_key = none`, a view without `#[primary_key]`) is not `Ordered`, and `first`, `last`, `first_n`, `last_n`, `nth` and `nth_last` (and `Edge::first().on(db)`) do not compile for it. Name the order instead: `first_in_order(order, db)` and `last_in_order(order, db)` add it to the query's own and read one row.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "edges", primary_key = none)]
pub struct Edge { pub source_id: i64, pub sink_id: i64 }

# async fn run(db: &Db) -> Result<()> {
Edge::query().first_in_order(Edge::source_id).on(db).await?;            // Edge.order(:source_id).first
Edge::query().last_in_order(Edge::source_id).on(db).await?;             // Edge.order(:source_id).last
Edge::filter(Edge::source_id.gt(1)).first_in_order(Edge::sink_id.desc()).on(db).await?;
// Edge::query().first().on(db)                                           // does not compile: `Edge` is not `Ordered`
# Ok(()) }
```

**A writer through a collection.** `has_many :comments, through: :posts` writes nothing when the source (`Post#comments`) is a `has_many` or a `has_one`: Rails raises `HasManyThroughCantAssociateThroughHasOneOrManyReflection`. The writers of a through (`push`, `push_with`, `create`, `create_with`, `delete`, `destroy`, `clear`, `replace`, `set_ids`, `set_ids_by`, `first_or_create`, `find_or_create_by`, `delete_all`, and `set` of a `has_one`) only exist when the source is a `belongs_to` (or a polymorphic `source_type`); reading the relation is unchanged. A nested through (a through whose link is itself a through) keeps its writers, which answer `Error::Unsupported`: Rails' `ThroughNestedAssociationsAreReadonly`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "sa_owners")]
# #[has_many(links: Link)]
# #[has_many(tags: Tag, through = links)]
# pub struct Owner { pub id: Id<Owner>, pub name: String }
# #[model(table_name = "sa_links")]
# #[belongs_to(owner: Owner)]
# #[belongs_to(tag: Tag)]
# pub struct Link { pub id: Id<Link>, pub owner_id: Id<Owner>, pub tag_id: Id<Tag> }
# #[model(table_name = "sa_tags")]
# pub struct Tag { pub id: Id<Tag>, pub label: String }
# async fn run(db: &Db) -> Result<()> {
# let owner: Owner = any();
# let red: Tag = any();
owner.assoc(Owner::tags).push(&red).on(db).await?;                      // tags through links, source `Link::tag` is a belongs_to
owner.assoc(Owner::tags).delete(&red).on(db).await?;
// author.assoc(Author::comments).push(&comment).on(db)                 // does not compile: `Post::comments` is a has_many
# Ok(()) }
```

**An upsert that copies and sets.** `update(cols)` is Rails' `update_only:` and `set(col, value)` is `on_duplicate:`; Rails raises `ArgumentError` for both. An upsert is in one state or the other, so `update(..).set(..)` and `set(..).update(..)` do not compile. `update` may follow `update`, `set` may follow `set` (or `update_all_columns`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "sa_books")]
# pub struct Book { pub id: Id<Book>, pub isbn: String, pub name: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
Book::upsert(Book::new().set(Book::isbn, "a").set(Book::name, "n").set(Book::hits, 1)).on_conflict(Book::isbn).update(Book::name).update(Book::hits).run().on(db).await?;
Book::upsert(Book::new().set(Book::isbn, "a").set(Book::name, "n").set(Book::hits, 1)).on_conflict(Book::isbn).set(Book::hits, Book::hits + excluded(Book::hits)).run().on(db).await?;
// Book::upsert(Book::new().set(Book::isbn, "a").set(Book::name, "n").set(Book::hits, 1)).on_conflict(Book::isbn).update(Book::name).set(Book::hits, 1)   // does not compile
# Ok(()) }
```

**A foreign key the target does not have.** `#[has_one(account: Account, foreign_key = inexistent)]` raises `UnknownAttributeError` on the first write in Rails. The macro reads the key as the target's column (`Account::inexistent`), so a name the target lacks is a compile error; the default `<owner>_id` is checked the same way. A renamed column (`#[column(name = "shop_id")] pub shop_ref: ..`) is found by its database name.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "sa_shops")]
# #[has_many(items: Item, foreign_key = shop_ref)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "sa_items")]
# pub struct Item {
#     pub id: Id<Item>,
#     #[column(name = "shop_id")]
#     pub shop_ref: Id<Shop>,
#     pub name: String,
# }
# async fn run(db: &Db) -> Result<()> {
// #[model(table_name = "shops")]
// #[has_many(items: Item, foreign_key = shop_ref)]                     // Item::shop_ref, column `shop_id`
// pub struct Shop { pub id: Id<Shop>, pub name: String }
let shop = Shop::query().includes(Shop::items).sole().on(db).await?;
# Ok(()) }
```

**Relation names.** A relation expands to an associated constant of the model, so it may not be named like a verb the model already has (`new`, `find`, `create`, `becomes`, `unscoped`, `touch`, `assoc`, ..): the macro says so. Rails' own examples `errors` and `save` shadow nothing here (no model or record method has either name) and are accepted.

**An upsert target that is not unique.** `on_conflict(columns)` must name the primary key or a unique index or constraint (`ON CONFLICT` needs one). Rails raises `ArgumentError` ("No unique index found for ..") before it sends anything; here `run` and `returning` answer `Error::Configuration` with the same message, also before any statement. The table's key and unique indexes are read once per pool and a target that passed is remembered; one that failed is read again, so a migration that adds the index is seen. A partial index is a target only with `target_where`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "sa_books")]
# pub struct Book { pub id: Id<Book>, pub isbn: String, pub name: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
Book::upsert(Book::new().set(Book::isbn, "a").set(Book::name, "n").set(Book::hits, 1)).on_conflict(Book::name).update(Book::hits).run().on(db).await;   // Err(Configuration("No unique index found for name"))
Book::upsert(Book::new().set(Book::isbn, "a").set(Book::name, "n").set(Book::hits, 1)).on_conflict(Book::isbn).update(Book::name).run().on(db).await?;   // `isbn` is UNIQUE
# Ok(()) }
```

### Messages, interpolation and human names

`message = "%{attribute} needs %{count}"` interpolates `%{attribute}` and `%{count}`. `Topic::human_name()`
is `model_name.human`, `Topic::title.human_name()` is `human_attribute_name` (`Price estimate`,
`Author name`). `loco_orm::messages::Messages` is the typed form of Rails' translation lookup: build
overrides keyed by `ErrorKind`, model, column or relation and pass it where you render errors:

```rust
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

`messages_and_human_names` in `tests/suite_d/grp_st_w4/va_features.rs` runs it. One `Messages` is one locale;
`fallback(parent)` names the catalogue asked next (`en-US` to `en`, section 137).

### `validates_associated` and `validates_size_of` on a relation

`size(min, max)` and `validate` are options of the relation. The owner is checked together with the
children it holds, built or loaded; no association is read behind your back:

```rust
# use loco_orm::prelude::*;
# use loco_orm::error::ValidationErrors;
# fn main() {}
# #[model(table_name = "va_topics")]
# pub struct Topic { pub id: Id<Topic>, pub title: String }
# #[model(table_name = "va_pets")]
# pub struct Pet { pub id: Id<Pet>, pub owner_id: Id<Owner>, pub name: String }
# #[model(table_name = "va_owners")]
#[has_many(pets: Pet, foreign_key = owner_id, size(min = 1, max = 2))]   // validates_size_of
#[belongs_to(topic: Topic, validate)]                                     // validates_associated
# pub struct Owner { pub id: Id<Owner>, pub topic_id: Id<Topic> }
# fn run(owner: &Owner, pets: Vec<Pet>) -> std::result::Result<(), ValidationErrors> {
# let shape = Owner::new();

owner.valid_with(Owner::pets.holding(&pets))?;                  // a stored owner
shape.validate_children(Owner::pets.holding(&pets))?;           // a new one
# Ok(()) }
```

A failure is filed under the relation: `is invalid`, `too_short`, `too_long`.

Every save checks `size(..)` and the `presence` of a `has_many`, as Rails does. `create` counts what is attached, so
`Owner::new().create()` is refused when `size(min = 1)` holds: create the owner with its children, in a `Graph`.
`update` counts the stored rows with one `SELECT COUNT(*)`, and a `Graph` the stored rows with what it adds and
removes. `skip_validation()` skips the rule with the others. `validate_children(..)` checks the children in the
create context and `valid_with(..)` in the update context, so rules with `on = create` or `on = update` count there too. `declarative_children` in `tests/suite_d/grp_st_w4/va_features.rs` runs it.

## 121. Model-level validation, `valid()` and `validates_associated`

`#[model(validate = f)]` is Rails' `validate :check`: a function over the whole record, for a rule that
reads two columns or is about no column. `f` takes a `Validator<Self>`; it sees the record as the write
leaves it (the value the write sets, else the stored one) and files errors with `error`, `error_kind`
and `base`. It runs wherever the field rules run (create, update, `insert_all`, `upsert`,
`upsert_all`, `validate()`), after them, and on every update. `validate(with = f, on = create)` limits
it to a context.

While an association makes the record (`car.assoc(Car::bulbs).create(..)`, or `build(..)` and then `create()`), `bulb.owner::<Car>()` in
the validator is the car it is made for, Rails' `inverse_of`. It is `None` for a record made in another way.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Booking>(&db).await?; run(&db).await }
# fn not_in_the_past(v: &Validator<Booking>) { let _ = v; }
# #[model(table_name = "bookings", validate = ends_after_start, validate(with = not_in_the_past, on = create))]
# pub struct Booking { pub id: Id<Booking>, pub starts: i64, pub ends: i64 }
# fn ends_after_start(v: &Validator<Booking>) {
#     if let (Some(starts), Some(ends)) = (v.get(Booking::starts), v.get(Booking::ends)) {
#         if ends <= starts { v.error(Booking::ends, "must be after the start"); }
#     }
# }
# async fn run(db: &Db) -> Result<()> {

# Ok(()) }
```

Inside `f` the record also runs built-in rules, as Rails' `validates_presence_of` and `validates_length_of` do on an instance:
`v.presence(Booking::ends)`, `v.absence(..)`, `v.length(Booking::name, 2..=40)` (any range: `10..` is a minimum), and
`v.validates_each(Booking::name, &validator)` for an `EachValidator`.

`record.valid()` is `valid?` on a loaded record: every rule over every column (a changeset does too since
Rails validates the whole record on every save). `errors.associated(Owner::items, results)` files one `is invalid` under the
relation when any of the associated records' own `validate()` / `valid()` failed (Rails
`validates_associated`); `associated_with(.., "message")` is `message:`. A `Uuid` key the application
generates is `#[primary_key] #[column(generate = Uuid::new_v4)] pub id: Uuid`.

`record.valid_without_queries()` is `valid()` without the rules that query (`uniqueness`): no executor, no
await, for code that cannot await. It returns the `ValidationErrors` directly:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# fn check(book: &Book) {
let _outcome: Result<(), loco_orm::error::ValidationErrors> = book.valid_without_queries();
# }
```

`tests/suite_d/grp_st_w4/va_features.rs` runs this page on SQLite and Postgres (`guide_model_validate`,
`associated_validation`, `generated_uuid_key`).

`unique(conditions = f)` is Rails' `conditions: -> { where(approved: true) }`: `f` takes the draft
(`fn(&Draft<Topic>) -> Cond<Topic>`) and only the rows it selects can make the value taken.
`unique_conditions` in `tests/suite_d/grp_st_w4/va_features.rs` runs it.

## 137. Decimal transients, `find` messages, validating children in a context

**Decimal transients.** `#[transient(decimal(precision = 4, scale = 2))]` is Rails' `attribute :n, :decimal,
precision: 4, scale: 2`: the setter takes a float, text or `Decimal` (`DecimalInput`) and stores what the cast
makes of it. A float goes through its shortest decimal text, rounds to the scale (half away from zero) and to
`precision` significant digits; text is parsed (`0` when it is not a number). `range(.., digits = n)` compares the
value and its bounds each rounded to `n` significant digits, which is what `validates_numericality_of` does
(`n` is `Float::DIG`, 15, unless the column says less). `numericality(greater_than = ..)` and `less_than` are the strict
bounds ([section 520](#520-numericality-options-and-the-order-of-validation-errors)).

```rust
# use loco_orm::prelude::*;
# use loco_orm::validate::DecimalInput;
#[model(table_name = "prices")]
pub struct Price {
    pub id: Id<Price>,
    #[transient(decimal(precision = 4, scale = 2))]
    #[validate(range(max = Decimal::new(9999, 2), digits = 4))]
    pub amount: Decimal,
}
# fn main() {
let price = Price::new().set(Price::amount, DecimalInput::from(99.999_f64)); // stored as 100.00: invalid
assert_eq!(price.attribute(Price::amount), Some(Decimal::new(10_000, 2)));
# }
```

**`find` says what it looked for.** `Model::find` and `find_many` answer `Error::NotFound { model, lookup }` (`lookup` is
`Some(KeyLookup { column, ids, found })`; still `is_not_found()`, label `not_found`); its text is Rails' `RecordNotFound#message`:
``Couldn't find Car with 'name'="Hello World!"`` and ``Couldn't find all Cars with 'name': ("a", "b") (found 1
results, but was looking for 2).`` The finders by condition (`first!`, `find_by!`, `sole`) name the condition:
``Couldn't find Car with [WHERE "cars"."wheels" = ?]``.
An empty `Cond::any_of([])` renders `1 = 0` (`where(author: [])`); `Cond::never()` stays `FALSE`.

**Validating children in a context.** `Owner::notes.holding(&notes).on(OwnerContext::Audit)` is
`validates_associated :notes, on: :audit`: the check runs only when the owner is validated in that context
(`owner.valid_in_with(OwnerContext::Audit, children)`, `shape.validate_children_in(ctx, children)`), and the
children are then validated in the same context by name (`Valid::check_in(&child, Some("audit"))`), so a child
rule `on = audit` fires. Without a named context the owner is validated in `Context::Create` when it is new
(`validate_children`) and in `Context::Update` when it is stored (`valid_with`), and a check `.on(..)` that one runs.
`:create` and `:update` are not passed along (Rails does not either). `.message("..")`
is `message:`; naming `.on(..)` or `.message(..)` makes the check explicit, so it runs whether or not the relation
declares `validate`. `Valid` is public: any type that names the model it stands for and answers `check()` can be
held (Rails' duck-typed `valid?`).

**Message locales.** `Messages::fallback(parent)` names the parent locale's catalogue (`en` for `en-US`): each
scope (attribute, model, record-wide, global) is asked of the whole chain before the next, wider scope is, as
`I18n::Backend::Fallbacks` does. A catalogue is still a value you pass, never ambient state.

`tests/suite_d/grp_st_w4/vi_features.rs` runs this page on SQLite and Postgres (`guide_decimal_transient`, `guide_key_not_found`,
`guide_associated_contexts`, `duck_typed_children`, `message_locale_chain`).

## 149. Updating each row of a query through its callbacks

`Query::update_all` is one `UPDATE` and runs no callbacks. Rails' `relation.update(attrs)` loads each row and
updates it as a record, so `before_update`, validations and `after_write` run per row. That is
`Query::update`:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "qr_topics")]
# pub struct Topic { pub id: Id<Topic>, pub title: String }
# async fn run(tx: Db, a: Topic, b: Topic) -> Result<()> {
let rows = Topic::query()
    .filter(Topic::id.in_list([a.id, b.id]))
    .update(|c| c.set(Topic::title, "adequaterecord")).on(&tx)
    .await?;
# Ok(()) }
```

The ids form is `Query::update_ids([id1, id2], |i, c| c.title(..)).on(&tx)` (Rails `relation.update(ids, attrs)`): it finds each key through the model, so the query's own conditions (even `none()`) are not consulted, and a missing key is `NotFound`. Every row is found before the first is written, so a key with no row changes nothing.

The closure receives each row's changeset and returns it with the columns to write; the answer is the rows as stored.
The first failure (a validation, an `Error::Aborted` from a hook) stops the run and is returned, which is Rails'
`update!`; rows already written stay, so hold a transaction when the run must be all-or-nothing. Rails'
`relation.update(ids, attrs_list)` is `update_ids` above.

A row compared with exactly one tuple renders as Rails writes it: `(a, b).in_list([(1, 2)])` is `a = ? AND b = ?` and `not_in_list` is `NOT (a = ? AND b = ?)`; two or more tuples stay `(a, b) IN ((..), (..))`.

An `order` with no limit on `update_all`/`delete_all` stays in the key subselect (`WHERE key IN (SELECT key .. ORDER BY ..)`), as Rails keeps it. `Author::query().all_rows().order(Author::id.desc()).change().rekey_with(expr).update_all().on(&db)` writes the single-column key (`SET id = id + 1`); `rekey_with` panics on a composite or missing key.

A relation's declared `select` has no typed form: a select ends a `Query`, so neither an association scope nor an ambient `Scoped` can hold one, and `select_partial` takes the model's own columns with no loads or string aliases. Port those checks as an explicit chain: `Developer::filter(..).select_partial((Developer::id, Developer::name)).first().on(&tx)` answers a `Partial` whose `has(col)`, `get(col)` and `attribute_names()` read what the select carried.

## 152. Nested entries as targets, and their add callbacks

`Graph::targets(relation)` lists what a graph holds under a relation, nested entries included. For
`.nested(Pirate::birds, params)` each entry is an `Attached`: `new_record()` for an entry with no id, `key_text()` for the
key an entry names (`{ "id": 7, .. }`, as text), `get(Column)` for the values it assigns and
`marked_for_destruction()` for `_destroy`. A graph holds drafts and reads nothing until it is saved, so there is no
loaded/not-loaded state (Rails `loaded?`) and no `Graph::loaded`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "n2_pirates")]
# #[has_many(birds: Bird, foreign_key = pirate_id, nested(allow_destroy))]
# pub struct Pirate { pub id: Id<Pirate>, pub name: Option<String> }
# #[model(table_name = "n2_birds", params)]
# #[belongs_to(pirate: Pirate)]
# pub struct Bird { pub id: Id<Bird>, pub pirate_id: Option<Id<Pirate>>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let pirate: Pirate = any();
# let params: NestedMany<BirdParams> = any();
let graph = Graph::of(&pirate).nested(Pirate::birds, params);
for bird in graph.targets(Pirate::birds) {
    if let Some(id) = bird.key_text() { /* an existing bird, `bird.get(Bird::name)` is its new name */ }
}
graph.save().on(db).await?;
# Ok(()) }
```

`before_add` / `after_add` of a nested relation run for each **new** entry, entry by entry, and not for an update or a
destroy entry. Rails runs them while the attributes are assigned; a graph runs nothing until `save`, so here they run
inside the save, just before the entry is inserted, with `Member::New(values)`. An `Err` from either aborts the whole
save and nothing is written (`tests/suite_b/grp_a1_au/ag_nested_callbacks.rs`). A hook
that loads the target (Rails' `before_add` doing `birds.to_a`) is a `before_add_in`.

## 160. Association callbacks on built records, and `after_initialize` with the key

```rust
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
# #[model(table_name = "qc_people")]
# pub struct Person { pub id: Id<Person>, pub first_name: Option<String> }
# #[model(table_name = "qc_readers")]
# #[belongs_to(person: Person)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Id<Post>, pub person_id: Id<Person> }
# #[model(table_name = "qc_cars")]
# pub struct Car { pub id: Id<Car> }
# #[model(table_name = "qc_bulbs", callbacks)]
# pub struct Bulb { pub id: Id<Bulb>, pub car_id: Option<Id<Car>> }
# #[model(table_name = "qc_posts")]
# #[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person,
           before_add = log_add, after_add = log_added,
           before_remove = log_remove, after_remove = log_removed)]
# pub struct Post { pub id: Id<Post> }
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
let built = post.assoc(Post::people).build_added(Person::new().set(Person::first_name, "Ted"))?;  // callbacks, no write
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
target already stored (Rails: the child is visible to the join model's add callbacks). A `Graph`'s `through` runs them
there too, under a new owner as well.

`Chain::after_build` is `after_initialize` for a record an association builds (`car.build_bulb`,
`car.create_bulb`, `post.comments.build`): it runs after the owner's key and the scope defaults are set, and
reads them from `NewValues`. Rails: `attributes_after_initialize["car_id"]` is the owner's id. `after_initialize`
itself still runs, without the key, when the builder is created.

## 520. Numericality options and the order of validation errors

`numericality(..)` takes Rails' options: `greater_than`, `greater_than_or_equal_to`, `equal_to`, `less_than`,
`less_than_or_equal_to`, `other_than`, `in_range`, `odd`, `even`, `only_integer`, `only_numeric`, `allow_nil` and
`message = ".."`. Each failing option adds its own error with Rails' error type (`greater_than`, `less_than`,
`equal_to`, `other_than`, `odd`, `even`, `not_an_integer`) and text (`Age must be greater than 17`). `allow_nil`
skips a `None`; without it a NULL is `not_a_number`, with the rule's `message` if it has one.

- **Bounds** are any number, whatever the column's type (`greater_than = 1.5` on an integer), a constant, or a function
  of the record or of nothing (`greater_than = least`, `|d| d.get(Offer::floor).unwrap_or(1)`). They are compared exactly;
  a float counts 15 significant digits, as in Rails. So does a decimal column's value set from a float or a text
  (`DecimalInput`); a `Decimal` is compared as it is.
- **Text.** On a `String`, `"10"`, `" 1.5 "`, `"1e3"` and `"1_000"` are numbers; `""`, `"12a"` and `"0x1f"` are
  `not_a_number`. `only_integer` accepts `"+10"` and refuses `"10.0"`; `only_numeric` refuses every text.
- **Your own type** is checked once it implements `validate::Numeric`, which answers a `validate::Number`. An `Attr<T>` column is
  checked when `T::Value` implements it, and `comparison` takes `Attr(..)` bounds when `T::Value` is `PartialOrd` and `Display`.

`comparison(..)` (Rails `validates_comparison_of`) takes the same six bounds for any ordered column: numbers, texts, dates and
times (a date is its midnight in UTC beside a time), or a type of your own with `PartialOrd`. `validate::Comparable<B>` lets
it be compared with a bound of another type. A NULL or a blank text is `blank`, unless `allow_nil` or `allow_blank` is given.
Types that have no order between them do not compile.

`acceptance` (Rails `validates_acceptance_of`) passes `true` and `"1"`, and NULL unless `allow_nil = false`;
`acceptance(accept = "I agree.")` or `accept = ["yes", "1"]` names the values. A box that is not stored is a
`#[transient]` field.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "xf_people")]
# pub struct Person {
#     pub id: Id<Person>,
#[validate(numericality(greater_than = 17, less_than = 120, allow_nil))]
pub age: Option<i32>,
#[validate(comparison(greater_than = |d| d.get(Person::starts_on).unwrap_or_default()), allow_nil)]
pub ends_on: Option<chrono::NaiveDate>,
#     pub starts_on: Option<chrono::NaiveDate>,
#[validate(acceptance(message = "must be ticked"))]
pub terms: Option<bool>,
# }
```

Errors are listed in declaration order, as Rails lists them: a required `belongs_to` first (`Writer must exist`), then
the rules of the fields from the top down, a `uniqueness` failure where its rule stands. A required column nothing set
is reported last (`Slug can't be blank`), beside the other failures. It is looked at just before the `INSERT`, so a
`before_validation`, `before_save` or `before_create` callback may set it. `errors.details()` and `errors.full_messages()` therefore
match Rails' `errors.details` and `errors.full_messages` entry for entry. A `belongs_to(.., required)` whose key is
implicit (`owner_id`) is checked; its text is `must exist`, as Rails' `required`
(`validates_presence_of`, `message: :required`).

`loco-orm/tests/suite_k/grp_xf_z1/xf_validations.rs` runs this page on SQLite and Postgres.

## 533. Callback order, `prepend`, and halting

Rails keeps `before_save`, `around_save` and `after_save` in one list. A callback runs where it stands in it:
`before`s front to back, an `around` nests everything behind it, `after`s back to front. Loco's `Chain` keeps
that list per event (save, create, update, destroy), so a `before_save` written after an `around_save` runs
after its before half, and an `around_save` written between two `after_save`s places its after half between
them. Every `after_*` is registered at the front of its list, as Rails does (`ActiveModel::Callbacks`
forces `prepend: true` on them): they still run in the order written, and an `after_*(prepend: true)` is
the same as without.

`before_save(prepend: true)` is `chain.prepend(|c| { c.before_save(..); })`: what the closure registers goes in
front of everything registered so far, in the order written inside it. Two Rails statements are two `prepend`
calls, the later one in front. `before_validation`, `validate`, `before_*`, `around_*` are what it moves;
`after_commit` keeps `after_commit_prepend`.

A callback that fails with `Error::aborted` is Rails' `throw(:abort)`: the write is `Err` (Rails answers
`false`; the bang forms raise). Its message is `RecordNotSaved`'s, "Failed to save the record". A halt in
`before_validation` or `after_validation` is `Error::Validation` with no errors ("Validation failed: ", Rails'
`RecordInvalid`). `update_columns(.., touch: true)` is `.change()..update_columns_touching(Stamps::now())`
(`Stamps::at(time)` for `touch: { time: }`, `.and(Post::written_on)` for `touch: :written_on`).
`update_columns` is `.change()..no_touch().update_all().on(db)`: no callbacks, no validation, no
`updated_at`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::{Callbacks, Chain, Op};
# fn demo(chain: &mut Chain<Author>) {
chain
    .before_save(|_| Ok(()))
    .around_save(|_| Ok(Box::new(|_| Ok(()))))
    // before_save :first, prepend: true
    .prepend(|c| {
        c.before_save(|_| Ok(()));
    });
# }
```

An `around_*` callback returns its after half, a `Finish` that takes `Option<&M>`: the stored row on the way
out of a write that went through, `None` when an inner `before_*` halted or failed after the around began (Rails'
`yield` returns and the code after it goes on). The halted write is still the `Err`; the after halves of the
arounds that began run innermost first.

## 535. Numericality order, `in_range`, and `when` / `unless` on a field

`numericality` files its errors in Rails' order whatever order the options are written in: the comparisons (`greater_than`,
`greater_than_or_equal_to`, `equal_to`, `less_than`, `less_than_or_equal_to`, `other_than`), then `odd` / `even`, then `in`.
`numericality(in_range = 1..=5)` is Rails' `in: 1..5`: one error `in` ("must be in 1..5"); `in` is a keyword, so the option is
`in_range`; `1..5` is Rails' `1...5`. `#[validate(presence, when = f)]` / `unless = f` is `if:` / `unless:`:
`f: fn(&Draft<Self>) -> bool` gates every rule of the field (`if` is a keyword too).

## 542. Saved changes, inherited and skipped callbacks, destroy order

**Saved changes.** `after_create_changes`, `after_update_changes` and `after_save_changes` take a second argument, the
`SavedChanges` of the write (Rails `saved_change_to_<attr>?`, `saved_change_to_<attr>`, `attribute_before_last_save`,
`saved_changes.keys`): `saved.changed(Widget::qty)`, `saved.change(Widget::qty)` (`Some((before, after))`),
`saved.before(Widget::qty)`, `saved.columns()`, `saved.any()`, `saved.created()`. A create compares every column with nil, an
update the stored row with the row after the write. They run at the place they were registered among `after_save`.
Inside `before_*` a callback reads the value a write leaves with `Draft::current(col)` (the set value, else the stored one);
`Draft::get` answers only what the write sets.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "xi_widgets", callbacks)]
# pub struct Widget { pub id: Id<Widget>, pub qty: i64 }
# fn audit<A, B>(_: Id<Widget>, _: A, _: B) {}
# impl Callbacks for Widget { fn callbacks(chain: &mut Chain<Self>) {
chain.after_save_changes(|row, saved| {
    if let Some((was, now)) = saved.change(Widget::qty) { audit(row.id, was, now); }
    Ok(())
});
# } }
```

**Named, inherited and skipped callbacks.** `chain.name(Point::BeforeSave, "audit")` names the callback registered last at that
point (Rails `before_save :audit`). A single-table-inheritance subtype takes its base's callbacks with `chain.inherit::<Base>()`,
called first in its `callbacks`: they run in the base's order on the subtype's row read as the base's (`becomes`), then the
subtype's own. `chain.skip_callback(Point::BeforeSave, "audit")` switches one inherited callback off, as Rails'
`skip_callback :save, :before, :audit`; skipping what was not inherited panics when the chain is built. A subtype that does not
call `inherit` has only its own callbacks (Rails inherits implicitly; here it is one explicit line). Callbacks that build children
and `after_build` are not inherited.

**Destroy order.** `dependent: :destroy` children go before the owner's own `before_destroy` callbacks, as in Rails when the
association is declared first; a callback that halts takes them back. `chain.destroy_hooks_before_dependents()` puts the hooks
first (Rails `before_destroy ..., prepend: true`).

`loco-orm/tests/suite_k/grp_xf_z1/xi_callback_inherit.rs` and `xi_callback_order.rs` run this page on SQLite and Postgres; the corpus app
`callbackscope` (21 steps) diffs it against ActiveRecord.

## 544. Rollback callbacks run once per row

A row written several times in a transaction (created, updated, destroyed) that rolls back gets its `after_rollback` callbacks once, with the action of its whole life in the transaction: created and updated is a create, created and destroyed is a destroy (Rails `unique_records`). Rows run in the order they were first written, for commit and rollback alike. `loco-orm-corpus/apps/txcallbacksx2` matches ActiveRecord on SQLite and PostgreSQL.

## 546. Callback order that follows declaration order

In Rails `has_many :tasks, dependent: :destroy` and `accepts_nested_attributes_for :tasks` register callbacks
(a `before_destroy` and an `after_create` / `after_update` autosave) at the line the association is declared, so a
callback written above or below it runs before or after the nested saves and the cascade. A Loco chain says where with two
markers; the default (no marker) puts the cascade before every `before_destroy`.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "xe_projects", callbacks, params)]
# #[has_many(tasks: Task, foreign_key = project_id, dependent = delete, nested(allow_destroy))]
# pub struct Project { pub id: Id<Project>, pub name: String }
# #[model(table_name = "xe_tasks", params)]
# pub struct Task { pub id: Id<Task>, pub project_id: i64, pub title: String }
impl Callbacks for Project {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .autosave(Project::tasks)   // nested entries are saved here, before the callbacks below
            .dependents()               // `dependent` cascades run here, before the before_destroy below
            .after_create(|p| { /* sees the saved tasks */ Ok(()) })
            .before_destroy(|p| { /* sees the tasks gone */ Ok(()) });
    }
}
```

A destroy that does not delete its row (a callback halted it, or the `DELETE` failed) runs neither. A destroy queues its own `after_commit` / `after_rollback` before the ones of the records it destroys with it, as Rails does
(the parent joins the transaction when its destroy starts), so `parent.commit` runs before `child.commit`.
`tests/suite_f/grp_xc_xe/xe_callback_order.rs` runs it on SQLite and PostgreSQL; the corpus app `workflow` runs the same shapes against ActiveRecord.

## 551. Message catalogs: formats, `%{value}`, `%{model}`, scopes and plural names

The typed `Messages` catalog reads like Rails' I18n tree, one `Messages` per locale (`Locales` holds them and the fallback
chain). Corpus app `i18nerr2` diffs 18 steps of it against ActiveRecord on `activerecord.errors.*`, `errors.*` and
`activerecord.attributes` / `activerecord.models` keys.

```rust
# use loco_orm::prelude::*;
# use loco_orm::error::ErrorKind;
# use loco_orm::messages::Messages;
# fn main() {}
# #[model(table_name = "xi_posts")]
# pub struct Post { pub id: Id<Post>, #[validate(presence)] pub title: String }
# fn run() {
# let post = Post::new();
let m = Messages::new()
    .format("%{message} (%{attribute})")                           // errors.format
    .model_format::<Post>("%{attribute}: %{message}")              // activerecord.errors.models.post.format
    .attribute_format(Post::title, "!! %{message}")                // ...post.attributes.title.format
    .customize_full_message()                                      // ActiveModel::Error.i18n_customize_full_message = true
    .global_attribute_message(Post::title, &ErrorKind::Blank, "G") // errors.attributes.title.blank
    .model_name_forms::<Post>("Article", "Articles")               // activerecord.models.post: {one:, other:}
    .message(&ErrorKind::TooShort { count: 0 }, "%{attribute} of %{model} needs %{count}+ (got %{value})");
let errors = m.translate::<Post>(&post.validate().unwrap_err());
let lines = m.full_messages::<Post>(&errors);                      // errors.full_messages under the formats
m.human_model_name_count::<Post>(2);                               // Post.model_name.human(count: 2)
m.human_attribute::<Post>("author_name", Some("Fallback"));        // human_attribute_name("author_name", default: ..)
# }
```

- **Order of scopes** (Rails' `generate_message` keys): for the model and then each model it inherits from (`inherits::<Child, Parent>()`,
  `lookup_ancestors`) the attribute's entry, then the model's; then `activerecord.errors.messages` (`message`), then
  `errors.attributes.<attr>` (`global_attribute_message`), then `errors.messages` (`default_message`), then the built-in text.
- **`%{value}`** is the refused value as text (`""` for NULL). Every `#[validate]` rule records it; `translate_with_values` takes the
  caller's. **`%{model}`** is `model_name.human` (the `one` form). A rule's own `message = ".."` is interpolated too.
- **Formats.** `errors.format` always applies; the model and attribute formats only after `customize_full_message()`, as Rails
  leaves `i18n_customize_full_message` off by default. `full_messages` of an error on `base` is the message alone.
  `Messages::full_message_at::<M>(name, message)` writes one sentence, and the names, messages and formats of `#[transient]` fields count too.
- `model_name.human(count:)` picks `one` for 1 and `other` otherwise; a plain `model_name` string serves every count.
- `record_invalid("Not saved: %{errors}")` fills `%{errors}` with the full messages (`record_invalid_message_of::<M>` writes them under the
  catalog's names and formats).
- `#[validate(inclusion = ["draft", "live"])]` takes a list of string literals on a `String` column (Rails `in: %w[draft live]`), a list of
  numbers on a number column, or any expression that is a list.

A typed-API difference, intentional: Rails finds `lookup_ancestors` from the class tree, here a single-table-inheritance subtype lists
its base once in the catalog (`inherits`).

`loco-orm/tests/suite_k/grp_xf_z1/xi_i18n_messages.rs` runs this page on SQLite and Postgres.

## 552. Errors as objects

`errors.add` in Rails returns an `ActiveModel::Error`, and `errors` is a list of them. `ValidationError` is that object:

```rust
# use loco_orm::prelude::*;
# use loco_orm::error::{ErrorFilter, ErrorKind, ValidationError, ValidationErrors};
# fn main() {}
# #[model(table_name = "xi_posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# fn run() {
let mut errors = ValidationErrors::new();
errors.push(ValidationError::new(Post::title, ErrorKind::TooLong { count: 5 }));
errors.push(ValidationError::new(Post::title, ErrorKind::Named("odd")).with_message("is odd"));  // a type of your own
for error in errors.objects() {
    error.attribute(); error.kind(); error.options(); error.details(); error.message(); error.full_message();
}
errors.matching(&ErrorFilter::on(Post::title).code("too_long").option("count", 5));   // errors.where(:title, :too_long, count: 5)
errors.delete_matching(&ErrorFilter::on(Post::title).code("odd"));                    // errors.delete(:title, :odd)
errors.added(&ValidationError::new(Post::title, ErrorKind::TooLong { count: 5 }));    // errors.added?(:title, :too_long, count: 5)
errors.group_by_attribute();
errors.to_json(); errors.to_json_full(); errors.details_json();                       // as_json, as_json(full_messages: true), details
# }
```

`Named("odd")` without a message or a catalog entry reads `Translation missing: ..`, as in Rails. An error does not hold its
record (`error.base`). `Messages::try_human_attribute` answers `Error::MissingTranslation` for a name the catalog does not
have (Rails' `raise_on_missing_translations`). The errors of a refused create do hold the record, as a draft: `errors.record::<Post>()`.

## 553. Commit callback order: `run_after_transaction_callbacks_in_order_defined`

`after_commit` and `after_rollback` callbacks of one event run in the order they were written, as in a new Rails 8.1 app (`load_defaults 7.1` sets `run_after_transaction_callbacks_in_order_defined = true`); `after_commit_prepend` still puts one first. `ConnectOptions::new(url).run_after_transaction_callbacks_in_order_defined(false)` (or `db.set_run_after_transaction_callbacks_in_order_defined(false)`) gives ActiveRecord's own reverse order for every model of the pool; a chain's `commit_in_definition_order()` / `commit_in_reverse_order()` decides for one model and wins. `loco-orm-corpus/apps/txcallbacksx2` and `txcallbacks` match ActiveRecord with the setting true on both sides.

## 559. An around callback that does not yield, and when a parent is touched

`around_save`, `around_create`, `around_update` and `around_destroy` have `_or_skip` forms (`around_save_or_skip`,
`around_create_or_skip`, `around_update_or_skip`, `around_destroy_or_skip`) whose callback returns
`Yield::Run(after)` (what `around_*` does) or `Yield::Skip(after)`: Rails' `blk.call unless x`. A skip leaves the callbacks
after it and the statement out, still runs its own after half and the outer ones (with no row), and ends the write as a halt
does not halt: nothing is written, the after halves and `after_save` / `after_destroy` still run on the stored row, an
`around_save` makes the update `false` (`Aborted`) while an `around_update` leaves it a success, and a destroy is
`NotDestroyed` with the row kept. A create has no record before its INSERT (the key is assigned by it), so a skipped create
runs the after halves only and ends as a halt (`Aborted`).

```rust
# use loco_orm::{prelude::*, Callbacks, Chain, Finish, Yield};
# fn main() {}
# #[model(table_name = "skip_notes", callbacks)]
# pub struct Note { pub id: Id<Note>, pub title: Option<String> }
impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.around_save_or_skip(|d| {
            let finish: Finish<Note> = Box::new(|_row| Ok(()));
            Ok(if d.get(Note::title).unwrap_or_default() == "skip" { Yield::Skip(finish) } else { Yield::Run(finish) })
        });
    }
}
```

`belongs_to .. touch` is Rails' `after_create` / `after_update` / `after_destroy` / `after_touch` callback, declared before the
model's own, with the parent's `touch_later` sent at the commit. So the model's own `after_*` and `after_touch` callbacks run
first, then the parent's `after_touch` (and its parent's), and a parent the running delete is destroying (the `dependent` cascade
that reached this child) is not touched at all.

## 570. `allow_nil`, `allow_blank` and `strict` beside the rules of a field

Rails' `validates :nick, length: { minimum: 3 }, allow_blank: true, strict: true` is `#[validate(length(minimum = 3), allow_blank, strict)]`:

- `allow_nil`: a NULL value is checked by no rule of the field (`""` and `" "` still are); `allow_blank`: NULL, `""` and whitespace are not. Either one
  gates every rule of the field, `uniqueness` included (a blank email is never a duplicate), and combines with `when` / `unless` and `on`.
- `strict`: a rule of the field that fails is not collected but raised: a write answers `Error::StrictValidation { message, errors }` (label
  `strict_validation`, Rails `ActiveModel::StrictValidationFailed`), `message` the full message of the first strict failure (`Name can't be blank`)
  and nothing is written. `validate()` still answers the errors; `errors.strict_failure()` is `Some(message)` when a strict rule failed.
  `record.validate().map_err(ValidationErrors::into_error)?` is Rails' `validate!`: it gives the same error a write gives.
- `strict = MyError` (Rails `strict: MyError`) raises an error of your own: `MyError` is a function, or a tuple struct, of the full message
  whose result is a `std::error::Error`. The write answers `Error::StrictCustom { error, errors }` (label `strict_custom`), and
  `error.downcast_ref::<MyError>()` is yours.

**Without `allow_nil` a rule sees NULL as Rails sees `nil`.** `length` fails for `is` and `minimum` (`minimum = 0` too) and passes for `maximum`
alone (`allow_nil = false` or `allow_blank = false` makes that fail as well); `range` and `comparison` report `blank`, `numericality` reports `not_a_number`,
`inclusion` reports `inclusion`, and `format` matches the empty text. A nullable column that may stay empty says `allow_nil`. `email`, `url`, `uuid` and `custom` pass NULL. A column whose value only the database knows
(an SQL expression, or an unset column with `#[column(default)]`) is not taken for NULL.

**The options may also stand in one rule's own list**, where they win over the ones beside it: `allow_nil`, `allow_blank`, `strict`, `on = ..`,
`except_on = ..` (the contexts the rule does not run in), `when = f`, `unless = f`. The flags take `= true` or `= false`, and `presence = false`
turns a rule off. `when`, `unless`, a rule's bound and its `message` may be functions, by path or as a closure over the draft or nothing:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "xv_members")]
# pub struct Member {
#     pub id: Id<Member>,
#[validate(presence(on = create), length(minimum = 3, allow_nil = false), allow_blank)] pub nick: Option<String>,
#[validate(length(within = 2..=20, too_short = "%{count} at least", when = |d| d.is_set(Member::nick)))] pub name: String,
#[validate(length(maximum = |d| if d.get(Member::nick).is_some() { 20 } else { 80 }, message = || "too much".to_owned()))]
pub bio: String,
# }
```

`length` takes `minimum`, `maximum`, `is` and `within` (any range), and the texts `too_short`, `too_long`, `wrong_length` or one `message`. It
reports every bound that is broken, and measures an integer by its digits. `message = |draft, data| ..` is also told the attribute and the value
(`loco_orm::validate::MessageData`).

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "xi_vo_members")]
# pub struct Member {
#     pub id: Id<Member>,
#[validate(length(minimum = 3), allow_blank)]       pub nick: Option<String>,
#[validate(presence, strict)]                    pub code: Option<String>,
# }
# async fn run(db: Db) {
match Member::new().create().on(&db).await { Err(Error::StrictValidation { message, .. }) => { /* "Code can't be blank" */ } _ => {} }
# }
```

Not mirrored: Rails runs a model's validators in the order of the
class body, here the field rules in field order, then the model-level `validate = f` in the order written, then the relation checks.
`loco-orm/tests/suite_k/grp_xf_z1/xi_validate_options.rs` runs this on SQLite and Postgres; the corpus app `validatesx3` (11 steps) diffs it, `validates_with`
(`validate = f`), custom contexts, `errors.add` forms, `validates_associated`, `errors.delete` / `merge` and revalidating against ActiveRecord.

## 594. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Errors**

| Name | What it is |
|---|---|
| `AssignmentError` | An error assigning one multiparameter attribute (Rails `AttributeAssignmentError`). |
| `BulkMethod` | Which bulk write a Deprecation is about (Rails' `insert_all`, `insert_all!`, `upsert_all`). |
| `Deprecation` | What `ActiveRecord.deprecator` reports: a use that still works but that Rails is removing (not the deprecated-association channel, which is `Error::DeprecatedAssociation`). |
| `MultiparameterErrors` | The errors of one assignment (Rails `MultiparameterAssignmentErrors`). |
| `Warning` | One warning a statement raised. |
| `added_message` | Rails `errors.added?(:title, "custom text")`: a failure on `column` with exactly that message. |
| `connection_not_defined_text` | Rails' message of `ConnectionNotDefined` (`connection_handler.rb:216-229`): the selector names the shard unless it is `default`, the role unless it is `writing` |
| `connection_pool` | The pool a database error's statement ran on (Rails `StatementInvalid#connection_pool`), comparable with Db::pool_id. |
| `delete_kind` | Rails `errors.delete(:title, :blank)`: remove the failures on `column` of `kind` (`kind` as `added?` compares it, count included); the messages that went. |
| `details_valued` | `details` with the refused value, where the rule recorded one (`uniqueness` does): Rails' `errors.details` entries `{error: :taken, value: "ann@example.com"}`. |
| `full_messages_for` | Rails `errors.full_messages_for(:title)`. |
| `in_pool` | Record the pool a database error came from, unless one is already named. |
| `into_error` | Wrap these errors as crate::Error::MultiparameterAssignment. |
| `mark_last_explicit` | The entry just filed carries a message the rule or caller wrote. |
| `not_found_where` | A row that had to exist does not, under a relation's conditions (Rails `find_by!`, `first!`, `take!`, `sole`: `Couldn't find Book with WHERE ..`). |
| `of_kind` | On `ValidationErrors`, Rails `errors.of_kind?(:title, :too_long)`: a failure of that type on the column, whatever its options. On one error, the same failure under another kind, its message unchanged (Rails `errors.import(error, type: :invalid)`). |
| `with_last_value` | Give the entry just added the value that was refused (Rails `errors.add(.., value: v)`; `errors.details` shows it). |
