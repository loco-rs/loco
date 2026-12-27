# Associations and loading

Associations beyond the basics: through and nested through, scopes on links, polymorphic references, preloading, eager loading, strict loading, collections and their writers.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [14. Eager loading](#14-eager-loading)
- [40. Through, nested joins, grouping over a join](#40-through-nested-joins-grouping-over-a-join)
- [42. A has_one through a polymorphic join](#42-a-has_one-through-a-polymorphic-join)
- [43. Association scopes, many-to-many, dependent through, nested through](#43-association-scopes-many-to-many-dependent-through-nested-through)
- [44. Dependents and counter caches across a relation](#44-dependents-and-counter-caches-across-a-relation)
- [46. Preloading through a has_one, and a missing owner](#46-preloading-through-a-has_one-and-a-missing-owner)
- [48. Reading the other side without a query: inverse_of](#48-reading-the-other-side-without-a-query-inverse_of)
- [49. Association writers](#49-association-writers)
- [52. Collection operations: reading, batching, a loaded collection](#52-collection-operations-reading-batching-a-loaded-collection)
- [57. Association scopes: limits, joins and the owner](#57-association-scopes-limits-joins-and-the-owner)
- [58. Singular writers: reload, build and habtm assignment](#58-singular-writers-reload-build-and-habtm-assignment)
- [61. Single-table inheritance, second pass: associations, `widen`, bulk writes](#61-single-table-inheritance-second-pass-associations-widen-bulk-writes)
- [63. Collection writes and many-to-many](#63-collection-writes-and-many-to-many)
- [66. Deprecated associations, scoping blocks and events](#66-deprecated-associations-scoping-blocks-and-events)
- [70. Autosave graphs: collections, stored children, unsaved parents](#70-autosave-graphs-collections-stored-children-unsaved-parents)
- [74. `belongs_to` with `dependent`, and preloads over many keys](#74-belongs_to-with-dependent-and-preloads-over-many-keys)
- [78. `eager_load`: one JOINed statement](#78-eager_load-one-joined-statement)
- [80. `destroy` on a has_many collection](#80-destroy-on-a-has_many-collection)
- [82. Through collections: the key a join row stores, and a scope over a default scope](#82-through-collections-the-key-a-join-row-stores-and-a-scope-over-a-default-scope)
- [85. Counting and listing over an eager load](#85-counting-and-listing-over-an-eager-load)
- [86. A delete with dependents is all or nothing](#86-a-delete-with-dependents-is-all-or-nothing)
- [87. Preloading rows you already hold](#87-preloading-rows-you-already-hold)
- [88. Bulk writes through a relation, `record_timestamps`, and shared parents](#88-bulk-writes-through-a-relation-record_timestamps-and-shared-parents)
- [90. Dependent cascades that come back, and batches with a bound](#90-dependent-cascades-that-come-back-and-batches-with-a-bound)
- [91. An explicit lock version, `touch` on a polymorphic reference, stamps before hooks](#91-an-explicit-lock-version-touch-on-a-polymorphic-reference-stamps-before-hooks)
- [96. A through writer reads its link with the link's scope](#96-a-through-writer-reads-its-link-with-the-links-scope)
- [99. Counters on a polymorphic reference, merged `from` and aliased joins](#99-counters-on-a-polymorphic-reference-merged-from-and-aliased-joins)
- [104. A relation scope that removes the default scope](#104-a-relation-scope-that-removes-the-default-scope)
- [105. A through that keeps a count, writes a polymorphic source, and unscopes](#105-a-through-that-keeps-a-count-writes-a-polymorphic-source-and-unscopes)
- [107. Preloading rows you already hold, and what a preloader here does not do](#107-preloading-rows-you-already-hold-and-what-a-preloader-here-does-not-do)
- [109. A preloader over rows you hold, and an optional polymorphic reference](#109-a-preloader-over-rows-you-hold-and-an-optional-polymorphic-reference)
- [114. A table read twice by `eager_load`, and joins inside relation scopes](#114-a-table-read-twice-by-eager_load-and-joins-inside-relation-scopes)
- [122. Nested habtm, `set_ids` in the update, polymorphic columns, aggregates](#122-nested-habtm-set_ids-in-the-update-polymorphic-columns-aggregates)
- [127. `disable_joins`: a `through` read one statement per link](#127-disable_joins-a-through-read-one-statement-per-link)
- [133. Composite keys end to end: key order and `through` writers](#133-composite-keys-end-to-end-key-order-and-through-writers)
- [135. Partial records, a common table or a select read as the model's table, loaded `pluck`](#135-partial-records-a-common-table-or-a-select-read-as-the-models-table-loaded-pluck)
- [136. Eager loading and preload statement shape](#136-eager-loading-and-preload-statement-shape)
- [140. Association writers over a held target](#140-association-writers-over-a-held-target)
- [145. Reading a graph before it is saved](#145-reading-a-graph-before-it-is-saved)
- [147. `dependent = restrict_with_error`](#147-dependent--restrict_with_error)
- [148. A scope on one link of a `through`](#148-a-scope-on-one-link-of-a-through)
- [154. Unsaved records, translated names, and `belongs_to default:`](#154-unsaved-records-translated-names-and-belongs_to-default)
- [156. A morph over a string id column (`id_text`)](#156-a-morph-over-a-string-id-column-id_text)
- [157. Preloading over rows that already carry the relation (`Row`)](#157-preloading-over-rows-that-already-carry-the-relation-row)
- [158. Nested attributes through `create_with` (`Query::create_with_nested`)](#158-nested-attributes-through-create_with-querycreate_with_nested)
- [159. Reading a built row (`Built::read`)](#159-reading-a-built-row-builtread)
- [161. Naming the second visit of an eager-loaded table (`reads_alias`)](#161-naming-the-second-visit-of-an-eager-loaded-table-reads_alias)
- [162. A polymorphic reference's changes](#162-a-polymorphic-references-changes)
- [163. Through relations: a link-table filter and `inverse_of`](#163-through-relations-a-link-table-filter-and-inverse_of)
- [164. Reporting `build` of a deprecated association (`build_on`)](#164-reporting-build-of-a-deprecated-association-build_on)
- [168. An extra value beside each record, with `eager_load`](#168-an-extra-value-beside-each-record-with-eager_load)
- [176. Reference: batches, loaded rows, aliased joins and query flags](#176-reference-batches-loaded-rows-aliased-joins-and-query-flags)
- [197. Preloading a scope that reads the owner](#197-preloading-a-scope-that-reads-the-owner)
- [220. Collections of an unsaved owner](#220-collections-of-an-unsaved-owner)
- [350. Composite `through`: `dependent = nullify` and a singular `set`](#350-composite-through-dependent--nullify-and-a-singular-set)
- [352. `limit_per_parent`: the first `n` rows of each parent in one preload](#352-limit_per_parent-the-first-n-rows-of-each-parent-in-one-preload)
- [353. `strict_loading`: rows that refuse a lazy association query](#353-strict_loading-rows-that-refuse-a-lazy-association-query)
- [356. `default_eager_load`: the association comes from the scope's own join](#356-default_eager_load-the-association-comes-from-the-scopes-own-join)
- [357. `count_for`, a filtered `with_count` and a nested `with_count`](#357-count_for-a-filtered-with_count-and-a-nested-with_count)
- [358. `strict_loading!(mode: :n_plus_one_only)`, and the mark reaching nested includes](#358-strict_loadingmode-n_plus_one_only-and-the-mark-reaching-nested-includes)
- [420. `unscope(:group)` on a grouped query, and a relation scope that groups](#420-unscopegroup-on-a-grouped-query-and-a-relation-scope-that-groups)
- [421. A scoped link read twice by a `through` chain](#421-a-scoped-link-read-twice-by-a-through-chain)
- [427. A counter cache over a composite foreign key](#427-a-counter-cache-over-a-composite-foreign-key)
- [539. `dependent = delete` on a polymorphic reference](#539-dependent--delete-on-a-polymorphic-reference)
- [550. Polymorphic `has_many` on a single-table-inheritance subtype](#550-polymorphic-has_many-on-a-single-table-inheritance-subtype)
- [549. `has_many :through` writes and `source_type` as Rails](#549-has_many-through-writes-and-source_type-as-rails)
- [524. Association corpus findings: guild, estate, archive](#524-association-corpus-findings-guild-estate-archive)
- [527. Association extensions through the proxy, `size` of any collection](#527-association-extensions-through-the-proxy-size-of-any-collection)
- [556. `reload` keeps strict loading](#556-reload-keeps-strict-loading)
- [560. Turning strict loading off, and `strict_loading_mode`](#560-turning-strict-loading-off-and-strict_loading_mode)
- [567. `counter_cache` with `touch` touches in the counter's `UPDATE`](#567-counter_cache-with-touch-touches-in-the-counters-update)
- [569. A `has_one` dependent acts only on a row that exists](#569-a-has_one-dependent-acts-only-on-a-row-that-exists)
- [585. `strict_loading = false`, the mode predicates and the violation message](#585-strict_loading--false-the-mode-predicates-and-the-violation-message)
- [587. `references` and `eager_loading?`: a `includes(..)` that the query names becomes a join](#587-references-and-eager_loading-a-includes-that-the-query-names-becomes-a-join)
- [588. Raw SQL text in order, joins and `from`](#588-raw-sql-text-in-order-joins-and-from)
- [597. Reference: the remaining public names](#597-reference-the-remaining-public-names)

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
let books = Book::query().includes(Book::author).limit(10).all().on(db).await?;    // 2 statements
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
    .includes(Book::author)
    .includes(Book::reviews
        .filter(Review::state.eq(ReviewState::Published))
        .order(Review::created_at.desc())
        .includes(Review::customer))
    .all().on(db).await?;

for book in &books {
    for review in book.reviews() {
        println!("  {} by {}", review.rating, review.customer().email);
    }
}
# Ok(()) }
```

The newest `n` rows of each parent come in one statement with `limit_per_parent` ([section 352](#352-limit_per_parent-the-first-n-rows-of-each-parent-in-one-preload)), and a child count loads with the parent through `with_count` ([section 357](#357-count_for-a-filtered-with_count-and-a-nested-with_count)); a counter cache (`counter_cache`) keeps the count on the parent.

Rails has three methods — `includes`, `preload`, `eager_load` — because it can load
either with separate queries or with one big `LEFT OUTER JOIN`, and `includes`
picks. In Loco `includes` sends an extra statement per relation (one per link of a `through`), unless
the query refers to the relation's table without joining it ([section 587](#587-references-and-eager_loading-a-includes-that-the-query-names-becomes-a-join));
`eager_load` always reads the join ([section 78](#78-eager_load-one-joined-statement)). `joins` and a
condition such as `any` are for filtering, `includes` is for loading, and combining them is the answer
to "filter by one thing, load another":

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let authors = Author::query()
    .filter(Author::books.any(Book::out_of_print.eq(true)))
    .includes(Author::books)          // all of each author's books, not only the matching ones
    .all().on(db).await?;
# let _ = authors;
# Ok(()) }
```

Rows you already hold can be loaded after the fact. `Query::preload_onto(rows).on(db)` is Rails'
`ActiveRecord::Associations::Preloader`: it loads what the query names onto rows already in hand
(`count_for` and `count_for_keyed`, [section 357](#357-count_for-a-filtered-with_count-and-a-nested-with_count), answer the count of each parent).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, books: Vec<Book>) -> Result<()> {
let loaded = Book::query().includes(Book::author).preload_onto(books).on(db).await?;   // loaded books
# let _ = loaded;
# Ok(()) }
```

Implicit lazy loading is not provided, so the N+1 that `strict_loading` guards against cannot be
written by accident: a relation that was not named in `includes` has no accessor. For code that still
calls `related(..)` on a loaded row, the strict mark ([section 353](#353-strict_loading-rows-that-refuse-a-lazy-association-query)) turns that call into an
`Error::StrictLoading`. Taking the loaded type (below) in a function's signature makes the caller load.

The loaded row has a name, for function signatures: `book::With<(book::author,)>`
is what `Book::query().includes(Book::author)` yields, and
`book::With<(book::author, book::reviews)>` what two `includes` calls yield. A nested
or filtered load is spelled with `Include`, the same value `Book::reviews.includes(..)`
builds: `book::With<(Include<book::reviews, (Include<review::customer>, ())>,)>`.

## 40. Through, nested joins, grouping over a join

A `through` relation reaches across a join model; `joins` follows every link, and
`joins(A::b).joins(B::c)` chains. `group` takes a column of any joined table, and a
grouped select can ask `exists` whether a group survives its `HAVING`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# #[model(table_name = "g40_shops")]
# #[has_many(items: Item, dependent = delete_all)]
# #[has_many(sales: Sale, through = items, source = sales)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "g40_items")]
# #[belongs_to(shop: Shop)]
# #[has_many(sales: Sale)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# #[model(table_name = "g40_sales")]
# #[belongs_to(item: Item)]
# pub struct Sale { pub id: Id<Sale>, pub item_id: Id<Item>, pub amount: i64 }
# async fn guide_through(db: &Db) -> Result<()> {
// Every sale of a shop, without naming the items.
let sales_of_north = Shop::query()
    .joins(Shop::sales)
    .filter(Shop::name.eq("North"))
    .select(Sale::amount)
    .all().on(db)
    .await?;
// The same chain written link by link, and grouped by a joined column.
let per_item: Vec<(String, i64)> = Shop::query()
    .joins(Shop::items)
    .joins(Item::sales)
    .group(Item::name)
    .select((Item::name, count()))
    .all().on(db)
    .await?;
// Is any item sold more than twice?
let busy = Item::query()
    .joins(Item::sales)
    .group(Item::name)
    .having(count().gt(2))
    .select((Item::name, count()))
    .exists().on(db)
    .await?;
# let _ = (sales_of_north, per_item, busy);
# Ok(()) }
```

## 42. A has_one through a polymorphic join

`has_one … through` takes `source_type` like `has_many` does: the join model's
polymorphic reference is read as one declared target, and `related`, `joins`, `exists`
and `.includes` all follow it.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g41_members")]
# pub struct Member { pub id: Id<Member>, pub name: String }
# #[model(table_name = "g41_banners")]
# pub struct Banner { pub id: Id<Banner>, pub label: String }
# #[model(table_name = "g41_clubs")]
# #[has_one(sponsor: Sponsor)]
# #[has_one(sponsored_member: Member, through = sponsor, source = sponsorable, source_type = Member)]
# #[has_one(sponsored_banner: Banner, through = sponsor, source = sponsorable, source_type = Banner)]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table_name = "g41_sponsors")]
# #[belongs_to(club: Club)]
# pub struct Sponsor {
#     pub id: Id<Sponsor>,
#     pub club_id: Id<Club>,
#     #[polymorphic(Member, Banner)]
#     pub sponsorable: Sponsorable,
# }
# async fn guide_has_one_through_source_type(db: &Db, club: &Club) -> Result<()> {
// The member behind the club's sponsor, never a banner.
let member = club.related(Club::sponsored_member).first().on(db).await?;
// Clubs sponsored by a banner, and the preload of the member.
let banner_clubs = Club::filter(Club::sponsored_banner.exists()).all().on(db).await?;
let clubs = Club::query().includes(Club::sponsored_member).all().on(db).await?;
# let _ = (member, banner_clubs, clubs);
# Ok(()) }
```

## 43. Association scopes, many-to-many, dependent through, nested through

A relation can carry a typed scope. It is a closure or a named function over the target's query,
and it applies wherever the relation is read: `related`, `.includes`, `joins` (in the `ON`),
`exists` and `dependent`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g43_authors")]
# #[has_many(posts: Post)]
# #[has_many(live_posts: Post, scope = Post::only_live)]
# #[has_many(recent_posts: Post, scope = |q| q.order(Post::id.desc()))]
# #[has_many(taggings: Tagging, through = posts, source = taggings)]
# #[has_many(tags: Tag, through = posts, source = tags)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "g43_posts")]
# #[belongs_to(author: Author)]
# #[has_many(taggings: Tagging, as = taggable)]
# #[has_many(tags: Tag, through = taggings, source = tag)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub live: bool }
# impl Post { pub fn only_live(q: Query<Self>) -> Query<Self> { q.filter(Post::live.eq(true)) } }
# #[model(table_name = "g43_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table_name = "g43_taggings")]
# #[belongs_to(tag: Tag)]
# pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Id<Tag>,
#     #[polymorphic(Post)]
#     pub taggable: Taggable,
# }
# async fn guide_scopes(db: &Db, ann: &Author) -> Result<()> {
let live = ann.related(Author::live_posts).all().on(db).await?;
let authors = Author::query().includes(Author::recent_posts).all().on(db).await?;
// A left join keeps authors with no live post: the scope is in the `ON`.
let any_live: Vec<String> = Author::query().left_joins(Author::live_posts).select(Author::name).all().on(db).await?;
// A `through` over a `through` over a polymorphic `as`: one statement.
let tags = ann.related(Author::tags).all().on(db).await?;
let cooking = Author::query().joins(Author::tags).filter(Tag::name.eq("cooking")).all().on(db).await?;
# let _ = (live, authors, any_live, tags, cooking);
# Ok(()) }
```

`has_and_belongs_to_many` names its join table by a string and has no join model.
`assoc(..).push` and `assoc(..).delete` write and remove the join rows, and destroying a record
deletes its own join rows (`record.delete()` does not, as in Rails).

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g43_students")]
# #[has_and_belongs_to_many(courses: Course, join_table = "g43_courses_students")]
# pub struct Student { pub id: Id<Student>, pub name: String }
# #[model(table_name = "g43_courses")]
# #[has_and_belongs_to_many(students: Student, join_table = "g43_courses_students")]
# pub struct Course { pub id: Id<Course>, pub title: String }
# async fn guide_habtm(db: &Db, ann: &Student, math: &Course) -> Result<()> {
ann.assoc(Student::courses).push(math).on(db).await?;
let courses = ann.related(Student::courses).all().on(db).await?;
let taking: Vec<String> = Student::query().joins(Student::courses).select(Course::title).all().on(db).await?;
ann.assoc(Student::courses).delete(math).on(db).await?;
# let _ = (courses, taking);
# Ok(()) }
```

`dependent` on a `has_many … through` removes the join rows that reach the targets (never the
targets): `has_many(patients: Patient, through = appointments, source = patient, dependent = delete_all)`.

## 44. Dependents and counter caches across a relation

`Query::delete_all` is one DELETE: no hooks and no counter caches, and a record's `delete` is the same for its one row. A record's `destroy` runs its `before_destroy` hook, its `dependent` children and its counter caches. A foreign key update moves the counter cache from the old parent to the new one.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "topics")]
# #[has_many(replies: Reply, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Topic { pub id: Id<Topic>, #[column(default)] pub replies_count: i32 }
# #[model(table_name = "replies")]
# #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
# pub struct Reply { pub id: Id<Reply>, pub parent_id: Id<Topic> }
# #[model(table_name = "cars")]
# #[has_many(funky_bulbs: FunkyBulb, foreign_key = car_id)]
# pub struct Car { pub id: Id<Car> }
# #[model(table_name = "funky_bulbs")]
# pub struct FunkyBulb { pub id: Id<FunkyBulb>, pub car_id: Option<Id<Car>> }
# async fn run(db: &Db) -> Result<()> {
# let car: Car = any();
# let reply: Reply = any();
# let other: Topic = any();
# let tx = db.begin().await?;
// One DELETE, the FunkyBulb hook never runs.
let n = car.related(Car::funky_bulbs).delete_all().on(&tx).await?;
// Moving a reply moves `replies_count` from the old topic to the new one.
reply.change().set(Reply::parent_id, other.id).update().on(&tx).await?;
// A belongs_to without `counter_cache` leaves the parent's `*_count` column alone.
# Ok(()) }
```

## 46. Preloading through a has_one, and a missing owner

`includes(author: :posts)` over a `has_one` or a `belongs_to` is a nested `.includes(..)`: one statement per level, and the loaded accessors read without a query.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g46_addressed_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct AddressedAuthor { pub id: Id<AddressedAuthor>, pub name: String }
# #[model(table_name = "g46_posts")]
# #[belongs_to(author: AddressedAuthor)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<AddressedAuthor>, pub title: String }
# #[model(table_name = "g46_author_addresses")]
# #[belongs_to(author: AddressedAuthor)]
# pub struct AuthorAddress { pub id: Id<AuthorAddress>, pub author_id: Id<AddressedAuthor>, pub city: String }
# async fn run(tx: &Transaction<'_>) -> Result<()> {
let address = AuthorAddress::query()
    .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
    .find(1).on(tx)
    .await?;
let posts = address.author().posts().len();
# let _ = posts;
# Ok(()) }
```

A `belongs_to` with an optional key that points at no row preloads to `None` (over a required key it is
`Error::NotFound`), and a `through` over it preloads to an empty slice: the links after the missing row are not read.

```rust
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Firm>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Account>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Client>(&db).await?;
#     let client = Client::new().set(Client::firm_id, Id::<Firm>::new(99)).create().on(&db).await?;
#     db.transaction(async |tx| run(tx, client.id).await).await
# }
# use loco_orm::prelude::*;
# #[model(table_name = "g46_firms")]
# #[has_many(accounts: Account)]
# pub struct Firm { pub id: Id<Firm>, pub name: String }
# #[model(table_name = "g46_accounts")]
# #[belongs_to(firm: Firm)]
# pub struct Account { pub id: Id<Account>, pub firm_id: Id<Firm> }
# #[model(table_name = "g46_clients")]
# #[belongs_to(firm: Firm)]
# #[has_many(accounts: Account, through = firm, source = accounts)]
# pub struct Client { pub id: Id<Client>, pub firm_id: Id<Firm> }
# async fn run(tx: &Transaction<'_>, id: Id<Client>) -> Result<()> {
let client = Client::query().includes(Client::accounts).find(id).on(tx).await?;
assert!(client.accounts().is_empty());
# Ok(()) }
```

## 48. Reading the other side without a query: inverse_of

`inverse_of = relation` names the relation on the other model that points back. Rows loaded
through the relation then carry the row they came from, and `comment.post()` reads it from
memory: no statement is sent for it.

```rust
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?;
#     let post = Post::new().set(Post::title, "Hello").create().on(&db).await?;
#     post.assoc(Post::comments).create(Comment::new().set(Comment::body, "Hi")).on(&db).await?;
#     guide_inverse_of(&db).await
# }
# use loco_orm::prelude::*;
# #[model(table_name = "g48_posts")]
# #[has_many(comments: Comment, inverse_of = post)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "g48_comments")]
# #[belongs_to(post: Post, inverse_of = comments)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn guide_inverse_of(db: &Db) -> Result<()> {
let posts = Post::query().includes(Post::comments).all().on(db).await?;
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
without `has_many_inversing`. The slot and a `.includes(..)` of the same relation on one query
are ambiguous; ask for one of them.

## 49. Association writers

`record.assoc(Rel)` answers the writer proxy of a relation (Rails `post.comments.create`,
`author.profile = ..`). It is explicit in the connection: each call sends its own statements when
`.on(&db)` runs, in one transaction when there are several. It caches no rows; a writer that needs
the current rows (`replace`, `delete`, `set` on a `has_one`) reads them itself.

```rust
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Tagging>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Tag>(&db).await?;
#     guide_assoc(&db).await
# }
# use loco_orm::prelude::*;
# #[model(table_name = "w1g_authors")]
# #[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "w1g_books")]
# #[belongs_to(author: Author)]
# #[has_many(taggings: Tagging, foreign_key = book_id)]
# #[has_many(tags: Tag, through = taggings)]
# pub struct Book { pub id: Id<Book>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table_name = "w1g_taggings")]
# #[belongs_to(book: Book)]
# #[belongs_to(tag: Tag)]
# pub struct Tagging { pub id: Id<Tagging>, pub book_id: Id<Book>, pub tag_id: Id<Tag> }
# #[model(table_name = "w1g_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# async fn guide_assoc(db: &Db) -> Result<()> {
let author = Author::new().set(Author::name, "Dee").create().on(db).await?;
// `author.books.create(title: ..)`: the key of the owner is filled in.
let book = author.assoc(Author::books).create(Book::new().set(Book::title, "Typed")).on(db).await?;
// `book.tags.create(..)` through the join model: the tag, then its join row.
let tag = book.assoc(Book::tags).create(Tag::new().set(Tag::name, "new")).on(db).await?;
// `author.books.clear`: `dependent: :nullify` sets the key to NULL.
author.assoc(Author::books).clear().on(db).await?;
assert_eq!(Book::find(book.id).on(db).await?.author_id, None);
# let _ = tag; Ok(()) }
```

- `has_many`: `build` (no statement), `create`, `push` (`<<`), `delete`, `delete_ids`, `destroy`, `clear`,
  `delete_all(how)`, `replace` (`=`), `set_ids` (`_ids=`). `replace` answers the collection as it
  now is, `set_ids` how many children were added. `delete` follows `dependent`
  (`delete`: the row is destroyed with its hooks; `delete_all`: it is deleted without them;
  otherwise the key is nulled) and leaves a child of another owner alone;
  `destroy` ([section 80](#80-destroy-on-a-has_many-collection)) always runs the row's own `destroy`
  with its hooks. `clear` runs no hooks: a `delete` or `delete_all` relation deletes the rows, any other nulls the key.
- `has_one`: `create` (insert, then the old row goes by `dependent`), `set` (the old row goes,
  then the new one takes the key), `set_new` (the old row goes, then a new one is inserted), `clear`.
- `belongs_to`: `set` and, for an optional key, `clear` answer the updated owner; `create` answers
  the updated owner and the new target.
- `has_many … through`: `create`, `push`, `delete`, `delete_ids`, `destroy`, `clear`, `replace`, `set_ids`
  over the join model (keyed or keyless); `delete` removes the join rows (`dependent = nullify` nulls their key),
  and `replace` answers how many it added. `has_one … through`: `set` updates the join row or inserts one, `create`, `clear`.
- A new child need not carry the key: the key is injected and any other required column it
  lacks is the database's `NotNullViolation`. Counter caches and touches of the child's own
  `belongs_to` run as for a plain write.

## 52. Collection operations: reading, batching, a loaded collection

`record.assoc(Rel)` has the reads Rails has on the collection itself (`load`, `contains`, `ids`,
`collection`, `size`, `is_empty`, `any`, `has_none`) and the writes `first_or_create`,
`find_or_create_by`, `delete_all`. Every other
read of a collection (`count`, `exists`, `first`, `last`, `find_each`, ..) is a query:
`post.related(Post::comments).count().on(&db)`. Everything runs with `.on(&db)`, and **no rows are
loaded or cached behind your back**. When you want the rows in
memory, say so: `load().on(&db)` answers a `Collection<R>` value.

```rust
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?;
#     guide_collection(&db).await
# }
# use loco_orm::prelude::*;
# #[model(table_name = "c1g_authors")]
# #[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "c1g_books")]
# #[belongs_to(author: Author)]
# pub struct Book { pub id: Id<Book>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn guide_collection(db: &Db) -> Result<()> {
let author = Author::new().set(Author::name, "Guide").create().on(db).await?;
let books = author.assoc(Author::books);
books.create(Book::new().set(Book::title, "One")).on(db).await?;

let n = author.related(Author::books).count().on(db).await?;   // `size` of an unloaded collection: a COUNT
let any = author.related(Author::books).exists().on(db).await?; // `any?` / `exists?`
let ids = books.ids().on(db).await?;                // `book_ids`
let (first, _created) = books.first_or_create(Book::new().set(Book::title, "Fallback")).on(db).await?;
let (made, _created) = books.find_or_create_by(Book::title.eq("Two"), Book::new().set(Book::title, "Two")).on(db).await?;
let inside = books.contains(&made).on(db).await?; // `include?`: one SELECT by key within the owner

// A loaded collection is a value, a snapshot: it never refreshes itself.
let mut loaded = books.load().on(db).await?;        // `load_target`
loaded.append(books.create(Book::new().set(Book::title, "Three")).on(db).await?);
let size = loaded.size().on(db).await?;             // from memory: no statement
loaded.reset();                                // `reset`: forget the rows
let again = loaded.reload().on(db).await?.len();    // `reload`: read them again

// Batches walk the primary key, `batch_size` rows per statement.
author.related(Author::books).batch_size(100).find_each(async |book: Book| { let _ = book.title; Ok(()) }).on(db).await?;
author.related(Author::books).batch_size(100).find_in_batches(async |rows: Vec<Book>| { let _ = rows.len(); Ok(()) }).on(db).await?;

// `delete_all(:nullify)`: the strategy is an argument, whatever `dependent` says. As in Rails it is
// `Nullify` or `DeleteAll`, anything else an error; `destroy_all` destroys each record.
books.delete_all(Dependent::DeleteAll).on(db).await?;
# assert_eq!((n, any, ids.len(), first.title.as_str(), inside, size, again), (1, true, 1, "One", true, 3, 3));
# assert_eq!(Book::query().count().on(db).await?, 0); Ok(()) }
```

- **Reads** on `has_many` and `has_many … through` proxies: `load`, `collection`,
  `contains`, `ids`, and `size`, `is_empty`, `any`, `has_none` (from an active counter cache when there is
  one, [section 78](#sizes-from-the-counter-cache)); the rest is `record.related(Rel)` (`count`, `exists`, `first`, `last`,
  `first_n`, `last_n`, `find_each`, `find_in_batches`). A habtm proxy only writes: read it with
  `related`. `Query::find_each` / `find_in_batches`
  exist on every keyed query: key
  order, `WHERE key > last LIMIT n` per batch, the query's own order ignored with a warning (Rails does the same).
- **`Collection<R>`**: `loaded`, `len`, `is_empty`, `iter`, `first`, `last`, `contains`, `ids`,
  `size()` (memory when loaded, else the counter cache or a `COUNT`), `load()`, `reload()`, `reset`,
  `append` and `remove` (keep the snapshot in step with a write you just made), `into_vec`.
  `proxy.collection()` is a `Collection` with nothing read, which is what Rails' `loaded?` asks about.
  `build` on a `Collection` holds a new record beside the rows (Rails `post.comments.build`):
  `size`, `nth`, `take` and `last_entry` count it, and `save_built` inserts it.
- **Writes added**: `first_or_create(new)`, `find_or_create_by(condition, new)` (the
  condition is a typed filter, the shape is separate; both answer `(row, created)`),
  `delete_all(Dependent::..)`. The through and habtm proxies have `first_or_create` and
  `find_or_create_by`; the through proxy `delete_all` over the join rows.
- **An unsaved owner** has no proxy: its collections live in a `Graph` ([section 220](#220-collections-of-an-unsaved-owner)).
- **Not provided**: per-proxy caches (`ids` memoised, a `has_one` that remembers `nil`,
  the same object from two reads of a cached target).

## 57. Association scopes: limits, joins and the owner

A relation's `scope = |q| ..` (Rails `has_many :x, -> { .. }`) is a typed function from the
target's query to a query. `filter`, `order` and `distinct` apply wherever the relation is
read: `related`, `joins`, `includes`, `exists` and `dependent` (a join and a condition take the filter
only). A scope may also `joins` / `left_joins` ([section 114](#114-a-table-read-twice-by-eager_load-and-joins-inside-relation-scopes)),
`limit` and `offset`. The last two shape the rows **one owner** reaches, so they apply to
`record.related(..)` and are refused (`Unsupported`) by `joins`, `includes`, `eager_load` and `exists`,
which read every owner at once (Rails sends the limit once for all owners).

`scope_with = |q, owner| ..` is Rails' `->(owner) { .. }`: the function also receives the
owner record. `record.related(..)` and `includes(..)` read it ([section 197](#197-preloading-a-scope-that-reads-the-owner));
`joins`, `eager_load` and `exists` refuse it, as in Rails.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "shops")]
# #[has_many(items: Item, foreign_key = shop_id)]
# #[has_many(top_item: Item, foreign_key = shop_id, scope = |q| q.order(Item::name).limit(1))]
# #[has_many(own_items: Item, foreign_key = shop_id,
#     scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn guide_scopes(db: &Db, shop: &Shop) -> Result<()> {
let first: Vec<Item> = shop.related(Shop::top_item).all().on(db).await?;      // LIMIT 1
let mine: i64 = shop.related(Shop::own_items).count().on(db).await?;           // name LIKE '<shop>%'
# let _ = (first, mine);
# Ok(()) }
```

## 58. Singular writers: reload, build and habtm assignment

The writers of [section 49](#49-association-writers) are the way to change a `has_one`, a `belongs_to` or a
`has_one … through`. Two more methods complete them: `reload` answers the
current target from the database (`firm.reload_account`), and `build` on a `has_one` or a `belongs_to`
is a create shape for the target that writes nothing.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "teams")]
# #[has_one(captain: Player, foreign_key = team_id, dependent = nullify)]
# pub struct Team { pub id: Id<Team>, pub name: String }
# #[model(table_name = "players")]
# #[belongs_to(team: Team)]
# pub struct Player { pub id: Id<Player>, pub team_id: Option<Id<Team>>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let team: Team = any();
# let player: Player = any();
let captain = team.assoc(Team::captain).create(Player::new().set(Player::name, "Cy")).on(db).await?;
let fresh = team.assoc(Team::captain).reload().on(db).await?;          // Option<Player>
let green = player.assoc(Player::team).build(Team::new().set(Team::name, "Greens")).create().on(db).await?;
let player = player.assoc(Player::team).set(&green).on(db).await?;   // store the key
# Ok(()) }
```

`developer.projects = [..]` and `developer.project_ids = [..]` over a
`has_and_belongs_to_many` are `replace` and `set_ids` on the proxy: afterwards
exactly those targets are linked. The join rows of the targets that left go in one
`DELETE`, those of the new targets come in one `INSERT`, and the target rows are not touched. A key with no
row is `NotFound` and nothing changes.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "teams")]
# #[has_and_belongs_to_many(tags: Tag, join_table = "tags_teams")]
# pub struct Team { pub id: Id<Team>, pub name: String }
# #[model(table_name = "tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let team: Team = any();
# let a: Tag = any();
# let b: Tag = any();
team.assoc(Team::tags).replace(&[a.clone(), b.clone()]).on(db).await?;
team.assoc(Team::tags).set_ids([a.id]).on(db).await?;
# Ok(()) }
```

On a `has_many … through`, `replace_over(&held, &targets).on(db)` is `replace` for an owner that already holds the
collection: no read of the join rows is sent, the targets that leave are unlinked by key and the missing ones inserted.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# fn main() {}
# #[model(table_name = "writers")]
# #[has_many(marks: Mark, foreign_key = writer_id)]
# #[has_many(topics: Topic, through = marks, source = topic)]
# pub struct Writer { pub id: Id<Writer>, pub name: String }
# #[model(table_name = "topics")]
# pub struct Topic { pub id: Id<Topic>, pub name: String }
# #[model(table_name = "marks")]
# #[belongs_to(topic: Topic, foreign_key = topic_id)]
# pub struct Mark { pub id: Id<Mark>, pub writer_id: Id<Writer>, pub topic_id: Id<Topic> }
# async fn run(db: &Db) -> Result<()> {
# let writer: Writer = any();
# let topic: Topic = any();
let held = writer.related(Writer::topics).all().on(db).await?;
writer.assoc(Writer::topics).replace_over(&held, &[topic]).on(db).await?;
# Ok(()) }
```

## 61. Single-table inheritance, second pass: associations, `widen`, bulk writes

A subtype's `type IN (..)` is part of every link that reaches it: `Keeper::hounds` as a join, a
preload or a through hop reads only hounds, not just `keeper.related(Keeper::hounds)`. A query of
a subtype can be read as a query of its base (`widen`), which is Rails' `Post.where(..).or(SpecialPost.all)`,
and `Query::create`, `insert_all` and `upsert` write the subtype's own discriminator.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = memory_db().await; create_table::<Beast>(&db).await?; create_table::<Keeper>(&db).await?; run(&db).await }
# #[db_enum]
# pub enum Kind { #[stored("Hound")] Hound, #[stored("Mutt")] Mutt }
# #[model(table_name = "beasts", sti(column = kind))]
# pub struct Beast { pub id: Id<Beast>, pub kind: Option<Kind>, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Hound], within = [Beast, Loud]))]
# #[belongs_to(keeper: Keeper)]
# pub struct Hound { pub id: Id<Hound>, pub kind: Kind, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table_name = "beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Beast]))]
# pub struct Mutt { pub id: Id<Mutt>, pub kind: Kind, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table_name = "beasts", sti(column = kind))]
# pub struct Loud { pub id: Id<Loud>, pub kind: Option<Kind>, pub name: String, pub keeper_id: Option<Id<Keeper>> }
# #[model(table_name = "keepers")]
# #[has_many(hounds: Hound, foreign_key = keeper_id)]
# pub struct Keeper { pub id: Id<Keeper>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
let rex = Hound::query().create(Hound::new().set(Hound::name, "Rex")).on(db).await?;  // kind = 'Hound'
Mutt::insert_all([Mutt::new().set(Mutt::name, "Bulk")]).run().on(db).await?;           // kind = 'Mutt'
assert_eq!(rex.kind, Kind::Hound);

let keepers = Keeper::query().includes(Keeper::hounds).all().on(db).await?;      // hounds only
let joined = Keeper::query().joins(Keeper::hounds).count().on(db).await?;     // ON .. AND kind = 'Hound'
let rows = Beast::query()
    .filter(Beast::id.eq(Id::<Beast>::new(1)))
    .or(Hound::query().widen::<Beast>())                                // id = 1 OR kind = 'Hound'
    .all().on(db)
    .await?;
assert_eq!(rows.len(), 1);
# Ok(()) }
```

`widen` takes the model itself or a base it names in `within = [..]`; any other model does not compile.
<!-- tested by `guide_sti_associations` in `loco-orm/tests/suite_d/grp_st_w4/t3_features.rs` -->

## 63. Collection writes and many-to-many

`has_and_belongs_to_many` has no join model, so its writer proxy writes the join table by column.
`dev.assoc(Dev::projects)` is the same proxy shape as `has_many … through`:

```rust
use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Dev>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Project>(&db).await?;
#     loco_orm::raw::execute("CREATE TABLE devs_projects (dev_id INTEGER, project_id INTEGER)").run().on(&db).await?;
#     let dev = Dev::new().set(Dev::name, "Ann").create().on(&db).await?;
#     let a = Project::new().set(Project::name, "a").create().on(&db).await?;
#     let b = Project::new().set(Project::name, "b").create().on(&db).await?;
#     run(&db, dev, a, b).await
# }
# #[model(table_name = "devs")]
# #[has_and_belongs_to_many(projects: Project, join_table = "devs_projects")]
# pub struct Dev { pub id: Id<Dev>, pub name: String }
# #[model(table_name = "projects")]
# pub struct Project { pub id: Id<Project>, pub name: String }
# async fn run(db: &Db, dev: Dev, a: Project, b: Project) -> Result<()> {
// in hand: `dev`: Dev, `a`: Project, `b`: Project
let projects = dev.assoc(Dev::projects);
projects.push(&a).on(db).await?;                         // dev.projects << a
projects.create(Project::new().set(Project::name, "c")).on(db).await?; // the target, then its join row
projects.replace(&[b.clone()]).on(db).await?;            // dev.projects = [b]
projects.set_ids([a.id, b.id]).on(db).await?;            // dev.project_ids = [..]
assert_eq!(dev.related(Dev::projects).count().on(db).await?, 2);
projects.clear().on(db).await?;                            // join rows go, the projects stay
assert_eq!(Project::query().count().on(db).await?, 3);
# Ok(()) }
```

A through link's scope is written on the join row (`club.assoc(Club::favorites).push(&m).on(db)`
inserts `favorite = true` when `favorites` goes through `-> { where(favorite: true) }`), and
`create_with` / `push_with` take the join row's other attributes explicitly:

```rust
use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "clubs")]
# #[has_many(memberships: Membership, foreign_key = club_id)]
# #[has_many(members: Member, through = memberships, source = member)]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table_name = "members")]
# #[has_one(membership: Membership, foreign_key = member_id)]
# pub struct Member { pub id: Id<Member>, pub name: String }
# #[model(table_name = "memberships")]
# #[belongs_to(club: Club)]
# #[belongs_to(member: Member)]
# pub struct Membership {
#     pub id: Id<Membership>, pub club_id: Id<Club>, pub member_id: Id<Member>,
#     #[column(default)] pub note: Option<String>,
# }
# async fn run(db: &Db, club: Club) -> Result<()> {
// in hand: `club`: Club
club.assoc(Club::members)
    .create_with(Member::new().set(Member::name, "Cy"), Membership::new().set(Membership::note, "founder")).on(db)
    .await?;
# Ok(()) }
```

On a `has_many … through` and on a habtm, `replace` links a target listed twice twice (Rails does) and adds only the missing links. `clear` and
`delete_all` on a `has_many` whose child keeps a counter cache move the owner's counter.
<!-- tested by `guide_example` in `loco-orm/tests/suite_i/grp_aw_correlate/c2_features.rs` -->

## 66. Deprecated associations, scoping blocks and events

`deprecated` on a relation reports every use, in one of three modes per `Db`; `scoping` is a value, not
a block; transactions and explainable statements are events you subscribe to. The tested version is
`guide_section_66` in `loco-orm/tests/suite_k/grp_xf_z1/z1_features.rs`.

The hook's first argument is an `AssociationUse`: the `model` the association is declared on, its
`association` name and the `context` (`UseContext`) that reached it. `used.message()` is Rails' report
text, `The association Shop#old_items is deprecated, ...`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# use std::sync::Arc;
# #[model(table_name = "items")]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
#[model(table_name = "shops")]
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
shop.related(Shop::old_items).all().on(db).await?;          // Method(Read)
Shop::query().joins(Shop::old_items).count().on(db).await?;   // Join
Shop::query().includes(Shop::old_items).all().on(db).await?;     // Preload

// `Shop.where(name: "North").scoping { .. }`: the scope is a value you pass on.
let scope = Shop::filter(Shop::name.eq("North")).scoping();
let north = scope.all().first().on(db).await?;                // Shop.first inside the block
let nested = scope.scoping(Shop::query().limit(1));      // inner scope wins
let everyone = scope.unscoped().count().on(db).await?;        // Shop.unscoped { Shop.count }

// Transactions report once a statement ran in them, and how they ended.
db.on_transaction(|e| match e {
    TransactionEvent::Started { id, .. } => println!("tx {id} started"),
    TransactionEvent::Finished { id, outcome, .. } => println!("tx {id}: {outcome:?}"),
});

// Explainable statements, collected from `set_collect(true)` on.
let registry = Arc::new(ExplainRegistry::new());
db.collect_explainable(&registry);
registry.set_collect(true);
Shop::find(id).on(db).await?;
for (sql, binds) in registry.queries() { /* EXPLAIN it */ }
// Or send `EXPLAIN` for every collected statement (Rails `Shop.all.explain.count`):
registry.set_collect(false);
let plan = loco_orm::explain_collected(&registry).on(db).await?;
# Ok(()) }
```

## 70. Autosave graphs: collections, stored children, unsaved parents

`Graph::habtm` attaches a record to a `has_and_belongs_to_many`. The record is saved as the
relation's `autosave` says (new records always; a stored record's changes with `autosave`; a
`Destroy(record)` removes the join row and keeps the record, as Rails does for a habtm), then
linked through the join table once. A collection validates by default.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "crews")]
# #[has_and_belongs_to_many(tags: Tag, join_table = "crews_tags")]
# pub struct Crew { pub id: Id<Crew>, pub name: Option<String> }
# #[model(table_name = "tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: Option<String> }
# async fn run(db: &Db) -> Result<()> {
# let crew: Crew = any();
# let tag: Tag = any();
// crew.tags.build(name: "salty"); crew.save
Graph::create(Crew::new().set(Crew::name, "Hook"))
    .habtm(Crew::tags, Tag::new().set(Tag::name, "salty"))
    .save().on(db)
    .await?;
// tags autosave: the stored tag's change is written, and it is linked once
Graph::of(&crew).habtm(Crew::tags, Graph::update(tag.change().set(Tag::name, "briny"))).save().on(db).await?;
# Ok(()) }
```

Rails' other rules that are typed here:

- **A new owner saves the stored records attached to it.** `firm.clients = [stored, Client.new]` on a
  new firm links and saves the stored client even without `autosave`; under a stored owner a
  stored child it already has is left alone unless the relation says `autosave`.
- **A stored record that is not the owner's yet joins it**, its changes included, as
  `firm.clients << client` and `firm.account = account` do on a saved firm.
- **A new `has_one` replaces the old one.** `Graph::of(&firm).has_one(Firm::account, Account::new())`
  takes the account the firm has out as `dependent` says (Rails `firm.build_account`), and of two
  attached under one relation the last counts. `set_ids` replaces what was attached before it, too.
- **A nested entry assigns to the record that was built**: `.has_one(Pirate::ship, shape)` and
  `.nested(Pirate::ship, params)` save one ship.
- **The saved owner has the new counts.** Each child that joins or leaves moves the `counter_cache`
  column of the record `save` answers, and of `saved.parent(..)`.
- **An invalid new record the relation does not validate is left unsaved**, not an error: a
  `belongs_to` parent without `autosave`, a `has_many` with `validate = false`.
- **`full_messages` humanizes a nested key**: `ship.name` reads `Ship name can't be blank`.
- **Several levels** are one graph per level: `Graph::of(&pirate).has_one(Pirate::ship,
  Graph::of(&ship).has_many(Ship::parts, Graph::of(&part).nested(ShipPart::trinkets, params)))`.

## 74. `belongs_to` with `dependent`, and preloads over many keys

A `belongs_to` may name `dependent = delete` (Rails `dependent: :destroy`: the target goes
through its own `destroy`, callbacks included) or `dependent = delete_all` (Rails `dependent:
:delete`: one `DELETE`, no callbacks). Both run **after** the owner's own `DELETE`, so a foreign key
from the owner to the target is already gone. `dependent = destroy_async` destroys the target in a job after the
commit. `nullify` and `restrict` are not forms here: the owner is the one that holds the key.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "author_addresses")]
# pub struct AuthorAddress { pub id: Id<AuthorAddress> }
#[model(table_name = "authors")]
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
author.destroy().on(db).await?;
# Ok(()) }
```

A preload (`.includes(Post::comments)`) binds the parents' keys in an `IN (..)` list. Past 10 000
distinct keys it sends one statement per 10 000 (a statement binds at most 32 766 values on SQLite; a
composite key of three or more columns takes fewer keys per statement, at most 30 000 values),
and a parent's rows are the rows of its own key's statement.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Citation>(&db).await?; run(&db).await }
# #[model(table_name = "citations")]
# #[belongs_to(reference_of: Book)]
# pub struct Citation { pub id: Id<Citation>, pub reference_of_id: Option<Id<Book>> }
# async fn run(db: &Db) -> Result<()> {
// Citation.preload(:reference_of) over 65 536 rows, each of another book: one statement for the
// citations, seven for the books, one result
let citations = Citation::query().includes(Citation::reference_of).all().on(db).await?;
# Ok(()) }
```

`primary_key = field` on a relation names the column the link compares on the other side, as Rails'
`primary_key:`. On a `belongs_to` it is a column of the target (the owner's `foreign_key` field then
holds that column's type); on a `has_one` / `has_many` it is a field of the owner. Preloads, joins,
the writers (`set`, `create`, `clear`), `counter_cache` and `Relation::is` all follow it.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "essays")]
# pub struct Essay { pub id: Id<Essay>, pub name: String }
# #[model(table_name = "authors")]
# #[belongs_to(owned_essay: Essay, foreign_key = owned_essay_id)]
# pub struct Author { pub id: Id<Author>, pub owned_essay_id: Option<Id<Essay>> }
#[model(table_name = "accounts")]
#[belongs_to(firm: Company, foreign_key = firm_name, primary_key = name, counter_cache = clients_count)]
pub struct Account { pub id: Id<Account>, pub firm_name: String }

#[model(table_name = "companies")]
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
Author::query().filter(Author::owned_essay.is(&essay)?).all().on(db).await?;
# Ok(()) }
```

A polymorphic preload that tolerates a target that is gone is `.includes(Tagging::taggable.optional())`:
the accessor answers `Option<&TaggableRecord>` instead of failing with `Error::NotFound`.

`has_one(.., touch)` / `has_many(.., touch)` (Rails `touch: true` on the owning side) moves the
owned rows' `updated_at` when the owner is updated, destroyed or touched; `touch` on a record also
touches the parents of its `belongs_to(.., touch)` relations. A touch reaches the rows the relation reads: a row outside
the target's default scope, or outside the relation's own `scope`, keeps its `updated_at`. It is one `UPDATE`; Rails
loads the row first, so its `after_find` and `after_initialize` run there and not here.

```rust
# use loco_orm::prelude::*;
# #[model(table_name = "clubs")]
#[has_one(membership: Membership, foreign_key = club_id, touch)]
# pub struct Club { pub id: Id<Club> }
# #[model(table_name = "memberships")]
# pub struct Membership {
#     pub id: Id<Membership>,
#     pub club_id: Option<i64>,
#     #[timestamp(updated)]
#     pub updated_at: Option<NaiveDateTime>,
# }
# fn main() {}
```

## 78. `eager_load`: one JOINed statement

`includes(rel)` loads a relation with an extra statement. `eager_load(rel)` is Rails' `eager_load`:
the target is `LEFT JOIN`ed into the parent statement and read from the same rows, so the result
carries the accessor with no further statement. The target's columns are in scope (nullable), so a
condition or an order on them reads the same statement. A parent the join repeats is one record,
and a parent with no match has an empty (or absent) relation.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# #[tokio::main] async fn main() -> Result<()> {
#     let db = memory_db().await;
#     create_table::<Shop>(&db).await?;
#     create_table::<Item>(&db).await?;
#     let shop = Shop::new().set(Shop::name, "North").create().on(&db).await?;
#     for name in ["Tea", "Mug"] {
#         shop.assoc(Shop::items).create(Item::new().set(Item::name, name).set(Item::price, 1).set(Item::flags, 0)).on(&db).await?;
#     }
#     run(&db).await
# }
# async fn run(db: &Db) -> Result<()> {
let shops = Shop::query()
    .eager_load(Shop::items)                 // LEFT JOIN items, one statement
    .filter(Item::name.eq("Tea"))            // a condition on the joined table
    .order(Shop::id)
    .all().on(db)
    .await?;
let tea_shops: Vec<usize> = shops.iter().map(|s| s.items().len()).collect();

// `first` (or `limit`/`offset`) over a `has_many` windows the shops, not the joined rows:
// a `SELECT DISTINCT` of the shops' keys is sent first, as in Rails.
let first = Shop::query().eager_load(Shop::items).first().on(db).await?;
# assert_eq!(tea_shops, [1]);
# assert_eq!(first.map(|shop| shop.items().len()), Some(2));
# Ok(()) }
```

An `eager_load` nests ([section 136](#136-eager-loading-and-preload-statement-shape)) and reads the parent's own table under an alias
([section 114](#114-a-table-read-twice-by-eager_load-and-joins-inside-relation-scopes)). Limits: a `filter` or `order` on the relation itself
(`eager_load(Shop::items.filter(..))`) is `Error::Configuration` (use `includes`), and under a `limit` over a `has_many` the parent
needs a one-column key. An order on a joined column under such a `limit` picks the parents as Rails does: on PostgreSQL the
order's columns are part of the `DISTINCT`, so a parent can take up more than one place of the limit; on SQLite the keys alone
are, and which of a parent's joined rows it is ordered by is not defined. `tests/suite_h/grp_e3_filter/e4_features.rs` runs this page
on SQLite and Postgres (`guide_eager_load_page`), with the statement as sent snapshotted.

### Sizes from the counter cache

On a `has_many` with an active `counter_cache`, `size`, `is_empty`, `any` and `has_none` of
`post.assoc(Post::comments)` read the owner's column and send nothing, as in Rails; `related(..).count()`
always asks the database. A record is a value, so its column does not move when a comment is written.
A proxy that wrote something therefore counts the rows from then on:

```rust
use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> {
#     let db = loco_orm::guide::bookstore::worlds::memory_db().await;
#     loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?;
#     loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?;
#     let post = Post::new().create().on(&db).await?;
#     run(&db, post).await
# }
# #[model(table_name = "posts")]
# #[has_many(comments: Comment, counter_cache = comments_count)]
# pub struct Post { pub id: Id<Post>, #[column(default)] pub comments_count: i32 }
# #[model(table_name = "comments")]
# #[belongs_to(post: Post, counter_cache = comments_count)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post> }
# async fn run(db: &Db, post: Post) -> Result<()> {
// in hand: `post`: Post
let comments = post.assoc(Post::comments);
assert_eq!(comments.size().on(db).await?, 0);                   // post.comments_count, no statement
comments.create(Comment::new()).on(db).await?;
assert_eq!(comments.size().on(db).await?, 1);                   // SELECT COUNT(*)
let post = post.reload().on(db).await?;                         // the column again
assert_eq!(post.assoc(Post::comments).size().on(db).await?, 1); // no statement
# Ok(()) }
```

Keep the proxy, or `reload` the owner: a second `post.assoc(..)` over the old `post` reads the old
column. A `Collection` keeps its count in step with `append` and `remove`, and counts the rows after a
write it was not told of (`Collection::write` included). `tests/suite_l/counter_reads.rs` covers this
on SQLite and Postgres.

### Rows created through `related`

`post.related(Post::tags).create(..)` links what it creates, as `post.tags.create` does in Rails: on a
`through` or a `has_and_belongs_to_many` the join row is written in the same transaction, and the add
callbacks run. So do `create_all`, `first_or_create` and `find_or_create_by`. What cannot be linked is
an error and writes nothing: a nested `through` or one over a `has_many` source
(`Error::Unsupported`), `insert_all` and `upsert_all` on a many-to-many, and any create through an owner
that is not saved (`Post::new().related(Post::comments).create(..)` is `Error::OwnerNotSaved`, Rails'
`You cannot call create unless the parent is saved`).

## 80. `destroy` on a has_many collection

Rails' `firm.clients.destroy(client)`, `.destroy([a, b])` and `.destroy_all` are `destroy`, `destroy_many`
and `destroy_all` on the has_many accessor. Each child is deleted through its own `DELETE` and its
callbacks run, whatever the relation's `dependent` says; `delete` keeps following `dependent` (nothing
set clears the key). `destroy`, `destroy_many` and `destroy_all` answer the records they destroyed, by
value (Rails' `frozen?` has no counterpart: the record has no write path left). The records handed in are destroyed as they are, with no read and no owner check (Rails `delete_records(.., :destroy)` is `records.each(&:destroy!)`), and `destroy_all` reads and destroys inside one transaction.
`delete_ids([1, 2])` takes keys where Rails' `collection.delete(1, 2)` does. On a `through` and a
`has_and_belongs_to_many` it deletes the join rows without reading the targets, unless the relation has
remove callbacks or links by another column than the target's key. A key that is not in the collection is left alone (Rails raises `RecordNotFound`).
`replace(&[..])` (Rails `collection = [..]`) on a `has_many` answers the collection as it now is, in the order given: `let now: Vec<Client> = clients.replace(&[a, b]).on(&tx).await?;`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "firms")]
# #[has_many(clients: Client, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm>, pub name: String }
# #[model(table_name = "clients")]
# pub struct Client { pub id: Id<Client>, pub firm_id: Option<Id<Firm>>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
# let firm: Firm = any();
# let client: Client = any();
# let a: Client = any();
# let b: Client = any();
# let tx = db.begin().await?;
let clients = firm.assoc(Firm::clients);
let gone: Vec<Client> = clients.destroy(&client).on(&tx).await?;   // DELETE FROM clients WHERE id = ?
clients.destroy_many(&[a.clone(), b.clone()]).on(&tx).await?;            // one transaction, one DELETE per row
let all: Vec<Client> = clients.destroy_all().on(&tx).await?;
clients.delete(&client).on(&tx).await?;                  // dependent: clear the key (or delete)
# Ok(()) }
```

On a `has_many through`, `destroy` and `destroy_all` destroy the join rows, each through its own `DELETE`, and answer how many. The
targets stay.

A `before_destroy` that returns `Error::aborted` stops the destroy: the call is `Error::NotDestroyed` (Rails `RecordNotDestroyed`), the row stays.
`tests/suite_e/grp_correlated_d176/d176_features.rs` runs this page on SQLite and Postgres.

## 82. Through collections: the key a join row stores, and a scope over a default scope

A `has_many … through` whose source is a `belongs_to` with `primary_key = column`
(`belongs_to :named_category, primary_key: :name`) links by that column: `create`, `push`,
`push_with`, `create_with`, `delete`, `destroy` and `replace` write and look up the join row by the
target's `name`, not its id. A relation's own scope replaces a condition of the target's default
scope on the same column (Rails `scope.merge!`), so `-> { where(skimmer: [true, false]) }` reads past
`default_scope { where(skimmer: true) }`; a column the default scope does not test is added as before.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "writers")]
# #[has_many(marks: Mark, foreign_key = writer_id)]
# #[has_many(topics: Topic, through = marks, source = topic)]
# pub struct Writer { pub id: Id<Writer>, pub name: String }
# #[model(table_name = "topics")]
# pub struct Topic { pub id: Id<Topic>, pub name: String }
# #[model(table_name = "entries", default_scope = skimmers_only)]
# pub struct Entry { pub id: Id<Entry>, pub board_id: i64, pub skimmer: bool }
# fn skimmers_only(q: Query<Entry>) -> Query<Entry> { q.filter(Entry::skimmer.eq(true)) }
#[model(table_name = "marks")]
#[belongs_to(topic: Topic, foreign_key = topic_name, primary_key = name)]
pub struct Mark { /* .. */
#   pub id: Id<Mark>,
#   pub writer_id: Id<Writer>,
#   pub topic_name: String,
}

#[model(table_name = "boards")]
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
writer.assoc(Writer::topics).create(Topic::new().set(Topic::name, "Primary")).on(db).await?;
writer.assoc(Writer::topics).delete(&topic).on(db).await?;

let both = board.related(Board::all_entries).all().on(db).await?; // default_scope skimmer = true is replaced
# Ok(()) }
```

`set_ids_by(Category::name, [..])` is Rails' `essay_category_ids =` over such a source: the ids are values of that
column, one statement finds them, `NotFound` when one has no row. `related` writes the target's default scope, then the owner's key, then the relation's own scope, as Rails does.

`tests/suite_d/grp_st_w4/t4_features.rs` runs this page on SQLite and Postgres (`guide_through_keys`).

## 85. Counting and listing over an eager load

Rails' `Post.includes(:comments).order("comments.id").count` is one statement that counts posts, not joined rows, and
`Company.eager_load(:contracts).ids` lists each company once. `eager_load` over a `has_many` repeats the parent in the
join, so `count`, `size`, `many`, `exactly_one`, `ids`, a page's total and `group(..).count()` count and list the
parent keys once: `COUNT(DISTINCT "t"."id")`, as Rails sends it, and so does a distinct `count`. `many` and
`exactly_one` always agree with `count`; in Rails `eager_load(:items).order("items.id").many?` is false on PostgreSQL when the
first two joined rows are of one record. The rows of a
`select(..)` on such a query are one per parent too, and its `limit` is of parents; `pluck` returns the joined rows. `left_joins` without `eager_load` keeps the joined rows:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# #[tokio::main] async fn main() -> Result<()> {
#     let db = memory_db().await;
#     create_table::<Shop>(&db).await?;
#     create_table::<Item>(&db).await?;
#     let north = Shop::new().set(Shop::name, "North").create().on(&db).await?;
#     Shop::new().set(Shop::name, "South").create().on(&db).await?;
#     for name in ["Tea", "Mug"] {
#         north.assoc(Shop::items).create(Item::new().set(Item::name, name).set(Item::price, 1).set(Item::flags, 0)).on(&db).await?;
#     }
#     run(&db).await
# }
# async fn run(db: &Db) -> Result<()> {
let shops = || Shop::query().eager_load(Shop::items);
assert_eq!(shops().count().on(db).await?, 2);                               // shops, not 3 joined rows
assert_eq!(shops().ids().on(db).await?.len(), 2);                           // each key once
let joined = || Shop::query().left_joins(Shop::items);
assert_eq!(joined().count().on(db).await?, 3);                              // the joined rows
assert_eq!(joined().distinct().count().on(db).await?, 2);
# Ok(()) }
```

`tests/suite_i/grp_aw_correlate/c3_features.rs` runs this page on SQLite and Postgres (`guide_eager_counts`).

## 86. A delete with dependents is all or nothing

Rails' `destroy` runs the owner's `DELETE` and its `dependent:` children in one transaction: a
parent that halts (`before_destroy { throw :abort }`) takes the book's delete back, and `destroy`
returns false. Here `destroy` on a `Db` is one transaction too. Inside an open transaction it runs in a savepoint, and
the error (`Error::NotDestroyed`, whose label is `aborted`) comes back with every row as it was; the transaction itself goes on.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db, book: Book) -> Result<()> {
// `book.destroy` over `belongs_to :author, dependent: :destroy` whose author halts
db.transaction(async |tx| {
    let halted = book.destroy().on(tx).await.unwrap_err();
    assert_eq!(halted.label(), "aborted");
    assert_eq!(Book::query().count().on(tx).await?, 1);   // the book's own DELETE was taken back
    Ok::<_, Error>(())
}).await?;
# Ok(()) }
```

`tests/suite_i/grp_aw_correlate/b2_features.rs` runs this page on SQLite and Postgres (`guide_halting_dependent_page`).

## 87. Preloading rows you already hold

`Query::preload_onto(rows).on(db)` is Rails' `Preloader.new(records: rows, associations: ..).call`: the
relations named with `includes(..)` are loaded for rows already in hand. The query's own conditions
are not run (only its loads are), one statement per relation reads the targets (one per link of a
`through`), and the rows come back wrapped with them, in the order given. A filter on the include is the preload's scope.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db, authors: Vec<Author>) -> Result<()> {
let loaded = Author::query()
    .includes(Author::books.filter(Book::title.eq("Dune")))   // `scope: Book.where(title: "Dune")`
    .preload_onto(authors).on(db)
    .await?;
# let _ = loaded;
# Ok(()) }
```

A through relation preloads as Rails does: one statement per link, and preloads that read the same
link with the same scope share its statement. A `filter`, an `order` or a `limit_per_parent` on the include, a composite
key or a scope that joins reads it in one joined statement.

## 88. Bulk writes through a relation, `record_timestamps`, and shared parents

`author.books.insert_all!(rows)` is `insert_all` on the has_many proxy: every row carries the owner's
key, and it wins over a key a row names. `Book.create_with(format: "X").insert_all!(rows)` is
`insert_all` on the query: the rows start with the query's scope, and a value a row sets wins. Both
have an `upsert_all` twin. A has-many-through proxy has neither method, where Rails raises
`ArgumentError`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "authors")]
# #[has_many(books: Book)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "books")]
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
author.assoc(Author::books).insert_all([Book::new().set(Book::name, "My little book")]).run().on(db).await?;
Book::query().create_with(Book::new().set(Book::format, "X")).insert_all([Book::new().set(Book::name, "A")]).run().on(db).await?;
# Ok(()) }
```

`Model.record_timestamps = false` is `#[model(record_timestamps = false)]` (a create, a bulk write or an
update leaves `created_at` / `updated_at` alone); `record_timestamps: true | false` on one bulk write is
`.record_timestamps(bool)` on `insert_all`, `upsert` and `upsert_all`, and it decides whether an
`upsert`'s conflict moves `updated_at`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = memory_db().await; create_table::<Ship>(&db).await?; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
# let row = Ship::new().set(Ship::name, "Pearl");
Ship::upsert(row).record_timestamps(false).on_conflict(Ship::id).update_all_columns().run().on(db).await?;
# Ok(()) }
```

`on_duplicate: Arel.sql("status = MAX(books.status, 1)")` is a typed `set` with `greatest` (SQLite's
scalar `MAX`, PostgreSQL's `GREATEST`) or `least`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?; run(&db).await }
# use loco_orm::sql::greatest;
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub name: String, pub format: Option<String>, pub status: i32 }
# async fn run(db: &Db) -> Result<()> {
# let rows = [Book::new().set(Book::name, "A").set(Book::status, 1)];
Book::upsert_all(rows).on_conflict(Book::id).set(Book::status, greatest(Book::status, 1)).run().on(db).await?;
# Ok(()) }
```

One new record assigned to two relations (`order.billing = order.shipping = Customer.new`) is
`belongs_to_both`, saved once; a polymorphic parent is `belongs_to_morph(field, parent)`, saved first
with the field's kind and key written:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Customer>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Order>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<DrinkDesigner>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Chef>(&db).await?; run(&db).await }
# #[model(table_name = "customers")]
# pub struct Customer { pub id: Id<Customer>, pub name: Option<String> }
# #[model(table_name = "orders")]
# #[belongs_to(billing: Customer, foreign_key = billing_id)]
# #[belongs_to(shipping: Customer, foreign_key = shipping_id)]
# pub struct Order { pub id: Id<Order>, pub billing_id: Option<Id<Customer>>, pub shipping_id: Option<Id<Customer>> }
# #[model(table_name = "drink_designers")]
# pub struct DrinkDesigner { pub id: Id<DrinkDesigner>, pub name: Option<String> }
# #[model(table_name = "chefs")]
# pub struct Chef {
#     pub id: Id<Chef>,
#     #[polymorphic(DrinkDesigner)]
#     pub employable: ChefEmployable,
# }
# async fn run(db: &Db) -> Result<()> {
Graph::create(Order::new()).belongs_to_both(Order::billing, Order::shipping, Customer::new()).save().on(db).await?;
Graph::create(Chef::new()).belongs_to_morph(Chef::employable, DrinkDesigner::new()).save().on(db).await?;
# Ok(()) }
```

Calling a method again is assigning again. A relation that reaches one record (`belongs_to`,
`belongs_to_both`, `belongs_to_morph`, `has_one`, `through_one`, `through_parent`) holds the last one attached,
and the one it replaces is not saved. `set_ids` replaces what was attached to a collection before it and is
added to by what comes after. `through_parent` and `through_one` share the one join record of the owner: two
relations through the same `belongs_to` or `has_one` fill two columns of one row, which is the row the owner
has already, the one attached before, or a new one. Attaching another join record afterwards replaces the
row together with the targets.

`tests/suite_j/grp_fixtures_ij/i3_features.rs` runs this page on SQLite and Postgres (`guide_88`, `record_timestamps`,
`greatest_and_least`, `graph_parents`).

## 90. Dependent cascades that come back, and batches with a bound

A `has_one` with `dependent = delete` whose child has a `belongs_to` with `dependent = delete` back to
the owner is a cycle (Rails' `User has_one :let_room, dependent: :destroy` / `Room belongs_to :landlord,
dependent: :destroy`). A `destroy` keeps the `(table, key)` pairs it is working on; a cascade that reaches
one of them again leaves it to the `destroy` that started it. So the walk ends (also for a `has_one` that
points at itself both ways), every hook runs once, and a row that is not there is still
`Error::NotFound` (`Error::Stale` for a model with a `#[lock_version]`). A cascade that fails rolls the whole `destroy` back.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
#[model(table_name = "users")]
#[has_one(room: Room, foreign_key = landlord_id, dependent = delete)]
pub struct User { pub id: Id<User>, pub name: String }

#[model(table_name = "rooms")]
#[belongs_to(landlord: User, foreign_key = landlord_id, dependent = delete)]
pub struct Room { pub id: Id<Room>, pub landlord_id: Id<User> }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let landlord: User = any();
landlord.clone().destroy().on(db).await?;   // the room and the landlord are both gone, hooks once
landlord.destroy().on(db).await;            // Err(NotFound { model: "User", .. })
# Ok(()) }
```

`tests/suite_j/grp_fixtures_ij/g2_features.rs` runs this page on SQLite and Postgres (`guide_cascade_page`).

Rails' `find_in_batches(start:, finish:)` is `in_batches(load: true)` yielding each batch's rows: a bound on
the walk is `batch_size(n).in_batches().load(true).start(key).finish(key)`, and `batch.rows()` holds the batch.
`find_each` and `find_in_batches` take no bound and answer in key order. Over a composite key ([models-and-types, section 89](models-and-types.md#89-composite-primary-keys)) the walk orders by every key column; a batch's relation is a range over them (`a > ? OR (a = ? AND b > ?)`), or `(a = ? AND b = ?) OR ..` when the query has a condition or the batch is loaded.

## 91. An explicit lock version, `touch` on a polymorphic reference, stamps before hooks

Rails lets a record say which lock version the row must hold (`car.lock_version = 42; car.save`):
here the changeset of a `#[lock_version]` model takes `expect_lock_version`, and a row holding
another version is `Error::Stale`. A version other than the record's is a change: `changes()` has it, and an
update that sets nothing else is sent. 0 is the version of a row that holds NULL. A `#[polymorphic(A, B, touch)]` field touches its target the way
`belongs_to(.., touch)` does, and a move to another target (or another class) touches both. And
a model with hooks gets `created_at` and `updated_at` set before `before_create` runs, so a hook
can read them (`self.born_at = created_at`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "cars")]
# pub struct Car {
#     pub id: Id<Car>,
#     pub name: String,
#     #[lock_version]
#     pub lock_version: i32,
#     #[timestamp(updated)]
#     pub updated_at: NaiveDateTime,
# }
# #[model(table_name = "toys")]
# pub struct Toy {
#     pub id: Id<Toy>,
#     #[timestamp(updated)]
#     pub updated_at: NaiveDateTime,
# }
# #[model(table_name = "people", callbacks)]
# pub struct Person {
#     pub id: Id<Person>,
#     pub born_at: Option<NaiveDateTime>,
#     #[timestamp(created)]
#     pub created_at: NaiveDateTime,
# }
#[model(table_name = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[polymorphic(Car, Toy, touch)]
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
let stale = car.change().set(Car::name, "zyke").expect_lock_version(42).update().on(tx).await.unwrap_err();
assert_eq!(stale.label(), "stale");

// `belongs_to :wheelable, polymorphic: true, touch: true`
wheel.change().set(Wheel::wheelable, WheelWheelable::from(toy.id)).update().on(tx).await?; // old car and new toy touched
# Ok(()) }
```

A `counter_cache` count (up or down) also moves the parent's lock version, and a parent deleted with its `dependent` children checks its own version first. `tests/suite_g/grp_in_m/lt_features.rs` runs this page on SQLite and Postgres (`guide_lt_page`).

## 96. A through writer reads its link with the link's scope

`has_one :club, through: :current_membership` where `current_membership` is `has_one
:current_membership, -> { where(type: 1) }` reaches one of a member's several membership
rows. The writers of [section 49](#49-association-writers) (`set`, `create`, `clear`) go through the link the same way a read
does: `member.assoc(Member::club).set(&club).on(&db)` retargets the `kind = 1` row (or inserts one
that carries `kind = 1`), and `clear` removes that row only; a row of another kind is never
read, retargeted or deleted. The same holds for the `has_many … through` writers (`push`,
`delete`, `replace`) over a scoped first link.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "clubs")]
# pub struct Club { pub id: Id<Club>, pub name: String }
# #[model(table_name = "memberships")]
# #[belongs_to(club: Club)]
# #[belongs_to(member: Member)]
# pub struct Membership { pub id: Id<Membership>, pub club_id: Id<Club>, pub member_id: Id<Member>, pub kind: i32 }
#[model(table_name = "members")]
#[has_one(current: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::kind.eq(1)))]
#[has_one(club: Club, through = current, source = club)]
pub struct Member { pub id: Id<Member>, pub name: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let member: Member = any();
# let b: Club = any();
// member has a kind-0 row and a kind-1 row
member.assoc(Member::club).set(&b).on(db).await?;   // the kind-1 row now points at b
member.assoc(Member::club).clear().on(db).await?;     // the kind-1 row is gone, the kind-0 row stays
# Ok(()) }
```

A nested child of a relation that has an inverse ([declared or found](associations.md#75-bi-directional-relations))
already has its owner when its rules run (Rails sets the inverse while building), so
`#[validate(presence)]` on the child's foreign key holds although the owner has no key yet; the same
relation with `inverse_of = false` fails with `Plain items owner can't be blank` (filed under the relation's name). A key (`Id<M>`) is never blank, only a missing one.
A record attached with `Graph::has_many` or `has_one` follows the same rule, at every level. Under a stored owner the
child gets its key either way, so the rule holds.

`tests/suite_c/grp_m2_q5/na_features.rs` runs this page on SQLite and Postgres (`guide_na_page`).

## 99. Counters on a polymorphic reference, merged `from` and aliased joins

A polymorphic `belongs_to` keeps its parents' count column too: `counter_cache = col` on the
`#[polymorphic]` field. Every target carries the column (a model without it is a compile error).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "cars")]
# pub struct Car { pub id: Id<Car>, pub wheels_count: Option<i32> }
#[model(table_name = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[polymorphic(Aircraft, Car, counter_cache = wheels_count)]
    pub wheelable: WheelWheelable,
}

#[model(table_name = "aircraft")]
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
Wheel::new().set(Wheel::wheelable, WheelWheelable::from(aircraft.id)).create().on(db).await?;  // aircraft.wheels_count + 1
wheel.clone().change().set(Wheel::wheelable, WheelWheelable::from(car.id)).update().on(db).await?;     // aircraft - 1, car + 1
wheel.destroy().on(db).await?;                                                      // car - 1
Aircraft::counters([aircraft.id]).reset(Aircraft::wheels).update().on(db).await?;  // recount
# Ok(()) }
```

`Query::merge` takes the merged query's `from_query` when the left side has none (Rails
`Post.all.merge(Post.from(..))`); `merge_joined`, which merges another model's query, never does.

A merged join to a table the query already reads is read under an alias, the way Rails names it:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Categorization>(&db).await?; run(&db).await }
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "posts")]
# #[belongs_to(author: Author)]
# #[has_many(categorizations: Categorization, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>> }
# #[model(table_name = "categorizations")]
# #[belongs_to(author: Author)]
# pub struct Categorization { pub id: Id<Categorization>, pub post_id: Option<Id<Post>>, pub author_id: Option<Id<Author>> }
# async fn run(db: &Db) -> Result<()> {
Post::query()
    .joins(Post::author)
    .joins(Post::categorizations)
    .merge_joined(Categorization::query().joins(Categorization::author));
// ... INNER JOIN "authors" ON ..  INNER JOIN "categorizations" ON ..
//     INNER JOIN "authors" AS "authors_categorizations" ON "authors_categorizations"."id" = "categorizations"."author_id"
# Ok(()) }
```

A condition the merged query brings on the aliased table (`Categorization::query().joins(..).filter(Author::id.eq(1))`)
cannot be moved to the alias, so the query reports `Error::Unsupported` when it runs, never a wrong statement.

An aggregate-only select over an empty `IN` still runs: it is one row (`COUNT(*)` is `0`). On `none` it sends nothing and
has no row (Rails has no row for either). `Query::sum`, `count`, `minimum`, `maximum` and `average` (Rails' `calculate`) send nothing
over either.

`tests/suite_i/grp_aw_correlate/cd_features.rs` runs this page on SQLite and Postgres (`guide_morph_counter_page`,
`a_merged_join_to_a_table_already_read_is_aliased`, `a_merge_takes_the_from_of_the_merged_query`).

## 104. A relation scope that removes the default scope

A model's default scope is part of every relation that reaches it. A relation scope can take a condition of it off with `unscope`, or replace it with `rewhere` (Rails `has_many :all_bulbs, -> { unscope(where: :name) }`):

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
fn defaulty(q: Query<Bulb>) -> Query<Bulb> { q.filter(Bulb::name.eq("defaulty")) }

#[model(table_name = "cars")]
#[has_many(bulbs: Bulb, foreign_key = car_id)]                                   // WHERE name = 'defaulty' AND car_id = ?
#[has_many(all_bulbs: Bulb, foreign_key = car_id, scope = |q| q.unscope(Bulb::name))]   // WHERE car_id = ?
#[has_many(other_bulbs: Bulb, foreign_key = car_id,
           scope = |q| q.unscope(Bulb::name).filter(Bulb::name.eq("other")))]    // WHERE car_id = ? AND name = ?
#[has_many(old_bulbs: Bulb, foreign_key = car_id, scope = |q| q.rewhere(Bulb::name.eq("old")))]
pub struct Car { pub id: Id<Car> }

#[model(table_name = "bulbs", default_scope = defaulty)]
#[belongs_to(car: Car)]
pub struct Bulb { pub id: Id<Bulb>, pub car_id: Option<Id<Car>>, pub name: Option<String> }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let car: Car = any();
car.related(Car::all_bulbs).all().on(db).await?;                    // every bulb, the default scope's condition is gone
Car::query().includes(Car::all_bulbs).first().on(db).await?;            // the preload reads the same scope
# Ok(()) }
```

`unscope(column)` and `unscope(Clause::Where)` inside the scope act on the default scope under it (the owner's key stays); the scope's own conditions are added after. `related`, `includes`, `eager_load` and `joins` read the same scope. `tests/suite_j/grp_fixtures_ij/hm_features.rs` runs this page on SQLite and Postgres (`guide_unscope_relation_page`).

## 105. A through that keeps a count, writes a polymorphic source, and unscopes

`has_many :tags, through: :taggings` moves the counters the way Rails does when its join rows go.
A plain unlink (`delete`, `clear`, `replace`) takes the join model's own counter caches down
(`Tagging belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`). A through that
names `counter_cache = col` and a `dependent` keeps its own count as well: `dependent = delete`
(Rails `dependent: :destroy`) and `dependent = nullify` take the removed rows off `col`.

A through over a polymorphic source writes the target's type with its key, so `create`, `push`,
`replace` and `delete` work and find only the join rows of that type.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
# #[model(table_name = "ht_posts")]
#[has_many(taggings: Tagging, as = taggable, counter_cache = tags_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(tags_with_destroy: Tag, through = taggings, source = tag, dependent = delete,
    counter_cache = tags_with_destroy_count)]
#[has_many(all_readers: Reader, foreign_key = post_id, scope = |q| q.unscope(Reader::skimmer))]
pub struct Post {
#     pub id: Id<Post>,
#     #[column(default)]
#     pub tags_count: i32,
#     #[column(default)]
#     pub tags_with_destroy_count: i32,
    /* .. */
}
# #[model(table_name = "ht_tags")]
# #[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_many(tagged_posts: Post, through = taggings, source = taggable, source_type = Post)]
pub struct Tag {
#     pub id: Id<Tag>,
#     pub name: String,
    /* .. */
}
# #[model(table_name = "ht_taggings")]
# #[belongs_to(tag: Tag)]
# pub struct Tagging {
#     pub id: Id<Tagging>,
#     pub tag_id: Option<Id<Tag>>,
#     #[polymorphic(Post, counter_cache = tags_count)]
#     pub taggable: TaggingTaggable,
# }
# #[model(table_name = "ht_readers", default_scope = skimmers)]
# pub struct Reader { pub id: Id<Reader>, pub post_id: Id<Post>, pub skimmer: bool }
# fn skimmers(q: Query<Reader>) -> Query<Reader> { q.filter(Reader::skimmer.eq(true)) }
# #[model(table_name = "ht_nums")]
# pub struct Num { pub id: Id<Num>, pub n: i32 }
# fn main() {}
# async fn run(db: &Db, post: Post, tag: Tag) -> Result<()> {

post.assoc(Post::tags).delete(&tag).on(db).await?;              // tags_count - 1
post.assoc(Post::tags_with_destroy).delete(&tag).on(db).await?; // tags_count - 1 and tags_with_destroy_count - 1
tag.assoc(Tag::tagged_posts).create(Post::new()).on(db).await?; // taggable_type = 'Post', taggable_id = the post
tag.assoc(Tag::tagged_posts).replace(&[]).on(db).await?;        // every post's tags_count - 1
post.related(Post::all_readers).all().on(db).await?;              // reads past `default_scope { where(skimmer: true) }`
Num::query().distinct().sum(Num::n).on(db).await?;              // SUM(DISTINCT n)
# Ok(()) }
```

A relation scope that unscopes a column takes the target's default-scope conditions on it off the
link; one that unscopes `Clause::Order` drops the order of the links before it (a `DISTINCT`
through over an ordered first link would otherwise sort by a column that is not selected).

`tests/suite_j/grp_fixtures_ij/ht_features.rs` runs this page on SQLite and Postgres (`guide_ht_page`,
`a_scope_that_unscopes_reads_past_the_default_scope`).

## 107. Preloading rows you already hold, and what a preloader here does not do

`Query::preload_onto(rows).on(db)` runs a query's `.includes(..)` relations over rows already read, one
statement per relation per level (relations that read the same rows share one), so Rails' `Preloader.new(records:, associations:).call` over
one model is `Model::query().includes(a).includes(b).preload_onto(rows).on(&db)`. A nested include is
`.includes(Author::published_author.includes(PublishedAuthor::books))`, and each relation reads its
target's own type: two models over one table stay two types.

It takes rows of one model; `Preloader` ([section 109](#109-a-preloader-over-rows-you-hold-and-an-optional-polymorphic-reference))
loads rows of several models together. Both read composite keys and take a pool of records already in hand
(Rails `available_records:`). What neither does: name a relation by text
(Rails `associations: :author`), or take one list that mixes rows of two models.

## 109. A preloader over rows you hold, and an optional polymorphic reference

`Query::preload_onto` ([section 87](#87-preloading-rows-you-already-hold)) loads a query's relations for rows already in hand. `Preloader` is the same call without a query (Rails `Preloader.new(records:, associations:, available_records:).call`), and a relation can be given target rows that stand in for the statement:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let posts: Vec<Post> = any();
# let authors: Vec<Author> = any();
let posts = Preloader::on(posts)                              // rows you hold
    .includes(Post::author.available(authors))                    // authors you already hold: no statement for their keys
    .includes(Post::comments)
    .run().on(db).await?;
posts[0].author();                                            // the loaded rows come back in the order given
# Ok(()) }
```

`available` takes the target rows of a `belongs_to` or `has_one` (a `has_many` has no such method: a collection is always read). A parent whose key a pool row carries gets that row, and its key leaves the `IN` list; when every key is covered no statement is sent. On a `has_one … through` the pool covers the last link; the links before it are read. The pool is not used when the link has a relation scope or a polymorphic type test, or when the include has a `filter` or `order`: the statement is sent as usual (Rails "queries when scoped"). A pool is per relation, so rows of two classes (`Essay::category` and `Essay::author`) are two `available` calls.

Rows of several models load together with `also`: includes that read the same target, key and scope are one statement over the union of their keys (Rails' grouped preloader).

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::Preloader;
# #[model(table_name = "posts")]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author> }
# fn main() {}
# async fn run(db: &Db, books: Vec<Book>, posts: Vec<Post>) -> Result<()> {
let (books, posts) = Preloader::on(books).includes(Book::author)
    .also(Preloader::on(posts).includes(Post::author))
    .run().on(db).await?;                                          // one statement for the authors of both
# let _ = (books, posts);
# Ok(()) }
```

Two relations of one preloader that read the same rows share a statement too, and so do nested includes and the links of a `through` (not one read in a joined statement, [section 87](#87-preloading-rows-you-already-hold)). The result of `also` is the pair of the two results (nested for more: `((a, b), c)`).

A polymorphic reference can be optional (Rails `belongs_to :target, polymorphic: true, optional: true`): declare the field `Option<..>`; both columns are then nullable together.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "books")]
# pub struct Book { pub id: Id<Book>, pub title: String }
#[model(table_name = "pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[polymorphic(Post, Book)]
    pub target: Option<Subject>,
    pub note: String,
}
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
# let pin: Pin = any();
Pin::new().set(Pin::note, "loose").create().on(db).await?;                   // both columns NULL: `target` is None
Pin::new().set(Pin::note, "on a post").set(Pin::target, post.id).create().on(db).await?;
pin.change().set(Pin::target, None).update().on(db).await?;                  // clears kind and key together
Pin::filter(Pin::target.none()).all().on(db).await?;               // WHERE target_id IS NULL, also `is_null()`
Pin::query().includes(Pin::target).all().on(db).await?;                // pin.target(): Option<&SubjectRecord>; a gone target is None too
# Ok(()) }
```

A key without a kind, or a kind without a key, is `Error::Decode`; an empty kind reads as no reference, whatever the key (Rails reads `sponsorable_type: ""` as nil). `#[has_many(pins: Pin, as = target, dependent = nullify)]` clears both columns of the target's pins when the owner is deleted; it needs the target's field to be optional, which the compiler checks. `tests/suite_c/grp_m2_q5/pl_features.rs` runs this page on SQLite and Postgres (`guide_preloader_page`, `guide_optional_morph_page`).

## 114. A table read twice by `eager_load`, and joins inside relation scopes

`eager_load(rel)` joins the target under its own table name, or, when the target is a table the query already
reads (`Comment.children`, `Citation.citations`, `Firm.clients`), under the alias Rails gives it
(`children_comments`). A typed column then still names the owner's table.
`eager_load_as::<Alias, _, _>(rel)` joins the target under a declared alias, reads
the target's rows from it, and puts the alias in the query's scope, so a condition or an order on
the joined rows is `Alias::col(Node::label)`. Name the alias as Rails does;
the relation must be a single link.

A relation scope that joins (`-> { left_joins(:kind).where(kinds: { name: "hot" }) }`) is read by
`includes`, `related`, `exists`, `joins` and `eager_load`. As Rails does, a preload and `related` write
the scope's conditions in the `WHERE`, while `joins`, `eager_load` and an `exists()` in a `filter` (Rails
`where.associated`, a join too) write the conditions on the
joined tables into the `ON` of the scope's last join: over a `LEFT JOIN` they narrow the joined
`kinds`, not the items. A table the scope joins and the statement already reads is joined again under Rails' alias.
When it is the relation's own target that the statement already reads, the relation is read under Rails' alias, and its
scope's join starts from that alias.
A write path (`dependent`) over such a relation is `Unsupported`.

Two joins are one when they are the same relation from the same table, not when they read the same table:
`Tag::query().joins(Tag::posts).joins(Tag::taggings)` joins `taggings` twice (`posts` goes through it), so it repeats a
tag for every pair, as in Rails. An `eager_load` reads its own join and never the narrower one of another relation.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
#     let db = memory_db().await;
#     create_table::<Node>(&db).await?;
#     create_table::<Kind>(&db).await?;
#     create_table::<Shop>(&db).await?;
#     create_table::<Item>(&db).await?;
#     let root = Node::new().set(Node::label, "root").create().on(&db).await?;
#     root.assoc(Node::children).create_all([Node::new().set(Node::label, "a"), Node::new().set(Node::label, "b")]).on(&db).await?;
#     let hot = Kind::new().set(Kind::name, "hot").create().on(&db).await?;
#     let north = Shop::new().set(Shop::name, "North").create().on(&db).await?;
#     north.assoc(Shop::items).create(Item::new().set(Item::name, "Tea").set(Item::kind_id, hot.id)).on(&db).await?;
#     north.assoc(Shop::items).create(Item::new().set(Item::name, "Mug")).on(&db).await?;
#     run(&db).await
# }
# #[model(table_name = "js_nodes")]
# #[has_many(children: Node, foreign_key = parent_id)]
# #[belongs_to(parent: Node, foreign_key = parent_id)]
# pub struct Node { pub id: Id<Node>, pub parent_id: Option<Id<Node>>, pub label: String }
# #[model(table_name = "js_kinds")]
# pub struct Kind { pub id: Id<Kind>, pub name: String }
# #[model(table_name = "js_shops")]
# #[has_many(items: Item, foreign_key = shop_id)]
# #[has_many(hot_items: Item, foreign_key = shop_id,
#     scope = |q| q.left_joins(Item::kind).filter(Kind::name.eq("hot")))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "js_items")]
# #[belongs_to(shop: Shop)]
# #[belongs_to(kind: Kind)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub kind_id: Option<Id<Kind>>, pub name: String }
# loco_orm::alias!(pub ChildNodes = Node as "children_js_nodes");
# async fn run(db: &Db) -> Result<()> {
// loco_orm::alias!(pub ChildNodes = Node as "children_js_nodes");

let nodes = Node::query()
    .eager_load_as::<ChildNodes, _, _>(Node::children)   // LEFT JOIN js_nodes AS children_js_nodes
    .filter(ChildNodes::col(Node::label).eq("a"))        // a condition on the joined rows
    .all().on(db)
    .await?;
assert_eq!(nodes[0].children().len(), 1);

// #[has_many(hot_items: Item, foreign_key = shop_id,
//     scope = |q| q.left_joins(Item::kind).filter(Kind::name.eq("hot")))]
let preloaded = Shop::query().includes(Shop::hot_items).all().on(db).await?;         // JOIN in the preload
let eager = Shop::query().eager_load(Shop::hot_items).all().on(db).await?;       // kinds.name in the ON
let any = Shop::query().filter(Shop::hot_items.exists()).distinct().all().on(db).await?;
assert_eq!((preloaded[0].hot_items().len(), eager[0].hot_items().len(), any.len()), (1, 2, 1));
# Ok(()) }
```

`tests/suite_g/grp_in_m/js_features.rs` runs this page on SQLite and Postgres (`guide_js_page`) and snapshots the
statements. A `default_scope` that joins (`joins(..)`) is built: see [querying, section 355](querying.md#355-a-default_scope-that-joins-and-joining-to-a-scoped-model). So is the same-statement eager default
(`includes(..).references(..)` that also loads the association): [section 356](#356-default_eager_load-the-association-comes-from-the-scopes-own-join).

## 122. Nested habtm, `set_ids` in the update, polymorphic columns, aggregates

**Nested attributes over a `has_and_belongs_to_many`.** `nested(..)` takes the options it takes on a
`has_many` (`allow_destroy`, `limit`, `reject_if`, `reject_all_blank`, `index_errors`; `update_only`
is for a single record). A new entry inserts the target and its join row; an `id` updates that
target among the owner's own linked ones (another owner's target is `Error::NestedNotFound`);
`_destroy` removes the join row and leaves the target.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "hcf_crews", params)]
# #[has_and_belongs_to_many(members: Member, join_table = "hcf_crews_members", nested(allow_destroy, limit = 2))]
# pub struct Crew { pub id: Id<Crew>, pub name: String }
# #[model(table_name = "hcf_members", params)]
# #[has_and_belongs_to_many(crews: Crew, join_table = "hcf_crews_members")]
# pub struct Member { pub id: Id<Member>, pub name: Option<String> }
# #[derive(serde::Deserialize)]
# pub struct Form { pub members: NestedMany<MemberParams> }
# async fn run(db: &Db) -> Result<()> {
# let crew: Crew = any();
# let form: Form = any();
Graph::of(&crew).nested(Crew::members, form.members).save().on(db).await?;
# Ok(()) }
```

**`set_ids` with the update.** `author.update(name: .., post_ids: [..])` is one transaction in Rails;
here it is `Graph::update(..).set_ids(..)`. The row is validated first; the collection is replaced
inside the graph's transaction, so a missing key undoes the row update as well.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "hcf_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# pub struct Author { pub id: Id<Author>, pub name: Option<String> }
# #[model(table_name = "hcf_posts")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let author: Author = any();
# let post: Post = any();
Graph::update(author.change().set(Author::name, "Dave"))
    .set_ids(Author::posts, [post.id])   // a has_many, a through or a habtm
    .save().on(db)
    .await?;
# Ok(()) }
```

**`foreign_type` and `foreign_key` on a polymorphic reference.** A `#[polymorphic]` field owns two
columns, `<field>_type` and `<field>_id`; name others with `foreign_type = col, foreign_key = col`.
The `as` side may state them again, and a disagreement is a compile error. `foreign_type_of(field)`
and `foreign_key_of(field)` are Rails' `reflection.foreign_type` / `foreign_key` of the reference;
`RelationInfo::type_column` is `type` of the `as` link.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "hcf_images")]
# pub struct Image {
#     pub id: Id<Image>,
#     #[polymorphic(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
#     pub imageable: Imageable,
# }
# #[model(table_name = "hcf_docs")]
# #[has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)]
# pub struct Doc { pub id: Id<Doc>, pub title: String }
# async fn run(db: &Db) -> Result<()> {
# let doc: Doc = any();
// #[polymorphic(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
// pub imageable: Imageable,
// on Doc: has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)
doc.related(Doc::images).all().on(db).await?;
# Ok(()) }
```

**Aggregates and counter caches.** `Composed::aggregate()` is the reflection of a `composed_of`
(`aggregate_of::<Model, Value>()`): its name, the value class, the `(column, attribute)` mapping
and `allow_nil`. `counter_cache(column = col, active = false)` on a `has_many` is
`counter_cache: { column:, active: false }`: `RelationInfo::counter_cache` names the column,
`counter_cache_active` is false, and `size` counts rows. `RelationInfo::try_association_primary_key()`
and `try_active_record_primary_key()` raise `Error::UnknownPrimaryKey { model, table }` for a model
without a key, as Rails' readers do.

`tests/suite_j/grp_fixtures_ij/hc_features.rs` runs this page on SQLite and Postgres (`guide_nested_habtm`,
`guide_set_ids`, `guide_foreign_type`, `aggregates_and_counter_caches_and_keyless_targets_are_reflected`).

## 127. `disable_joins`: a `through` read one statement per link

`disable_joins` on a `through` relation is Rails' `disable_joins: true`: reading it sends one statement per
link instead of one `JOIN`. It is for a database or a sharding layout where the links live in tables that
cannot be joined; the rows are the same.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> {
#     let db = memory_db().await;
#     create_table::<Author>(&db).await?;
#     create_table::<Post>(&db).await?;
#     create_table::<Comment>(&db).await?;
#     let mary = Author::new().set(Author::name, "Mary").create().on(&db).await?;
#     for title in ["one", "two"] {
#         let post = mary.assoc(Author::posts).create(Post::new().set(Post::title, title)).on(&db).await?;
#         post.assoc(Post::comments).create(Comment::new().set(Comment::body, title)).on(&db).await?;
#     }
#     run(&db, &mary).await
# }
# #[model(table_name = "dj_authors")]
# #[has_many(posts: Post)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "dj_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# #[model(table_name = "dj_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db, mary: &Author) -> Result<()> {
// #[has_many(comments: Comment, through = posts, source = comments)]                    // one JOIN
// #[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]
// SELECT posts.id FROM posts WHERE posts.author_id = ?
// SELECT comments.* FROM comments WHERE comments.post_id IN (?, ?, ..)
let rows = mary.related(Author::no_joins_comments).order(Comment::id.asc()).all().on(db).await?;
let n = mary.related(Author::no_joins_comments).count().on(db).await?;   // the same two statements, `COUNT(*)`
assert_eq!((rows.len(), n), (2, 2));
# Ok(()) }
```

`related(..)` is still a query: `filter`, `order`, `limit`, `count`, `first`, `select(..)` apply to the
target. The links before the last are read when a terminal method runs, each by the ids the one before
returned (deduplicated, in the order read, `= ?` for one id and `IN (..)` for several); the last link
is the query's own `WHERE <key> IN (..)`. An owner with no rows on a link costs the statements up to that
link: the next one is not sent. A scope on a link (`scope = |q| ..`) filters and orders that link's
statement, and the relation's own scope the last one, as it does for a joined read.

- **Order.** When the link before the last is ordered and the relation's scope has no order, the last
  statement carries no `ORDER BY`, `LIMIT` or `OFFSET`: the rows are put in the order of the ids and
  `limit(n)` / `first()` are taken in memory (Rails' `DisableJoinsAssociationRelation`). An `order(..)` or
  `reorder(..)` you add orders the rows of one id, as in Rails. A relation scope that orders keeps SQL order, and `reorder`
  replaces it. Such a relation cannot be nested in another statement (`in_query`): that is `Error::Unsupported`, read its `ids()` first.
- **Through a `disable_joins` relation.** A relation declared through another `disable_joins`
  relation reads one statement per link of the whole chain (`no_joins_ratings` is three).
- **`includes(..)`.** `Author::query().includes(Author::no_joins_comments)` reads the owners, then one statement
  per link over every owner's key (no join), and each owner is given its rows. `joins`, `eager_load` and `exists`
  over the relation still join its tables, as in Rails.
- **Keys.** The intermediate columns are read without a model: integer, text and uuid keys, composite
  links as row values (`(shop_id, order_id) IN ..`).
- `disable_joins` without `through` is a compile error.

`tests/suite_f/grp_d1838_dy/dj_features.rs` runs this page on SQLite and Postgres (`guide_page`).

## 133. Composite keys end to end: key order and `through` writers

A composite key is the tuple of its columns' types, and the key's order is the one `primary_key = (..)` names, not
the order the struct declares its fields in (Rails' `self.primary_key = [:shop_id, :id]` over a table whose
columns start with `id`):

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table_name = "carts", primary_key = (shop_id, id))]
pub struct Cart { pub id: i64, pub shop_id: i64, pub title: Option<String> }

# async fn run(db: &Db) -> Result<()> {
Cart::query().first().on(db).await?;      // ORDER BY shop_id ASC, id ASC LIMIT ?
Cart::find((2, 1)).on(db).await?;       // WHERE shop_id = ? AND id = ? LIMIT ?
# Ok(()) }
```

A `has_many … through` whose hops are composite writes the join row from both links. A column both links name
(a sharded join table's `blog_id`) is set once:

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table_name = "posts", primary_key = (blog_id, id))]
#[has_many(post_tags: PostTag, foreign_key = (blog_id, post_id))]
#[has_many(tags: Tag, through = post_tags, source = tag)]
pub struct Post { pub blog_id: i32, #[column(default)] pub id: i64, pub title: String }

#[model(table_name = "post_tags", primary_key = (blog_id, id))]
#[belongs_to(post: Post, foreign_key = (blog_id, post_id))]
#[belongs_to(tag: Tag, foreign_key = (blog_id, tag_id))]
pub struct PostTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub post_id: Option<i64>,
    pub tag_id: Option<i64>,
}

#[model(table_name = "tags", primary_key = (blog_id, id))]
pub struct Tag { pub blog_id: i32, #[column(default)] pub id: i64, pub name: String }

# async fn run(db: &Db, post: Post, tag: Tag, rust: Tag) -> Result<()> {
post.assoc(Post::tags).push(&tag).on(db).await?;     // INSERT INTO post_tags (blog_id, post_id, tag_id) ..
post.assoc(Post::tags).create(Tag::new().set(Tag::blog_id, 7).set(Tag::name, "new")).on(db).await?;
post.assoc(Post::tags).replace(&[rust.clone()]).on(db).await?;
post.assoc(Post::tags).delete(&rust).on(db).await?;  // deletes this post's join row only
post.assoc(Post::tags).clear().on(db).await?;
# Ok(()) }
```

`dependent = nullify` over a composite link and `set` / `clear` of a singular `has_one … through` work the same way ([section 350](#350-composite-through-dependent--nullify-and-a-singular-set)).
Misuse a type can rule out does not compile: a composite key addressed by a scalar (`Book::find(1_i64).on(db)`), a
`foreign_key` whose arity differs from the key's (Rails' `CompositePrimaryKeyMismatchError`), and a subquery of
whole rows where one column is expected (`where(id: subquery)` on a composite model).
`tests/suite_i/grp_aw_correlate/ck_features.rs` runs this page on SQLite and Postgres (`guide_composite_through`).

## 135. Partial records, a common table or a select read as the model's table, loaded `pluck`

Rails `select(:id, :body)` returns models with only those attributes; reading another one raises
`MissingAttributeError`. `select_partial` is that read, typed: the rows are `Partial<M>`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
let rows = post.related(Post::comments)
    .order(Comment::id.asc())
    .select_partial((Comment::id, Comment::body))      // columns of Comment only, up to 8
    .all().on(db).await?;
rows[0].attribute_names();        // ["id", "body"]            Rails attributes.keys
rows[0].has(Comment::body);       // true                      Rails has_attribute?
rows[0].get(Comment::body)?;      // the value, at the column's own type (Option<T> if nullable)
rows[0].get(Comment::post_id);    // Err(Error::MissingAttribute { model: "Comment", column: "post_id" })
# Ok(()) }
```

`find_many` takes keys (Rails `select(:body).find([4, 2])`): the primary key joins the select list, the rows are in the
order of the keys unless the query has an order, and a key with no row is `Error::NotFound`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
let rows = Comment::query()
    .select_partial(Comment::body)
    .find_many([4, 2].map(Id::<Comment>::new)).on(db)
    .await?;
# let _ = rows;
# Ok(()) }
```

A column of another model, an expression or a name does not compile (use `select` for a tuple of
typed values). A `Partial` has no write API. A grouped read keeps its typed tuple:
`firm.related(Firm::clients).group(Client::firm_id).select(Client::firm_id)`, whose `count` is
Rails `size` (which loads the target for a grouped relation; the count is the same number) and whose
`all().len()` is `length`.

**A common table as the model's table.** Rails `Post.with(tagged: ..).from("tagged AS posts")` is
`Post::query().from_cte(&tagged)`: the statement carries the CTE and reads `FROM "tagged" AS "posts"`, so
the query's columns and conditions still name `posts.col`. `merge` carries it, and a merge that brings two
different definitions of one CTE name sends both (the database refuses them, as in Rails); one definition
twice is kept once.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Tagged>(&db).await?; run(&db).await }
# #[model(table_name = "ms_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String, pub tags_count: i32, pub note: Option<String> }
# #[model(table_name = "ms_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# #[model(table_name = "ms_tagged")]
# pub struct Tagged { #[primary_key] pub id: Id<Post>, pub title: String, pub tags_count: i32 }
# fn tagged() -> Query<Tagged, Tagged, ()> {
#     Query::<Tagged>::cte(Post::filter(Post::tags_count.gt(0)).select((Post::id, Post::title, Post::tags_count)))
# }
# async fn run(db: &Db) -> Result<()> {
# let tagged = tagged();
let ids = Post::filter(Post::tags_count.gt(1))
    .merge(Post::query().from_cte(&tagged))
    .select(Post::title).all().on(db).await?;
# Ok(()) }
```

**A select as a table with columns of its own.** `Query::<Shape>::derived(select)` reads
`SELECT .. FROM (<select>) AS "shape"`, where `Shape` is a shape model (as for `Query::cte`) whose fields are the
select's row: Rails `Comment.from(relation, "grouped_comments").group("type").average("post_count")`.

**Joining a select under an alias.** `join_derived::<Shape, _, _, _>(select, condition)` and `left_join_derived` read
`JOIN (<select>) AS "shape" ON ..` (Rails `posts.join(counts.as("counts")).on(..)`); `Shape`'s fields are the select's row,
and its columns can be read in the condition and the projection (they are `Option` after a left join).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Tally>(&db).await?; run(&db).await }
# #[model(table_name = "ms_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String, pub tags_count: i32, pub note: Option<String> }
# #[model(table_name = "ms_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# use loco_orm::sql::count;
# #[model(table_name = "ms_tally")]
# pub struct Tally { #[primary_key] pub n: i64, pub post: Id<Post> }
# async fn run(db: &Db) -> Result<()> {
let counts = Comment::query().group(Comment::post_id)
    .select((count().as_(Tally::n), Comment::post_id.as_(Tally::post)));
let rows = Post::query()
    .join_derived::<Tally, _, _, _>(counts, Tally::post.eq(Post::id))
    .order(Post::id.asc())
    .select((Post::title, Tally::n)).all().on(db).await?;   // posts with comments, and their counts
# Ok(()) }
```

**A loaded relation reads its rows.** `let loaded = query.load().on(&db).await?;` then
`loaded.pluck(Company::new_name)?` and `loaded.pick(..)?` send no statement; an aliased attribute is a second
const of the column, and a NULL in a column typed NOT NULL is `Error::Decode`.

`tests/suite_c/grp_m2_q5/ms_features.rs` runs this page on SQLite and Postgres (`guide_partial_records`, `guide_cte_as_table`).

## 136. Eager loading and preload statement shape

**A scope that reads the owner is preloaded one scope at a time.** Rails `has_many :posts_with_signature,
->(author) { where(..) }` is `scope_with = |q, owner| ..`. `includes(..)` of it sends the owners' statement
and one statement per distinct scope: owners whose scope renders the same share one
([section 197](#197-preloading-a-scope-that-reads-the-owner)). `eager_load`
of it is `Error::Configuration` ("The association scope 'x' is instance dependent ... Eager loading
instance dependent scopes is not supported."), since a join cannot see one owner at a time.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# use loco_orm::query_assertions::capture_queries;
# #[tokio::main] async fn main() -> Result<()> {
# let db = memory_db().await; create_table::<Shop>(&db).await?; create_table::<Item>(&db).await?;
# for name in ["Tea", "Tea", "Mug"] {
#     let shop = Shop::new().set(Shop::name, name).create().on(&db).await?;
#     for item in ["Tea tin", "Mug"] { Item::new().set(Item::shop_id, shop.id).set(Item::name, item).create().on(&db).await?; }
# }
# run(&db).await }
# #[model(table_name = "ep_shops")]
# #[has_many(own_items: Item, foreign_key = shop_id,
#     scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "ep_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
// Three shops, two of them with the same name: the shops, then one statement per scope.
let read = Shop::query().includes(Shop::own_items).order(Shop::id).all();
let (shops, sent) = capture_queries(read).on(db).await;
assert_eq!(sent.queries.len(), 3);
let shops = shops?;
let first: Vec<&str> = shops[0].own_items().iter().map(|i| i.name.as_str()).collect();
assert_eq!(first, ["Tea tin"]);
let refused = Shop::query().eager_load(Shop::own_items).all().on(db).await;
assert!(matches!(refused, Err(Error::Configuration(_))));
# Ok(()) }
```

**A limit over a joined collection cuts parents, not rows.** `eager_load(Post::author)` with a
`joins` / `left_joins` along a `has_many`, then `limit(n)`, picks the parents' keys first, as Rails'
`limited_ids_for` does. An eager load of a single relation with no collection join keeps the plain limit.

**Loaded rows cannot be asked again.** A relation's accessor exists only on a row read with that relation
(`.includes(..)`), and it is a plain method with no executor: a "no queries" read of it is guaranteed by the
types, so Rails' `assert_no_queries { record.assoc }` has no counterpart: a trybuild test shows the misuse does not compile.
A pool for `rel.available(..)` is typed by the relation, so a row of another model cannot be handed in.

**A `Preloader` reads a `through` hop by hop.** `Preloader::on(rows).includes(Shop::north_tags).includes(Shop::tags)` sends
one statement per link, each keyed by the previous link's rows, and merges the statements of equal shape
(here the `tags` read of both relations is one statement: three in all). `rel.available(pool)` on a
`through` covers the last link; the middle rows are still read. `Query::includes` of a `through` reads the same
way, one statement per link. Links with a composite key or a scope that joins or limits are read joined.

**A nested `eager_load` is one statement** (`Shop::query().eager_load(Shop::items.eager_load(Item::tags))`,
Rails' `JoinDependency`): every level is joined, the rows are deduplicated per level into the graph, and a
condition or order on a nested table compiles (`.filter(Tag::label.eq(..))`). `includes` on the same relation
(`Shop::items.includes(Item::tags)`) still preloads the next level, one statement more. A table the tree reads
twice is read under an alias, as Rails' `alias_tracker` names it: `<relation>_<parent table>`, then `_2`, `_3`
(`Shop::query().eager_load(Shop::items.eager_load(Item::tags)).eager_load(Shop::north_items.eager_load(Item::tags))`
reads `items` a second time as `"north_items_shops"` and the `tags` under it as `"tags_items"`; each branch is
read from its own join).
A typed column names the first visit; to filter or order by the second one, name its alias with `reads_alias`
([section 161](#161-naming-the-second-visit-of-an-eager-loaded-table-reads_alias)), or use `eager_load_as` for a
self-join of the root.

`tests/suite_h/grp_e3_filter/ep_features.rs` runs this page on SQLite and Postgres (`guide_owner_scope_preload`, `hop_by_hop`,
`limited_order`, `belongs_to_owner_scope`, `nested_eager_load`, `nested_alias_eager_load`).

## 140. Association writers over a held target

A Rails owner that has already loaded its `has_one` target replaces it without reading it again.
`set_over` is that assignment: you pass the record you hold.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
# #[model(table_name = "aw_captains")]
# #[has_one(ship: Ship, foreign_key = captain_id)]
# pub struct Captain { pub id: Id<Captain>, pub name: Option<String> }
# #[model(table_name = "aw_ships")]
# #[belongs_to(captain: Captain, foreign_key = captain_id)]
# pub struct Ship { pub id: Id<Ship>, pub name: Option<String>, pub captain_id: Option<Id<Captain>> }
# fn main() {}
# async fn run(db: &Db, captain: Captain, old: Ship, new: Ship) -> Result<()> {
// `captain.ship = new` while `captain` holds `old`
captain.assoc(Captain::ship).set_over(Some(&old), &new).on(db).await?;
# Ok(()) }
```

Assigning the held record sends nothing. Any other record replaces the held one as the relation's
`dependent` says (no `dependent`: its key is cleared) and is saved with the owner's key; no
`SELECT` of the current target is sent. `None` says the owner holds no target, so only the new
record is written. `set` is the same assignment for an owner that holds nothing: it reads the
current target first.

`clear_over(held)` is `firm.account = nil` over a held target: with `Some(&held)` the relation's
`dependent` runs on that one record (`delete` here destroys it, so its `before_destroy_in` runs inside
the same transaction) and no `SELECT` of the target is sent; with `None` nothing is sent and the
answer is `false`.

**A hook that reads before a delete.** `Callbacks::before_destroy_in(&self, db)` is `before_destroy`
with the executor the delete runs on, so a hook can look at the record's associations (Rails
`before_destroy { raise unless students.empty? }`). An `Err` stops the delete; it runs after
`before_destroy` and before the chain's `before_destroy` callbacks. Written with `E: Executor`, as here, it can
only read; with `E: Primary` it can write too, inside the delete's transaction.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Lesson>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Student>(&db).await?; run(&db).await }
# #[model(table_name = "au_lessons", callbacks)]
# #[has_many(students: Student, foreign_key = lesson_id)]
# pub struct Lesson { pub id: Id<Lesson> }
# #[model(table_name = "au_students")]
# pub struct Student { pub id: Id<Student>, pub lesson_id: Id<Lesson> }
# async fn run(db: &Db) -> Result<()> {
impl Callbacks for Lesson {
    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(Lesson::students).exists().on(db).await? {
            return Err(Error::aborted::<Lesson>(Op::Delete));
        }
        Ok(())
    }
}
# Ok(()) }
```

`tests/suite_i/grp_aw_correlate/aw_features.rs` runs this page on SQLite and Postgres (`guide_example`).

### Joining without the target's default scope

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "uc_posts")]
# #[has_many(special_comments: SpecialComment, foreign_key = post_id)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "uc_comments")]
# pub struct SpecialComment { pub id: Id<SpecialComment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
// Rails: SpecialComment.unscoped { Post.joins(:special_comments) }
let posts = Post::query().join_unscoped(Post::special_comments).all().on(db).await?;
let comments = post.related_unscoped(Post::special_comments).all().on(db).await?;
let eager = Post::query().includes(Post::special_comments.unscoped()).all().on(db).await?;
# Ok(()) }
```

The STI `type IN (...)` condition and the soft-delete term stay; only the target's `default_scope` filter comes off. `join_unscoped` is an `INNER` join and `left_join_unscoped` a `LEFT` one; both also drop the scope's own joins ([querying, section 355](querying.md#355-a-default_scope-that-joins-and-joining-to-a-scoped-model)). `tests/suite_d/grp_st_w4/t3_features.rs` (`unscoped_association`) runs this on SQLite and Postgres.

### 140.5 Collection counters and commit-callback dedupe

A `has_many` with `counter_cache = col` moves the owner's counter on `create` (+1), `delete` /
`destroy` (-n), `clear` and `delete_all(Dependent::DeleteAll)` (-n; with no child hook that needs the
rows a delete is one `DELETE` and one `UPDATE`; a `clear` that sets the key to NULL reads the children and
updates each). When the child's own `belongs_to` or `polymorphic` already keeps the same
column, only that side moves it (Rails `inverse_updates_counter_cache?`). `push` of a stored child, `replace`
and a `Graph` move it as well. Inside a transaction, writes to one record (same model, same key) from separate instances run their
`after_commit` / `before_commit` callbacks once, for the last instance: a create followed by an
update is one `Create` hearing the final state, and a delete wins over any other op.

## 145. Reading a graph before it is saved

`Graph::targets(relation)` answers the records attached under a relation, oldest first, before
anything is written (Rails' `shop.items` on a record being built). Each entry is a typed draft,
never a model value: `new_record()` tells a create shape from a stored record, `marked_for_destruction()`
reads a `Destroy(..)` mark, and `get(Item::name)` reads a column a new record will be written with.
Nothing is read from the database.

```rust
# use loco_orm::prelude::*;
# use loco_orm::Graph;
# fn main() {}
# #[model(table_name = "shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String }
# #[model(table_name = "items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn guide_targets_page(db: &Db) -> Result<()> {
let graph = Graph::create(Shop::new().set(Shop::name, "North"))
    .has_many(Shop::items, Item::new().set(Item::name, "Tea"))
    .has_many(Shop::items, Item::new().set(Item::name, "Mug"));
let names: Vec<Option<String>> = graph.targets(Shop::items).iter().map(|t| t.get(Item::name)).collect();
# let _ = names;
let shop = graph.save().on(db).await?;
# let _ = shop;
# Ok(()) }
```

A draft that Rails would `mark_for_destruction` is `Graph::create(shape).mark_for_destruction()` (a stored record is `Destroy(record)`): under a relation with `autosave` it is not validated and never written, and it counts for no rule. Without `autosave` Rails does not look at the mark, and the record is validated and saved. `graph.validate_presence_of(Boy::face)` and `validate_absence_of(Boy::interests)` are `validates_presence_of` / `validates_absence_of` over what is attached, marked ones left out.

## 147. `dependent = restrict_with_error`

Rails' `dependent: :restrict_with_error` refuses to destroy a parent that still has children and puts a message on the
parent's `errors` instead of raising. Here the same option answers the destroy with `Err(Error::Validation)`; nothing is
deleted, and the message is Rails' base error:

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
#[model(table_name = "firms")]
#[has_many(clients: Client, dependent = restrict_with_error)]
#[has_one(account: Account, dependent = restrict_with_error)]
pub struct Firm {
#     pub id: Id<Firm>,
#     pub name: String,
    /* .. */
}
# #[model(table_name = "clients")]
# #[belongs_to(firm: Firm)]
# pub struct Client { pub id: Id<Client>, pub firm_id: Id<Firm> }
# #[model(table_name = "accounts")]
# #[belongs_to(firm: Firm)]
# pub struct Account { pub id: Id<Account>, pub firm_id: Id<Firm> }
# fn main() {}
# async fn run(db: &Db, firm: Firm) -> Result<()> {

let err = firm.destroy().on(db).await.unwrap_err();
let errors = err.validation().unwrap();
assert_eq!(
    errors.full_messages(),
    ["Cannot delete record because dependent clients exist"]
); // has_one: "Cannot delete record because a dependent account exists"
# Ok(()) }
```

`dependent = restrict_with_exception` is `Error::DeleteRestricted`, Rails' `DeleteRestrictionError`, and `dependent =
restrict` is `Error::ForeignKeyViolation`. On a `through`
association the check runs on the target rows the join reaches, as for `restrict` (`tests/suite_b/grp_a1_au/ag_features.rs` covers it). The relation name is humanized (`line_items` is
`line items`). `Messages::translate::<Firm>(errors)` rewrites the message under the app's own text and relation name
([section 154](#154-unsaved-records-translated-names-and-belongs_to-default)).

## 148. A scope on one link of a `through`

A relation's `scope = |q: Query<Target>| ..` conditions the last table a `through` reaches. Rails' `-> { where(posts: { title: [..] }) }` on a through names an *intermediate* table instead; loco-orm spells that `scope_on = |q: Query<Link>| ..`. The closure's model annotation picks the link: the first hop that reaches `Link`'s table receives the filter, on `related`, `joins` and `includes` alike.

```text
#[has_many(misc_post_first_blue_tags: Tag, through = posts, source = first_blue_tags,
    scope_on = |q: Query<Post>| q.filter(Post::title.in_list(MISC_TITLES.map(String::from))))]
```

Naming a model no link of the relation reaches panics the first time the relation is read (not when it is declared), never silently drops the condition.

## 154. Unsaved records, translated names, and `belongs_to default:`

**`unsaved`.** `Post::new().set(Post::title, "x").unsaved(&db)` (with `use loco_orm::NewRow`) is Rails' `Post.new(title: "x")` held as a value
(`Unsaved<Post>`): each column as the shape sets it, else the value the model's default scope pins it to, else the
table's own literal default, else NULL. The table's default is read as the column's
type, whatever that is (a date, `jsonb`, an array, a range); a time without an offset is a wall time in the pool's
`default_timezone`; a default the database computes (`now()`) is not known before the insert, so it is NULL. As in
Rails, two unsaved records are equal when both have the same key set; one without a key equals only itself and its
clones. The table defaults are read once per table per `Db`, cached, and
kept out of statement hooks and logs; a migration clears the cache.

**Translated names.** `Messages` takes the I18n names Rails reads from `activerecord.attributes.*`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::messages::Messages;
# use loco_orm::error::ValidationErrors;
# #[model(table_name = "qc_m_firms")]
# #[has_many(companies: Company, foreign_key = firm_id)]
# pub struct Firm { pub id: Id<Firm> }
# #[model(table_name = "qc_m_companies")]
# pub struct Company { pub id: Id<Company>, pub firm_id: Option<Id<Firm>> }
# #[model(table_name = "qc_m_people")]
# #[has_many(references: Reference, foreign_key = person_id)]
# pub struct Person { pub id: Id<Person> }
# #[model(table_name = "qc_m_references")]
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
delete record because dependent companies exist"), and `messages.translate::<Firm>(&errors)` writes a registered
relation name in place of the relation word, in the app's own text when it gave one (`%{record}` is the name).

**`belongs_to default`.** `#[belongs_to(developer: Developer, foreign_key = developer_id, default = first_developer)]`
names an async fn that picks the parent when the key is NULL, before validation, on create and on update:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Developer>(&db).await?; run(&db).await }
# use loco_orm::Model;
# #[model(table_name = "qc_developers")]
# pub struct Developer { pub id: Id<Developer>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
async fn first_developer<M: Model, E: Executor>(_draft: &Draft<'_, M>, db: &E) -> Result<Option<Id<Developer>>> {
    Ok(Developer::query().first().on(db).await?.map(|d| d.id))
}
# Ok(()) }
```

A key the write sets is kept; clearing it (`.set(Project::developer_id, None)`) takes the default again. A single-column
foreign key only.

## 156. A morph over a string id column (`id_text`)

```rust
# use loco_orm::prelude::*;
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author> }
# #[model(table_name = "ah_members")]
# pub struct AhMember { pub id: Id<AhMember> }
# #[model(table_name = "comments")]
# pub struct Comment {
#     pub id: Id<Comment>,
#[polymorphic(Author, AhMember, id_text)]
#     pub resource: CommentResource,
# }
# fn main() {}
```

`id_text` stores the target's key as text, for a `varchar` id column (Rails' `comments.resource_id` string
column). Reads parse the text back into the key (a value that does not parse is `Error::Decode`); filters
(`eq`, `any_of`) and preloads use the same text form.

A `has_many(.., as = ..)` or `has_one(.., as = ..)` over an `id_text` morph does not compile: it would compare the text column
with the key as a number, which PostgreSQL refuses.

### `primary_key = column` per target

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Essay>(&db).await?; run(&db).await }
# #[model(table_name = "qc_authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "qc_essays")]
# pub struct Essay {
#     pub id: Id<Essay>,
#[polymorphic(Author = "Author", primary_key = name)]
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
must be unique in the target table: on a duplicate a preload takes the first row. The other side names the same
column, as in Rails: `#[has_many(essays: Essay, as = writer, primary_key = name)]` on `Author` (without it, or
with another column, it does not compile). There is no `From` conversion of a target's key into the key
enum.

## 157. Preloading over rows that already carry the relation (`Row`)

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Row;
# async fn run(db: &Db) -> Result<()> {
# let tx: Db = any();
# let mary_post: Post = any();
let bob_row = Post::query().includes(Post::author).sole().on(db).await?;
let rows = Preloader::spec(Post::author)
    .over(vec![Row::Loaded(bob_row), Row::Plain(mary_post)])
    .run().on(&tx)
    .await?;
# Ok(()) }
```

`Preloader::spec(preload)` names the relations without rows; `.over(rows)` hands in a mix of `Row::Loaded(..)`,
a row that already has exactly those relations (an earlier preloader's output), and `Row::Plain(model)`. Loaded
rows pass through with no statement; the plain rows are loaded in one batch, and the result keeps the input
order. Rails: a preload over records of which some already have the association loaded.

`OverRows` is a `Participant`, so `.also(..)` groups it with other preloads. Compile-time only: a row's loaded
state is its type, there is no runtime "is it loaded" probe. To add more relations to rows that carry some, use
`Preloader::loaded(rows).includes(..)`. A loaded middle row of a `through` chain is given with
`rel.via_loaded(&owner, &middle)`, and the preload then starts at the link after it.

## 158. Nested attributes through `create_with` (`Query::create_with_nested`)

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_crews", params)]
# #[has_many(sailors: Sailor, foreign_key = crew_id, nested)]
# pub struct Crew { pub id: Id<Crew>, pub name: Option<String> }
# #[model(table_name = "qc_sailors", params)]
# pub struct Sailor { pub id: Id<Sailor>, pub name: Option<String>, pub crew_id: Option<Id<Crew>> }
# async fn run(db: &Db) -> Result<()> {
# let params: Vec<SailorParams> = any();
let crew = Crew::query()
    .filter(Crew::name.eq("Red"))
    .create_with_nested(Crew::sailors, vec![SailorParams::new().name("Ann")])
    .create(Crew::new())
    .on(db).await?;
let (crew, created) = Crew::query()
    .create_with_nested(Crew::sailors, params)
    .find_or_create_by(Crew::name.eq("Blue"), Crew::new().set(Crew::name, "Blue"))
    .on(db).await?;
# Ok(()) }
```

Rails `Parent.create_with(children_attributes: [..])` carries nested params on the relation's create shape. A
relation holds columns, not a graph, so `create_with_nested` answers a `ScopedGraph`: `.nested(..)` adds more
relations, `.create(new).on(db)` merges the pinned values (`filter(..)` equalities and `create_with`) under `new` and
saves the parent and children in one `Graph` save, and `.find_or_create_by(cond, new).on(db)` runs the lookup first, so
a hit saves nothing and returns `(row, false)`.

## 159. Reading a built row (`Built::read`)

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Tag>(&db).await?; run(&db).await }
# #[model(table_name = "qc_tags")]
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

## 161. Naming the second visit of an eager-loaded table (`reads_alias`)

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "author_addresses")]
# pub struct AuthorAddress { pub id: Id<AuthorAddress> }
# #[model(table_name = "authors")]
# #[belongs_to(author_address: AuthorAddress)]
# pub struct Author {
#     pub id: Id<Author>,
#     pub author_address_id: Option<Id<AuthorAddress>>,
#     pub post_id: Option<Id<Post>>,
# }
# #[model(table_name = "posts")]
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
    .order(AuthorAddressesAuthors::col(AuthorAddress::id).desc())
    .limit(3)
    .all().on(&tx)
    .await?;
# Ok(()) }
```

### Reading a result as row hashes

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run() -> Result<()> {
# let tx: Db = any();
let result = raw::select_all("SELECT id, title FROM posts ORDER BY id").run().on(&tx).await?;
assert!(result.includes_column("title"));
let first = result.first().unwrap();            // ResultRow: column name -> Cast
assert_eq!(first.keys(), ["id", "title"]);
let last_two = result.last_n(2);                // Vec<ResultRow>, in row order
let n = result.iter().len();                    // each without a block is a sized iterator
# let _ = (last_two, n);
# Ok(()) }
```

## 162. A polymorphic reference's changes

`change.morph_changed(Comment::author)` is `comment.author_changed?` of a `belongs_to :author,
polymorphic: true`: true when the changeset sets the reference's key column(s) or its kind column.
`saved.morph_previously_changed(Comment::author)` is `author_previously_changed?` of the `Saved` a
write answers. Moving from an `Author` to a `Company` with the same id still changes the kind column,
so both answer true.

```rust
# use loco_orm::prelude::*;
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author> }
# #[model(table_name = "companies")]
# pub struct Company { pub id: Id<Company> }
# #[model(table_name = "comments")]
# pub struct Comment {
#     pub id: Id<Comment>,
#     #[polymorphic(Author, Company)]
#     pub author: Option<CommentAuthor>,
# }
# fn main() {}
# async fn run(comment: Comment, id: Id<Company>) -> Result<()> {
# let db: Db = loco_orm::guide::bookstore::worlds::any();
let assigned = comment.change().set(Comment::author, Some(CommentAuthor::Company(id)));
assert!(assigned.morph_changed(Comment::author));
let saved = assigned.update_saved().on(&db).await?;
assert!(saved.morph_previously_changed(Comment::author));
# Ok(()) }
```

### A value the column type refuses

A custom `AttributeType` may refuse to serialise a value (`try_serialize` returns `Err`, Rails'
`serialize` raising). Rails serialises at save, not at assignment, so the value is the model's
value until then: it can be assigned again and read back, and only the write fails, with
`Error::Configuration`, before anything is sent.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Note>(&db).await?; run(&db).await }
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
# #[model(table_name = "held_notes")]
# pub struct Note {
#     pub id: Id<Note>,
#     pub body: Option<Attr<Picky>>,
# }
# async fn run(db: &Db) -> Result<()> {
let note = Note::new().set(Note::body, Attr::<Picky>("!first".into())).set(Note::body, Attr::<Picky>("!second".into()));
assert_eq!(note.attribute(Note::body).map(|a| a.0), Some("!second".to_owned()));
assert!(note.create().on(db).await.is_err());
# Ok(()) }
```

When one eager tree reaches a table twice, the first visit keeps the table name and the second is joined under
`<plural_name>_<parent table>` (Rails' alias, here `author_addresses_authors`). `reads_alias::<A>()` says the
statement filters or orders on that second visit: `A` is a declared `alias!` over the same table, and afterwards
`A::col(..)` is a legal term. It adds no join; it fails the query (an `Error`, not a silent string) when the
statement has no eager join of that table under that alias. A limit over the joined collection reads the
distinct parent keys first (SQLite: the key alone; PostgreSQL: the order expression `AS alias_0`, then the key).

### Group by an association

Rails `Item.group(:shop).count` answers the *shop records* with their counts. `group_by_relation` does the same
for a `belongs_to`: one grouped `COUNT(*)` over the foreign key (every column of a composite key), then the
records those keys name, in the order of the groups.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run() -> Result<()> {
# let tx: Db = any();
let counts: Vec<(Option<Shop>, i64)> = Item::query()
    .group_by_relation(Item::shop).on(&tx)
    .await?;
# let _ = counts;
# Ok(()) }
```

Conditions on the query narrow the rows counted. A group whose key is `NULL` or names no record is under `None`, as
Rails has it under `nil`; keys of several missing records are a `None` each, where Rails' hash keeps the last count. The
relation's key must be the target's key; a `through` relation is an `Unsupported` error.

## 163. Through relations: a link-table filter and `inverse_of`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "sx_companies")]
# #[has_many(special_contracts: SpecialContract, foreign_key = company_id)]
# #[has_many(special_developers: SpecialDeveloper, through = special_contracts, source = developer)]
# pub struct Company { pub id: Id<Company>, pub name: Option<String> }
# #[model(table_name = "sx_special_developers")]
# pub struct SpecialDeveloper { pub id: Id<SpecialDeveloper>, pub name: Option<String> }
# #[model(table_name = "sx_special_contracts")]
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
    .all().on(&tx)
    .await?;
# Ok(()) }
```

`filter_link(cond)` adds a condition on a model that one link of the relation joins (the through table of a
`has_many :through`). It panics if no link joins that model. Rails: `where` on the through table.

A through relation may declare `inverse_of = ..`; `inverse_of(Relation)` then reports it. Loaded rows are not
back-filled through a through. Rails: `inverse_of` on a through reflection.

## 164. Reporting `build` of a deprecated association (`build_on`)

`build` is a pure value (a create shape), so it has no database handle to report a deprecated association to.
`assoc(Rel).build_on(new, &db)` is `build` that first reports the use, as Rails' `build_deprecated_car` does:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_cars")]
# pub struct Car { pub id: Id<Car> }
# #[model(table_name = "qc_bulbs")]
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

A counter column against the live related count (`related_count`, `related_count_where`) is one correlated
statement, with no application-side comparison:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<User>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Follow>(&db).await?; run(&db).await }
# use loco_orm::sql::cast;
# #[model(table_name = "qc_users")]
# #[has_many(followers: Follow, foreign_key = followee_id)]
# pub struct User { pub id: Id<User>, pub followers_count: i32 }
# #[model(table_name = "qc_follows")]
# pub struct Follow { pub id: Id<Follow>, pub followee_id: Id<User>, pub status: String }
# async fn run(db: &Db) -> Result<()> {
// SELECT .. FROM "users" WHERE CAST("users"."followers_count" AS BIGINT) <>
//   (SELECT COUNT(*) FROM "follows" WHERE "follows"."followee_id" = "users"."id" AND "follows"."status" = ?)
let drifted = User::filter(
    cast::<i64, _>(User::followers_count)
        .ne(User::followers.related_count_where(Follow::status.eq("accepted"))),
)
.count().on(db)
.await?;
# Ok(()) }
```

The first `n` rows of each group (`limit_per`): `ROW_NUMBER() OVER (PARTITION BY ..)` in a derived table, so
the rows are still the model's and preloads still apply:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_users")]
# pub struct User { pub id: Id<User>, pub name: String }
# #[model(table_name = "qc_posts")]
# pub struct Post { pub id: Id<Post> }
# #[model(table_name = "qc_likes")]
# #[belongs_to(user: User)]
# pub struct Like { pub id: Id<Like>, pub post_id: Id<Post>, pub user_id: Id<User>, pub created_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
# let post_ids: Vec<Id<Post>> = any();
// the three newest likes of each of three posts, newest first, with their users
let likes = Like::filter(Like::post_id.in_list(post_ids))
    .includes(Like::user)
    .limit_per(Like::post_id, (Like::created_at.desc(), Like::id.desc()), 3)
    .all().on(db)
    .await?;
# Ok(()) }
```

Grouped preloads share one statement when they read the same table: `Preloader::on(favorites).includes(AuthorFavorite::author)
.includes(AuthorFavorite::favorite_author)` sends one `authors` read for both `belongs_to`, and both accessors then read the
loaded rows without a statement.

A through preload reads hop by hop, in the order the includes were written, as Rails' `Preloader` does:

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::{create_table, memory_db};
# use loco_orm::query_assertions::capture_queries;
# #[tokio::main] async fn main() -> Result<()> {
# let db = memory_db().await; create_table::<SpacePirate>(&db).await?;
# create_table::<Treasure>(&db).await?; create_table::<PriceEstimate>(&db).await?;
# SpacePirate::new().create().on(&db).await?;
# run(&db).await }
#[model(table_name = "qc_pirates")]
#[has_many(treasures: Treasure, foreign_key = pirate_id)]
#[has_many(estimates: PriceEstimate, through = treasures, source = price_estimates, scope = |q| q.annotate("yarrr"))]
pub struct SpacePirate { pub id: Id<SpacePirate> }
# #[model(table_name = "qc_treasures")]
# #[has_many(price_estimates: PriceEstimate, foreign_key = treasure_id)]
# pub struct Treasure { pub id: Id<Treasure>, pub pirate_id: Option<Id<SpacePirate>> }
# #[model(table_name = "qc_price_estimates")]
# pub struct PriceEstimate { pub id: Id<PriceEstimate>, pub treasure_id: Option<Id<Treasure>> }
# async fn run(db: &Db) -> Result<()> {
let read = SpacePirate::query().includes(SpacePirate::estimates).includes(SpacePirate::treasures).first();
let (pirate, sent) = capture_queries(read).on(db).await;
// The pirate, the treasures of the `through` with its scope's `annotate`, the plain include.
// No `qc_price_estimates` read: the first hop found no treasure.
assert_eq!(sent.queries.len(), 3);
assert!(sent.queries[1].ends_with(r#""qc_treasures"."pirate_id" = ? /* yarrr */"#));
assert!(sent.queries[2].ends_with(r#""qc_treasures"."pirate_id" = ?"#));
# pirate?;
# Ok(()) }
```

One owner binds `= ?`, several bind `IN (..)`. A polymorphic link tests its type column on the table it reads, and
in a preload, the `annotate` comment of the `through` relation's own scope rides every statement of the chain, and one in the scope
of the relation `through` names is on that link's statement. `related` writes the relation's own alone, a join none (as Rails). The through
hop's middle table is read as `t.*` and its keys are found by column name.

### A client deadline for a silent server (`ConnectOptions::client_timeout`)

PostgreSQL only; off by default. When the server stops answering (a dropped route, a stalled proxy), a statement
otherwise waits for the OS. With a deadline each statement round-trip, commit and rollback ends in `ConnectionLost`.
The pool then tries for at most the same time again to stop the statement on the server, and closes the
connection. A caller that waits for its place meanwhile gets `ConnectionNotEstablished`, not `PoolTimeout`:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use std::time::Duration;
# use loco_orm::ConnectOptions;
# async fn run() -> Result<()> {
let db = Db::connect_with(
    ConnectOptions::new("postgres://app@db/app").client_timeout(Duration::from_secs(5)),
)
.await?;
// a read: ConnectionLost { phase: BeforeSend }, retryable
// an autocommit write: ConnectionLost { phase: AutocommitWrite }, outcome unknown, not retryable
// in a transaction: ConnectionLost { phase: InTransaction }, retryable, nothing applied
# let _ = db;
# Ok(()) }
```

### Savepoint names

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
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
# Ok(()) }
```

Rails: `connection.current_transaction.savepoint_name`. A block savepoint reports `active_record_<depth>`; a named one
(`tx.savepoint("first")`) keeps its name. The outer transaction has no savepoint, so it has no such method.

### Transaction state

`commit` and `rollback` consume the transaction, so keep a handle to read how it ended:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
let tx = db.begin().await?;
let handle = tx.handle();
assert_eq!(handle.state(), TransactionState::Open);
tx.rollback().await?;
assert_eq!(handle.state(), TransactionState::RolledBack);
# Ok(()) }
```

## 168. An extra value beside each record, with `eager_load`

`Query::all_with(projection).on(db)` leads the select list with the projection, reads the records and their
`eager_load`ed targets after it, and answers each loaded record paired with the projected value of its first
joined row. A window (`limit`, `offset`) cuts parents, not joined rows.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Shop>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "qc_sl_shops")]
# #[has_many(items: Item)]
# pub struct Shop { pub id: Id<Shop>, pub name: String, pub rank: i64 }
# #[model(table_name = "qc_sl_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# async fn run(db: &Db) -> Result<()> {
// Shop.select("shops.rank * 10 AS ten").eager_load(:items)
let rows = Shop::query()
    .eager_load(Shop::items)
    .order(Shop::id.asc())
    .all_with(Shop::rank * 10_i64).on(db)
    .await?;
for (shop, ten) in &rows {
    println!("{} {} {}", shop.name, shop.items().len(), ten);
}
# Ok(()) }
```

Rails: `Post.select("posts.id * 1.1 AS foo").eager_load(:comments)`, where each record carries the attribute `foo`.
A typed record cannot hold a column its struct does not declare, so the value comes beside the record.

## 176. Reference: batches, loaded rows, aliased joins and query flags

**Batch walks.** `Query::in_batches` gives an `InBatches`: a walk in cursor order, `of` rows at a time. The `Cursor` is the
column or columns it is ordered and bounded by (Rails' `cursor:`): the model's key by default (`PrimaryKey`), a typed column
(`Post::id`) or a tuple of two to four. `start` and `finish` are `start:` and `finish:` (inclusive), and `start_at` and
`finish_at` read them back; `use_ranges`
forces range batches (`key > a AND key <= b`) on a constrained query, or `false` forces `key IN (..)` on an unconstrained
one; `touch_all` is one `UPDATE` of the timestamp columns per batch, answering the rows written. `Loaded::in_batches` is the
same walk over rows already in memory (`LoadedBatches`): no executor is taken, so no statement can be sent.

**Loaded rows.** `Loaded::into_records` consumes the handle and answers its rows; `one_of`, `many_of` and `none_of` are
Rails' `one? { }`, `many? { }` and `none? { }`. `Loading::is_background` says whether a query runs in the background
rather than on first read, and `Query::exists_async` starts asking whether any row matches (`async_exists?`).

**Aliased joins.** `Query::left_join_alias` is a `LEFT JOIN` along a relation under an alias (the alias's columns become
nullable); `left_join_alias_from` and `join_alias_from` start from a table already joined under an alias. `full_join_as` and
`right_join_as` are `FULL JOIN <table> AS <alias> ON <condition>` and `RIGHT JOIN ..`: the unmatched rows of the alias are
kept. After a full join the alias's columns are nullable in a projection. The types do not mark the tables that were in the
query before as optional: project only the alias's columns, or read the others as nullable. A `TableAlias` is a second name for a model's table, declared with
`alias!`. `merge_joined_loading` is `merge_joined` that keeps the other query's loads, nested under the relation that joins it.

**CTEs and select shape.** `cte_materialized` is `cte` with `AS MATERIALIZED (..)` (computed once) and `cte_not_materialized`
is `AS NOT MATERIALIZED (..)` (the planner may inline it). `bare_select` renders the select with no projection at all
(`SELECT FROM ..`, as Arel does); it is compile-only, databases reject it.

**Conditions and defaults.** `invert_where` negates every condition as one, `NOT (a AND b)`; a query with no condition is
an `Error::Unsupported` (Rails sends `WHERE NOT ()`). `first_or_create_many` is `first_or_create([{..}, {..}])`: the first matching row alone, else every shape created
through the query. A `ScopeForCreate` is the column values a new row of a query starts with (`scope_for_create`): the
equality conditions, then the `create_with` values over them; `without_create_with` forgets every one (`create_with(nil)`).

**Flags.** `readonly_value` (on `Query` and `ReadonlyQuery`) is Rails' `readonly_value`: `None` for a query that never said
`readonly`, `Some(false)` after `writable`. `skips_query_cache` is `skip_query_cache_value`. `AggregateInfo` is Rails'
`AggregateReflection` of one `composed_of`: `Customer.reflect_on_aggregation(:address)`. A `ReadonlyQuery` is a query whose
rows are `Readonly`; its terminals are `Query`'s, wrapped.

## 197. Preloading a scope that reads the owner

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "pm_authors")]
# #[has_many(posts_mentioning_author: Post, foreign_key = author_id,
#     scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
# #[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "pm_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub body: String }
# #[model(table_name = "pm_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub body: String }
# async fn run(db: &Db) -> Result<()> {
// On `Author`:
// #[has_many(posts_mentioning_author: Post, foreign_key = author_id,
//     scope_with = |q, author| q.filter(Post::body.ilike(format!("%{}%", author.name.to_lowercase()))))]
// #[has_many(comments_on_posts_mentioning_author: Comment, through = posts_mentioning_author, source = comments)]
let authors: Vec<Author> = any();
let loaded = Preloader::on(authors).includes(Author::posts_mentioning_author).run().on(db).await?;
# Ok(()) }
```

`Preloader::on(authors).includes(Author::posts_mentioning_author).run().on(&tx)` reads **one statement per distinct
scope**: authors whose scope renders the same share a statement (`... LIKE '%david%' AND author_id IN (1, 4)`),
each other author has its own. A `through` over such a link does the same for the link and then reads the rest of
the chain in one statement (3 statements for two scopes). Rails does the same count.

The scope may add a filter and an order; a scope that joins or limits is read per owner. A join cannot hold a
relation whose scope reads the owner: `eager_load` is `Error::Configuration` ("The association scope
'..' is instance dependent .. Eager loading instance dependent scopes is not supported", Rails' `ArgumentError`), and
`joins` and `exists` are `Error::Unsupported`. Use `includes` / `Preloader`.

### Self-joined links under a limit

Rails `Shop.includes(:items, :parent).where("parents.name = 'North'").limit(1)` reads the table through itself.
`eager_load_as::<A, _, _>(relation)` joins the self-joined link under the alias `A` (one call per link); a limit over
the `has_many` first reads the distinct parent keys with the joins and the condition, then the rows of those keys.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Shop>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Item>(&db).await?; run(&db).await }
# #[model(table_name = "pa_shops")]
# #[has_many(items: Item)]
# #[belongs_to(parent: Shop, foreign_key = parent_id)]
# pub struct Shop { pub id: Id<Shop>, pub name: String, pub parent_id: Option<Id<Shop>> }
# #[model(table_name = "pa_items")]
# #[belongs_to(shop: Shop)]
# pub struct Item { pub id: Id<Item>, pub shop_id: Id<Shop>, pub name: String }
# loco_orm::alias!(pub ParentShops = Shop as "parent_shops");
# async fn run(db: &Db) -> Result<()> {
let shops = Shop::query()
    .eager_load(Shop::items)
    .eager_load_as::<ParentShops, _, _>(Shop::parent)
    .filter(ParentShops::col(Shop::name).eq("North"))
    .order(Shop::id)
    .limit(1)
    .all().on(db)
    .await?;
# Ok(()) }
```

## 220. Collections of an unsaved owner

Rails lets `Firm.new.clients` hold records before the firm exists. Here the draft owner is a `Graph::create(..)`: the collection lives in the graph and nothing is sent until `save`.

- `.has_many(Firm::clients, child)` is `push`/`<<`/`concat`, `attached(Firm::clients)` is `size`, `detach(Firm::clients, shape)` is `destroy` of a built child, and rebuilding the graph is `= [..]`. None of these sends a statement.
- `graph.includes(Firm::clients, &stored)` is `include?`: false until `stored` is attached, true after. It compares keys in the graph and sends no statement.
- A draft that already holds the key a relation links by reads by that key with one statement: `Firm::new().set(Firm::name, "David").related(Firm::essays)` (a custom `primary_key`). A blank key reads nothing and sends none, and `Client::new().related(Client::firm)` is `None` without a statement.

## 350. Composite `through`: `dependent = nullify` and a singular `set`

[section 133](#133-composite-keys-end-to-end-key-order-and-through-writers) builds the join row of a `has_many … through` over composite links. Two more writers use every component of the link:

- `dependent = nullify` sets every column of the link to the target NULL (`SET tag_shop = NULL, tag_code = NULL`).
  A column the link to the owner also names (a sharded join row's `blog_id`) is left alone, so the row stays the
  owner's. `delete`, `replace` and `clear` take this path.
- `set` on a `has_one … through` updates the one join row by all the columns of the link to the target, again leaving
  a column both links name at the owner's value (the owner's value wins, as it does on insert); with no join row it
  inserts one. `clear` destroys it.

```rust
# fn main() {}
use loco_orm::prelude::*;

#[model(table_name = "memos", primary_key = (blog_id, id))]
#[has_many(memo_tags: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_many(tags: Tag, through = memo_tags, source = tag, dependent = nullify)]
#[has_one(first_link: MemoTag, foreign_key = (blog_id, memo_id))]
#[has_one(main_tag: Tag, through = first_link, source = tag)]
pub struct Memo { pub blog_id: i32, #[column(default)] pub id: i64, pub title: String }

#[model(table_name = "memo_tags")]
#[belongs_to(tag: Tag, foreign_key = (tag_shop, tag_code))]
pub struct MemoTag {
    pub id: Id<MemoTag>,
    pub blog_id: i32,
    pub memo_id: i64,
    pub tag_shop: Option<i32>,
    pub tag_code: Option<i64>,
}

#[model(table_name = "memo_tag_names", primary_key = (shop_id, code))]
pub struct Tag { pub shop_id: i32, pub code: i64, pub name: String }

# async fn run(db: &Db, memo: Memo, a: Tag, b: Tag) -> Result<()> {
memo.assoc(Memo::tags).push(&a).on(db).await?;
memo.assoc(Memo::tags).delete(&a).on(db).await?;   // UPDATE memo_tags SET tag_shop = ?, tag_code = ? (both NULL)
memo.assoc(Memo::main_tag).set(&a).on(db).await?;  // INSERT: blog_id, memo_id, tag_shop, tag_code
memo.assoc(Memo::main_tag).set(&b).on(db).await?;  // UPDATE of that row: tag_shop, tag_code
memo.assoc(Memo::main_tag).clear().on(db).await?;    // DELETE of the join row
# Ok(()) }
```

`tests/suite_i/grp_aw_correlate/ck_through_more.rs` runs this page's behaviour and statements on SQLite and Postgres.

## 352. `limit_per_parent`: the first `n` rows of each parent in one preload

`Author::books.order(..).limit_per_parent(n)` inside `includes(..)` loads at most `n` target rows for each
parent (the "latest three comments of each post" preload; Active Record has no counterpart). It stays one
statement for the whole page of parents: the rows are numbered
`ROW_NUMBER() OVER (PARTITION BY <owner key> ORDER BY <the include's order>)` in a derived table and the
numbers `<= n` are kept, which is portable to SQLite 3.25+ and Postgres. The order decides which `n` are the
first; without an `order` the database picks.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let authors = Author::query()
    .includes(Author::books.order(Book::id.desc()).limit_per_parent(3)) // the newest three of each
    .all().on(db).await?;                                                    // 2 statements

for author in &authors {
    println!("{}: {} recent books", author.last_name, author.books().len());
}
# Ok(()) }
```

It composes with the rest of the include: a `filter` is applied before the numbering, a `through` relation is
numbered in its one joined statement (the owner key rides out of the derived table), and `.includes(..)` under it
loads the kept rows only. `with_count` beside it is not limited. A limited include is read, not joined: it is
not available to `eager_load`.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
let books = Book::query()
    .includes(Book::reviews.order(Review::id.desc()).limit_per_parent(2).includes(Review::customer))
    .with_count(Book::reviews)          // the whole count, beside the last two reviews
    .all().on(db).await?;
# Ok(()) }
```

`Query::limit_per(partition, order, n)` is the same window on a query of the child model itself.
`tests/suite_b/grp_a1_au/ar_limit_per_parent.rs` runs the behaviour and asserts the `ROW_NUMBER() OVER (PARTITION BY` statement on
SQLite and Postgres.

## 353. `strict_loading`: rows that refuse a lazy association query

`Book::query().strict_loading()` marks every row of the query, `book.strict_loading()` marks
one row (Rails `strict_loading!`), and `is_strict_loading()` reads the mark (Rails
`strict_loading?`). On a strict row an explicit `related(..)`, `related_unscoped(..)` or
`related_through(..)` whose rows are read returns `Error::StrictLoading` and sends no statement; an
association preloaded with `includes(..)` reads as usual. As in Rails, `count`, `exists`, `sum` and the other
aggregates, `ids`, `find` and `find_by` still run, and so does a query built on the association:
`author.related(Author::books).filter(..)`, `.order(..)`, `.limit(..)` or `.select(..)` is a relation of its
own (Rails `AssociationRelation`), and only the load of the association itself is refused. The same holds
for a `belongs_to` or `has_one`, whose `related(..)` is a query here and has no counterpart in Rails.
A `belongs_to` read through a NULL key sends nothing, so it answers no row on a strict record too, and so does a
`has_many` through such a `belongs_to`; a `has_one` through one is refused, as in Rails.
`author.assoc(Author::books)` of a strict record follows the same rule. What Rails loads the association for is
refused: `load`, `reload`, `query()`, `nth`, `take`, `destroy_all`, and every write of a `has_one` (`create`, `set`,
`clear`), which looks for the row it replaces. What it does not load is allowed: `create` and `push` on a collection,
`replace`, `size`, `ids`, `contains`, and `set` on a `belongs_to`.
Rails reads the rows of such a query as not strict when the record is not `n_plus_one_only`, even for a
target declared `strict_loading_by_default`; here the target's own declaration keeps deciding.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
let books = Book::query().strict_loading().all().on(db).await?;
let book = &books[0];
assert!(book.is_strict_loading());
match book.related(Book::author).sole().on(db).await {
    Err(Error::StrictLoading { .. }) => {}
    _ => panic!("lazy access on a strict row must fail"),
}
# Ok(()) }
```

The mark on one row, and on one association only (Rails' `strict_loading` option on a
preload): `includes(Book::author.strict_loading())` marks the loaded authors, the books stay
plain.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db, book: Book) -> Result<(), Error> {
let book = book.strict_loading();
assert!(book.is_strict_loading());
let books = Book::query().includes(Book::author.strict_loading()).all().on(db).await?;
assert!(!books[0].is_strict_loading());
# Ok(()) }
```

The `mode: :n_plus_one_only` form and the propagation of the query mark into nested includes are
section 358.

**`action_on_strict_loading_violation`.** `db.set_action_on_strict_loading_violation(StrictLoadingAction::Log)`
(Rails `ActiveRecord.action_on_strict_loading_violation = :log`) makes a lazy read on a strict row run, and
`db.on_strict_loading_violation(|e| ..)` receives each one (`e.owner()`, `e.association()`: Rails'
`strict_loading_violation.active_record` with `owner` and `reflection`). `Raise` is the default and is what the
examples above show. The setting belongs to the pool handle. A model declared `strict_loading_by_default` is
strict as a plain record too (`Tag::find(id).on(db)?.is_strict_loading()`). What a model declares wins over the
process-wide `load::set_strict_loading_by_default(true)`: with `#[model(strict_loading_by_default = false)]` its
records are never strict; a model that declares nothing follows the default. Corpus app `nplusone`.

Declared on the association (Rails `has_many :books, strict_loading: true`) the option guards the association:
a lazy `related(Author::books)` is `Error::StrictLoading` and sends no statement, a `includes(Author::books)` preload
reads as usual, and the books it loads are not marked (Rails `strict_loading: true` on an association is not a
mark on a preload's records). An `eager_load(Author::books)` does mark the rows its join reads, as Rails'
`JoinDependency` does (`model.strict_loading! if node.strict_loading?`). Declared on the model (`self.strict_loading_by_default = true`), every row of the model is
strict whichever way it was loaded.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "sd_doc_authors")]
#[has_many(books: Book, strict_loading)]
pub struct Author { pub id: Id<Author>, pub name: String }

#[model(table_name = "sd_doc_books")]
#[belongs_to(author: Author)]
pub struct Book { pub id: Id<Book>, pub author_id: Id<Author>, pub title: String }

#[model(table_name = "sd_doc_tags", strict_loading_by_default)]
pub struct Tag { pub id: Id<Tag>, pub label: String }

# async fn f(db: &Db) -> Result<(), Error> {
let authors = Author::query().includes(Author::books).all().on(db).await?;
assert!(!authors[0].is_strict_loading());
assert!(authors[0].books().iter().all(|b| !b.is_strict_loading()));   // the option guards the association
assert!(matches!(authors[0].related(Author::books).all().on(db).await, Err(Error::StrictLoading { .. })));
let tags = Tag::query().all().on(db).await?;
assert!(tags.iter().all(|t| t.is_strict_loading()));
# Ok(()) }
```

## 356. `default_eager_load`: the association comes from the scope's own join

Rails' `default_scope { includes(:author).references(:author) }` filters on the author **and**
loads it in the same statement. `#[model(default_eager_load = [rel, ..])]` is that form:
`Model::query()` returns rows whose association is read from one `LEFT JOIN`, as
`.eager_load(rel)` does, so the accessor needs no second statement.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "de_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }

// Every `Post::query()` reads the author in the same statement.
#[model(table_name = "de_posts", default_eager_load = [author])]
#[belongs_to(author: Author)]
pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }

// `includes(..).references(..).where(authors: { active: true })`: the scope joins and filters,
// `default_eager_load` reads the author from that same join (one INNER JOIN, not two).
#[model(
    table_name = "de_posts",
    default_scope = |q| q.joins(Live::author).filter(Author::active.eq(true)),
    default_eager_load = [author]
)]
#[belongs_to(author: Author)]
pub struct Live { pub id: Id<Live>, pub author_id: Id<Author>, pub title: String }

# async fn guide_default_eager(db: &Db) -> Result<()> {
// SELECT de_posts.*, de_authors.*, de_authors.id IS NOT NULL
//   FROM de_posts LEFT JOIN de_authors ON de_authors.id = de_posts.author_id
let posts = Post::query().all().on(db).await?;
let name = &posts[0].author().name;               // no statement
let live = Live::query().all().on(db).await?;          // INNER JOIN de_authors .. WHERE active = ?
let bare = Post::unscoped().all().on(db).await?;       // no join, no accessor
// The joined table is in the scope of `query()`: a typed filter on it needs no `.joins(..)`.
// WHERE de_authors.active = ?   (the same one LEFT JOIN)
let active = Post::query().filter(Author::active.eq(true)).all().on(db).await?;
# let _ = (name, live, bare, active);
# Ok(()) }
```

- **One statement.** `all`, `first`, `count` and `Post::query().find(id)` carry the join; a
  `has_many` default folds the joined rows into one parent each, and a `limit` windows parents,
  as `eager_load` does. `Post::find(id)` answers the plain record: it applies the `default_scope`, but reads
  no association.
- **Filtering.** The joined table is in the scope of `query()`, `Model::filter` and the other
  `Model::` starters: `Post::query().filter(Author::active.eq(true))`, `order(Author::name)`
  and the like type-check with no `.joins(..)`, and the statement keeps its one `LEFT JOIN`
  (the filter makes it behave as an inner one, as in Rails' `references`). The `default_scope`
  closure joins and filters the same way (`q.joins(..).filter(..)`); the scope's join and the eager
  join are the same `JOIN`, so rows and association agree. `.joins(Post::author)` after `query()`
  still works and reuses the eager join. The limits are exact: the scope names up to three
  eager relations (more keep the model's own scope, so write the `.joins(..)`); `unscoped()` has no
  join and no eager table in its scope, so a filter on `Author` does not compile there; a model that
  eager-loads **itself** is not covered (its own table would be two witnesses, an ambiguous
  filter), so keep that condition in the scope closure.
- **Taking it off.** `unscoped()` drops it; `includes(..)` composes beside it.
- **Writes.** `update_all`/`delete_all` use the joined-scope rewrite of [querying, section 355](querying.md#355-a-default_scope-that-joins-and-joining-to-a-scoped-model) (a key subselect); the
  eager `LEFT JOIN` is not part of a write.

`tests/suite_b/grp_a1_au/ar_default_eager.rs` and `tests/suite_b/grp_a1_au/ar_eager_filter.rs` run this on SQLite and Postgres and assert the statements.

## 357. `count_for`, a filtered `with_count` and a nested `with_count`

**`count_for`** counts a has_many for parents you already hold, in one statement per chunk of
parents (the one `with_count` sends): `Post::count_for(Post::comments, &posts).on(db)` answers a
`Vec<i64>` **aligned to the slice** (`counts[i]` belongs to `posts[i]`; a repeated parent repeats its
count, a parent with no related row is `0`). The relation form is the same call, and a `through`, scoped or
composite-key relation counts what `related` reads.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "cc_posts")]
#[has_many(comments: Comment)]
pub struct Post { pub id: Id<Post>, pub title: String }

#[model(table_name = "cc_comments")]
#[belongs_to(post: Post)]
#[has_many(replies: Reply)]
pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }

#[model(table_name = "cc_replies")]
#[belongs_to(comment: Comment)]
pub struct Reply { pub id: Id<Reply>, pub comment_id: Id<Comment>, pub body: String }

# async fn guide_count_for(db: &Db) -> Result<()> {
let posts = Post::query().all().on(db).await?;
// SELECT id, (SELECT COUNT(*) FROM cc_comments WHERE post_id = cc_posts.id) FROM cc_posts WHERE id IN (..)
let counts = Post::count_for(Post::comments, &posts).on(db).await?;     // [2, 0, 5]: one value per post
let same = Post::comments.count_for(&posts).on(db).await?;              // the relation form
let approved = Post::count_for(Post::comments.filter(Comment::approved.eq(true)), &posts).on(db).await?;
// The keyed form answers a `HashMap` from the parent's key to its count: one statement, repeated
// parents collapse to one entry, a parent with no related row is present as `0`.
let by_key = Post::count_for_keyed(Post::comments, &posts).on(db).await?;   // HashMap<Id<Post>, i64>
let same_key = Post::comments.count_for_keyed(&posts).on(db).await?;        // the relation form
# let _ = (counts, same, approved, by_key, same_key);
# Ok(()) }
```

Pass the plain model rows (`Post::query().all().on(db)`); rows that carry other loads are read with
`into_parts` first. `count_for` is the aligned vector (what a caller zips with the rows);
`count_for_keyed` is the map to look a parent up by. A composite-key parent is keyed by
`CompositeKey((shop_id, id))`, the wrapper every composite key already uses; a parent whose key is
null is left out of the map. `tests/suite_b/grp_a1_au/ar_count_keyed.rs` runs both on SQLite and Postgres.

**A filtered `with_count`.** `with_count(rel.filter(cond))` counts only the related rows matching the condition
(Laravel `withCount(['comments as approved' => ..])`); the condition goes in the count subselect, so the
statement count is unchanged. The accessor is the relation's `comments_count()`.

**The same relation counted twice.** A second count of one relation takes a name of its own:
declare a marker with `count_alias!`, pass it to `with_count_as`, and read it with `count_as`. Each count is
its own statement and its own accessor, the plain one still `comments_count()`; the alias is also the key
the count serializes under. It works at the top level and on an include (`Post::comments.with_count_as::<..>(..)`).

```rust
# use loco_orm::{count_alias, prelude::*};
# fn main() {}
# #[model(table_name = "cc3_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "cc3_comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }
count_alias!(Approved = "approved_comments");
# async fn guide_count_twice(db: &Db) -> Result<()> {
let posts = Post::query()
    .with_count(Post::comments)                                                         // comments_count()
    .with_count_as::<Approved, _, _>(Post::comments.filter(Comment::approved.eq(true))) // count_as::<Approved>()
    .all().on(db).await?;
let (all, approved) = (posts[0].comments_count(), posts[0].count_as::<Approved, _, _>());
# let _ = (all, approved);
# Ok(()) }
```

**A nested `with_count`.** `includes(rel.with_count(rel2))` loads the count of `rel2` for each row the preload
reads, in one more statement for all of them, and the accessor is on those rows:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "cc2_posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[model(table_name = "cc2_comments")]
# #[belongs_to(post: Post)]
# #[has_many(replies: Reply)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub approved: bool }
# #[model(table_name = "cc2_replies")]
# #[belongs_to(comment: Comment)]
# pub struct Reply { pub id: Id<Reply>, pub comment_id: Id<Comment>, pub body: String }
# async fn guide_nested_count(db: &Db) -> Result<()> {
let posts = Post::query()
    .with_count(Post::comments.filter(Comment::approved.eq(true)))            // filtered
    .includes(Post::comments.with_count(Comment::replies))                          // nested
    .all().on(db).await?;                         // posts + comments + each count: one statement per step
for post in &posts {
    for comment in post.comments() {
        println!("{} replies", comment.replies_count());
    }
}
# Ok(()) }
```

`tests/suite_b/grp_a1_au/ar_count_for.rs`, `tests/suite_b/grp_a1_au/ar_count_filtered.rs` and `tests/suite_b/grp_a1_au/ar_count_twice.rs` run these on SQLite and Postgres and assert the
statements and the rows.

## 358. `strict_loading!(mode: :n_plus_one_only)`, and the mark reaching nested includes

`strict_loading()` refuses every lazy association read. Rails' `strict_loading!(mode: :n_plus_one_only)` is
`record.strict_loading_n_plus_one()`: the record may lazy-load anything, and the rows a lazily read `has_many`
returns come back strict, so the N+1 one level down (reading an association of each of them) is the violation.
Every read of the collection marks what it returns, `first`, `find` and a query built on it included.
It is a form of one record, as in Rails (there is no query-level mode):

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db, author: Author) -> Result<(), Error> {
let author = author.strict_loading_n_plus_one();
assert!(author.is_strict_loading());                       // Rails `strict_loading?`
let books = author.related(Author::books).all().on(db).await?;  // allowed; the rows are strict
assert!(books[0].is_strict_loading());
assert!(matches!(
    books[0].related(Book::reviews).all().on(db).await,
    Err(Error::StrictLoading { .. })
));
# Ok(()) }
```

The row a `belongs_to` or `has_one` read returns is not strict, and it carries the mode on (Rails
`strict_loading!(false, mode: owner.strict_loading_mode)`), so the N+1 is caught however many single rows are
read on the way:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db, review: Review) -> Result<(), Error> {
let review = review.strict_loading_n_plus_one();
let book = review.related(Review::book).sole().on(db).await?;   // one row: allowed, not strict
assert!(!book.is_strict_loading());
assert!(book.is_strict_loading_n_plus_one_only());              // the mode went along
let reviews = book.related(Book::reviews).all().on(db).await?;  // a collection of it: strict rows
assert!(reviews.iter().all(|r| r.is_strict_loading()));
# Ok(()) }
```

A row that was preloaded with `includes(..)` before the record was marked does not carry the mode, as in Rails.

**Propagation.** `Query::strict_loading()` also marks the nested includes the
query holds, so `Author::query().includes(Author::books.includes(Book::reviews)).strict_loading()` makes the books and
the reviews strict too (Rails propagates the mark to the preloaded records). Call order does not matter:
an include added after the mark, `.strict_loading().includes(..)`, adopts it, and so does one nested after
`Include::strict_loading()`. The mark also goes below a polymorphic reference: what `under::<T, _>(..)` loads
for each target model is marked, in either order. The rows of the reference itself are plain `T` records with
no load list, so they carry no mark; mark the model with `strict_loading_by_default` (section 353) to cover
those.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db) -> Result<(), Error> {
let authors = Author::query()
    .strict_loading()                                // before the with(..): still reaches it
    .includes(Author::books.includes(Book::reviews))
    .all().on(db).await?;
assert!(authors[0].books().iter().all(|b| b.is_strict_loading()));
# Ok(()) }
```

**Writers.** `create`, `build` and `push` on a collection do not read it first, so a strict row has no lazy read
to refuse. The writes of a `has_one` look for the row they replace and are refused, as in Rails
([section 353](#353-strict_loading-rows-that-refuse-a-lazy-association-query)).

`tests/suite_b/grp_a1_au/ar_strict_n_plus_one.rs` runs all of this on SQLite and Postgres and asserts that no statement is sent
for a refused read.

## 420. `unscope(:group)` on a grouped query, and a relation scope that groups

`unscope(Clause::Group)` takes the grouping off, as Rails' `unscope(:group)`, and any other clause leaves it:
`unscope(Clause::Having)` drops the `HAVING` only. The type stays `Grouped`; `records()` reads the rows.
`unscope_group()` ([querying, section 95](querying.md#95-unscope-of-annotations-and-grouping-having-on-a-plain-query)) still turns a grouped query back into plain rows.

```rust
# use loco_orm::guide::bookstore::*;
# use loco_orm::prelude::*;
# use loco_orm::{Clause, Dialect};
# fn main() -> Result<()> {
let plain = Supplier::query().group(Supplier::name).unscope(Clause::Group).records().to_sql(Dialect::Sqlite)?;
# assert!(!plain.contains("GROUP BY"), "{plain}");
# Ok(())
# }
```

A relation scope may group: end it with `records()`, as Rails' `-> { group(:id).having("..") }`.
`related` and a preload (`includes`) write the `GROUP BY` and `HAVING`; `joins`, `eager_load` and `exists` refuse such a
scope, because a join cannot hold a grouped read.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "ea_g_nests")]
# #[has_many(big_birds: Bird, foreign_key = nest_id, scope = |q| q.group(Bird::id).having(Bird::weight.gt(1)).records())]
# pub struct Nest { pub id: Id<Nest>, pub name: String }
# #[model(table_name = "ea_g_birds")]
# pub struct Bird { pub id: Id<Bird>, pub nest_id: Option<Id<Nest>>, pub weight: i64 }
# async fn run(db: &Db) -> Result<()> {
# let nest: Nest = any();
// #[has_many(big_birds: Bird, foreign_key = nest_id,
//            scope = |q| q.group(Bird::id).having(Bird::weight.gt(1)).records())]
let heavy = nest.related(Nest::big_birds).all().on(db).await?;
# Ok(()) }
```

`tests/suite_h/grp_e3_filter/ea_scope_group.rs` and `tests/suite_a/grp_qgen_sr/sc_features.rs` run this on SQLite and, with `ORM_PG_URL`, PostgreSQL.

## 421. A scoped link read twice by a `through` chain

`related` of a `has_many … through` that reads a scoped table twice (Rails'
`test_has_many_through_with_scope_should_respect_table_alias`) writes the scope on both reads: the
earlier read is the alias `<table>_1` and its scope names the alias. `tests/suite_h/grp_e3_filter/ea_through_alias.rs` runs
`users[0].family_members` on SQLite and PostgreSQL.

## 427. A counter cache over a composite foreign key

`counter_cache = column` on a `belongs_to` whose `foreign_key = (a, b)` is composite is kept by the
writes: `create` adds one to the owner both columns name, changing either column moves the count from
the old owner to the new, and `delete` subtracts one.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
# #[model(table_name = "ea_cc_orders", primary_key = (shop_id, id))]
# #[has_many(lines: CcLine, foreign_key = (shop_id, order_id))]
# pub struct CcOrder { pub shop_id: i32, pub id: i32, pub cc_lines_count: i32 }
# #[model(table_name = "ea_cc_lines")]
#[belongs_to(order: CcOrder, foreign_key = (shop_id, order_id), counter_cache = cc_lines_count)]
pub struct CcLine {
#     pub id: Id<CcLine>,
#     pub shop_id: i32,
#     pub order_id: i32,
    /* id, shop_id, order_id, .. */
}
# fn main() {}
```

## 539. `dependent = delete` on a polymorphic reference

`#[polymorphic(Message, Comment, dependent = delete)]` is `belongs_to :entryable, polymorphic: true, dependent: :destroy`, and over a
`#[delegated_type]` it is `delegated_type .., dependent: :destroy`: when the owner is deleted, the row its key names (of whichever class)
goes through its own `destroy` after it, with its callbacks and not as `destroyed_by_association`; a target already gone is skipped.
`dependent = delete_all` (Rails `:delete`) is one `DELETE` with no callbacks, and `destroy_async` leaves it to a job.

## 550. Polymorphic `has_many` on a single-table-inheritance subtype

Rails stores the base class name in a polymorphic type column, so `book.reviews` (`Book < Media < Product`, with
`has_many :reviews, as: :reviewable` on `Product`) asks for `reviewable_type = 'Product'`. A subtype that declares
the same relation names its base in `sti(.., base = Product)`; the `#[polymorphic]` field lists only `Product`.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
# #[db_enum]
# pub enum Kind {
#     #[stored("Media")]
#     Media,
#     #[stored("Book")]
#     Book,
# }
# #[model(table_name = "departments")]
# pub struct Department { pub id: Id<Department> }
#[model(table_name = "products", sti(column = kind))]
#[has_many(reviews: Review, as = reviewable)]
pub struct Product {
#     pub id: Id<Product>,
#     pub name: String,
#     pub kind: Option<Kind>,
    /* .. */
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Book], base = Product))]
#[has_many(reviews: Review, as = reviewable)]
pub struct Book {
#     pub id: Id<Book>,
#     pub name: String,
#     pub kind: Kind,
    /* .. */
}

#[model]
pub struct Review {
    pub id: Id<Review>,
    #[polymorphic(Product, Department)]
    pub reviewable: ReviewReviewable,
}
# fn main() {}
# async fn run(db: &Db, book: Book) -> Result<()> {

book.related(Book::reviews).all().on(db).await?;   // WHERE reviewable_type = 'Product' AND reviewable_id = ?
Book::query().includes(Book::reviews).all().on(db).await?;
# Ok(()) }
```

`tests/suite_f/grp_xc_xe/xe_sti_morph_has_many.rs` runs it on SQLite and PostgreSQL; the corpus app `catalog` runs the full shape against ActiveRecord.

## 549. `has_many :through` writes and `source_type` as Rails

`doctor.assoc(Doctor::vips).create(..)` builds the target from the through relation's own scope: `has_many :vips, -> { where(vip: true) },
through: :appointments` makes a vip, over the column default. `delete` and `clear` of join rows nothing watches (no counter cache on the join
model, no remove callbacks) are Rails' `delete_all`: one `DELETE`, the rows are not read first; `destroy` and a collection with callbacks keep the
per-row path. The `source_type` test of a polymorphic through is written in the `ON` of the join to the through table
(`LEFT JOIN taggings ON taggings.taggable_type = 'Video' AND taggings.tag_id = tags.id`), as Rails writes it, so `Tag::videos.missing()` is a tag with
no video tagging at all and not one with any other type. To filter on the join table's columns, read through `record.related_through(rel)`: the
join model is in that query's scope. A nested through (`Country::pets`) reads and joins, and cannot be written: over a `has_many` or
`has_one` source the write methods do not compile, over any other they answer `Error::Unsupported` (Rails raises
`HasManyThroughNestedAssociationsAreReadonly`). `tests/suite_f/grp_xc_xe/xe_through.rs` runs the writes on SQLite and PostgreSQL; the corpus app `throughx` diffs 14 steps
against ActiveRecord.

## 524. Association corpus findings: guild, estate, archive

Three corpus apps (`guild`, `estate`, `archive`, 53 steps in all) run ActiveRecord and Loco on the same database and agree on
SQLite and PostgreSQL. What they added:

- **A self-referential relation in `exists`, `missing`, `any`.** `Member::filter(Member::apprentices.missing())` is Rails'
  `Member.where.missing(:apprentices)`: a left join of the target as `apprentices_members`, and `exists` is an inner join under
  the same name. `any`, and either of the two under `!` or `|`, is a subquery that reads the target as `members_1`. The outer
  row keeps the table's own name; a condition written on the target, `Person::reports.any(Person::level.eq(1))`, follows the alias
  (`tests/suite_k/grp_xf_z1/xi_self_exists.rs`).
- **`has_one` assignment of a new row.** `owner.assoc(Owner::badge).set_new(Badge::new().set(Badge::title, "x"))` is
  `owner.badge = Badge.new(..)`: the old target leaves as `dependent` says, then the new row is inserted, so a unique index
  on the key does not refuse the swap. `create` is `create_badge` (save first). A database error from `create` comes back
  as itself, also on PostgreSQL (`tests/suite_k/grp_xf_z1/xi_has_one_assign.rs`).
- **`build_badge` on a stored owner.** Rails' `build_badge` takes the stored badge out at once, before the new one is saved.
  `owner.assoc(Owner::badge).build_replacing(Badge::new()).on(db)` does that; plain `build` writes nothing and leaves the stored
  badge, so saving what it built gives the owner two rows, or a `UniqueViolation` where the key has a unique index.
- **`destroyed_by_association`.** True for the owner's own `dependent: :destroy` and a `has_one` removal; a has_many
  collection `destroy`, `destroy_all`, `replace_with` is a plain destroy (`tests/suite_k/grp_xf_z1/xi_destroyed_by_assoc.rs`).
- **`find_each` and `find_in_batches` with loaded relations.** `Document::query().includes(Document::reviews).batch_size(500).find_each(async |doc| ..).on(db)` hands over the loaded value, one preload per batch, as Rails' `includes(..).find_each`
  (`tests/suite_k/grp_xf_z1/xi_find_each_includes.rs`).
- **The `strict_loading` option of an association** (section 353): refuses the lazy read of that association, marks
  nothing (`tests/suite_k/grp_xf_z1/xi_strict_assoc_option.rs`).

## 527. Association extensions through the proxy, `size` of any collection

A `has_many :posts do def recent .. end` block is a trait implemented for the proxy of that one relation, `HasManyOf<'_, author::posts>`; `self.owner()` is Rails' `proxy_association.owner` and `self.query()` the scoped collection. The proxies of a `has_many .. through` and of a `has_and_belongs_to_many` have `owner()` and `proxy_association()` too. `collection.size` is `size()` on each of them: the owner's counter column when the relation has an active `counter_cache` (`NULL` is 0) and nothing was written through this proxy, a `COUNT` otherwise. `is_empty()` and `any()` read the same counter. An owner-reading scope (`scope_with = |q, author| q.filter(raw::condition("views > ?").bind(author.threshold))`) renders `(views > 5)` as Rails' `->(author) { where("views > ?", ..) }` does. `loco-orm-corpus/apps/assocext` runs it against ActiveRecord on SQLite and Postgres (0 differences); `tests/suite_f/grp_d1838_dy/d1927_assoc_ext.rs` pins `size` and `owner`.

## 556. `reload` keeps strict loading

A record read through `strict_loading()` (a relation or `record.strict_loading()`) stays strict after `reload()`: Rails keeps `strict_loading?` across `reload`, and so does the loaded form (`reload` answers a strict record). What was preloaded with `includes(..)` is gone after a reload, as Rails replaces the association cache. A lazy `related(..)` on the reloaded record is still `Error::StrictLoading`. `strict_loading!(false)` and the class-level mode are in [section 560](#560-turning-strict-loading-off-and-strict_loading_mode). `loco-orm-corpus/apps/nplusonex` matches ActiveRecord on SQLite and PostgreSQL.

## 560. Turning strict loading off, and `strict_loading_mode`

`record.strict_loading_off()` is Rails' `strict_loading!(false)`: it answers the loaded form with strictness switched off, whose `related(..)` lazy-loads like a plain record's, also for a model declared `strict_loading_by_default` and for a record that was `.strict_loading()`. What was preloaded with `includes(..)` stays readable. `Book::query().strict_loading_off()` is the relation's `strict_loading(false)`: its rows are not strict (after `.strict_loading()` too; what the query preloads keeps the marks it had). `is_strict_loading()` answers `false` on both.

The class-level mode is `#[model(strict_loading_by_default, strict_loading_mode = "n_plus_one_only")]` (Rails `strict_loading_mode = :n_plus_one_only`; `"all"` is the default). A row of such a model reads any association lazily, the rows a lazily read `has_many` returns come back strict (so the N+1 one level down is the violation), and `is_strict_loading()` is `true`; the model's own `related(..)`, `related_unscoped(..)` and `related_through(..)` are the `n_plus_one_only` ones (the inherent methods shadow those of `Record`). `loco-orm-corpus/apps/nplusonex` (N06) matches ActiveRecord on SQLite and PostgreSQL.

## 567. `counter_cache` with `touch` touches in the counter's `UPDATE`

A `belongs_to` with both `counter_cache` and `touch` sends one `UPDATE parent SET count = count + 1, updated_at = .. [, lock_version = ..]`
(Rails `update_counters(touch:)`). Nothing else runs on the parent: not its `after_touch`, not its `after_commit` / `after_commit_in`,
and its own `belongs_to .. touch` parents are not touched. A `belongs_to` with `touch` alone is the full touch (`touch_later`): the
parent's `after_touch` runs, then its commit callbacks, and its parents are touched in turn. `no_touching` leaves the stamps out of
the counter's `UPDATE` and the counter still moves.

## 569. A `has_one` dependent acts only on a row that exists

`#[has_one(.., dependent = delete_all)]` (Rails `dependent: :delete`) and `dependent = nullify` look for the owned row and write only
when there is one, as Rails' `HasOneAssociation#delete` does: a person without an avatar sends no `DELETE avatars`. A
`has_many` with `delete_all` or `nullify` sends its single statement whatever is there. The restrict kinds only read.

## 585. `strict_loading = false`, the mode predicates and the violation message

`#[belongs_to(author: Author, strict_loading = false)]` is Rails' `strict_loading: false` on an association: the lazy
read is allowed even on a row that is strict (a model declared `strict_loading_by_default`, or a row marked with
`strict_loading()`), because the association's own option decides (`Association#violates_strict_loading?`).
`#[has_many(books: Book, strict_loading)]` also marks the rows an `eager_load` of it joins, as Rails' `JoinDependency`
does; a `includes(..)` preload leaves them plain.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn f(db: &Db, author: Author) -> Result<(), Error> {
assert!(author.is_strict_loading_all());                    // Rails `strict_loading_all?`, the default mode
let np = author.strict_loading_n_plus_one();
assert!(np.is_strict_loading_n_plus_one_only());            // Rails `strict_loading_n_plus_one_only?`
# Ok(()) }
```

With `db.set_action_on_strict_loading_violation(StrictLoadingAction::Log)` a violation runs the read and reaches
`db.on_strict_loading_violation(|e| ..)`; `e.message()` is the text Rails logs
(``  `Author` is marked for strict_loading. The Book association named `:books` cannot be lazily loaded.  ``) and
`db.action_on_strict_loading_violation()` reads the setting back. A nested-attributes write on a `deprecated`
association (`Graph::nested`) reports the use as `MethodKind::NestedAttributes` (`books_attributes=`).

## 587. `references` and `eager_loading?`: a `includes(..)` that the query names becomes a join

`includes(..)` is Rails `includes`: it preloads, unless the query refers to the included table, and then it reads the include through a join (Rails `eager_loading?`, `references_eager_loaded_tables?`). A query refers to a table when:

- `references(Post::comments)` names it (Rails `references(:comments)`; `references(())` names none);
- a typed condition, `having` or order term is on a column of another table (`Comment::body.eq("Bla")`);
- a raw order text starts with `table.` (`order(sql::raw_expr::<String>("comments.label ASC"))`): Rails reads `/^\W?(\w+)\W?\./`, so `"a.x, b.y"` names `a` only and `"foo(a.x)"` none.

A query that `joins(..)` the relation it includes reads it from that join too, and answers each record once:
`Post::query().joins(Post::comments).includes(Post::comments)`. A `left_joins(..)` does not turn the include into a join.

```rust
# use loco_orm::prelude::*;
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::sql;
# #[model(table_name = "posts")]
# #[has_many(comments: Comment)]
# pub struct Post { pub id: Id<Post> }
# #[model(table_name = "comments")]
# #[belongs_to(post: Post)]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Id<Post>, pub label: String }
# fn main() {}
# fn run() {
let q = Post::query().includes(Post::comments).order(sql::raw_expr::<String>("comments.label desc"));
q.eager_loading();   // true: one statement, the comments joined
q.references_values();  // ["comments"]
# }
```

Every read, calculation and bulk write takes the join: `first`, `find`, `count`, `exists`, `ids`, `sum`, `group(..)`, `find_each`, `update_all`,
`delete_all` and `destroy_all` as well as `all`. What counts or lists records takes each one once, and a limit counts records. What is nested in
the include is joined too. A calculation on a column (`sum`, `average`, `minimum`, `maximum`), `pluck` and `pick` join the includes even when the
query names none of their tables, as in Rails: `Post::query().includes(Post::comments).sum(Post::views)` adds a post once for each comment. `preload(..)`
is never joined. `select(..)` does not join the includes: name the table with `left_joins`.

The model's own table is never a reference to load (`order("posts.title")` stays a preload), and a table the query joins itself is already read. `Query::references_values()` and `Query::eager_loading()` answer what Rails' do. An include with a filter, an order or an owner-dependent scope stays a preload. `eager_load(..)` is unchanged (always a join).

## 588. Raw SQL text in order, joins and `from`

- `order(sql::raw_expr::<T>(text))` is `order(Arel.sql(text))`; with values, `raw::condition(text).bind(..).expr::<T>()`. The text is written as given. `reverse_order` / `last` rewrite it as Rails does (each comma part's `ASC` / `DESC` swapped or `DESC` appended); a function of several arguments or `NULLS FIRST` / `LAST` is an error naming the text. Under an `eager_load` limit the text goes into the distinct select list without its direction.
- `joins_sql(text)` is `joins("LEFT JOIN ..")` (blank text adds nothing); it is written after the typed joins.
- `from_raw("..")` takes a literal; `from_text(String)` takes text the program built (`format!("({}) grouped", relation.to_sql(..)?)`).
- A bare `&str` is not an order term: `order("title")` does not compile, which is the "dangerous query method" guard.

## 597. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Loading helpers**

| Name | What it is |
|---|---|
| `CollectionMark` | The strict mark of the rows a record in `n_plus_one_only` mode read from a `has_many` (Rails `Association#set_strict_loading`). |
| `CountAlias` | A marker type naming one `with_count_as` count. |
| `LooseMark` | The off switch of strict loading (Rails `strict_loading!(false)` on a record, `strict_loading(false)` on a relation): the rows of a load list that starts with it are not strict. |
| `before_add_count` | How many `before_add` callbacks the relation declares (Rails `Model.before_add_for_<name>.length`): a relation with the same name on another model has its own list. |
| `klass_of` | The class a relation targets (Rails `reflection.klass`): an error for a polymorphic `belongs_to`, whose class is only known per row. |
