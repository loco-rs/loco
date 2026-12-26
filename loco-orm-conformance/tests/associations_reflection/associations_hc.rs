//! Unit HC (D223): the rows HB (D218) left. `reflection_test.rb` over the typed reflection values
//! built here: `foreign_type` / `foreign_key` on `as` and `morph_to`, and `AggregateInfo` for
//! `composed_of`. A Rails reflection is `RelationInfo::describe(Model::relation)`.
#![allow(non_snake_case)]
use loco_orm::{aggregate_of, foreign_type_of, AggregateInfo, RelColumn, RelationInfo};
use loco_orm_conformance::ar::assoc::f1::{Edge, Vertex};
use loco_orm_conformance::ar::assoc::hb::Class;
use loco_orm_conformance::ar::assoc::q3::{Address, Customer, GpsLocation, Money};
use loco_orm_conformance::ar::assoc::t1::Sponsor;
use loco_orm_conformance::ar::hc;
use loco_orm_conformance::fixtures::books;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn reflection__test_type() {
    let _cx = Cx::new(&[]).await;
    check(
        "L476",
        &RelationInfo::describe(hc::ImagePost::taggings)
            .type_column
            .unwrap()
            .name(),
    );
    // `has_many :images, as: :imageable, foreign_key: :imageable_identifier, foreign_type: :imageable_class`
    check(
        "L477",
        &RelationInfo::describe(hc::ImagePost::images)
            .type_column
            .unwrap()
            .name(),
    );
    check(
        "L478",
        &RelationInfo::describe(hc::ImagePost::readers)
            .type_column
            .map(RelColumn::name),
    );
}

#[tokio::test]
async fn reflection__test_foreign_type() {
    let _cx = Cx::new(&[]).await;
    check("L482", &foreign_type_of(Sponsor::sponsorable).name());
    // `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type, foreign_key: :sponsorable_id`
    check("L483", &foreign_type_of(hc::SponsorThing::thing).name());
    check(
        "L484",
        &RelationInfo::describe(Sponsor::sponsor_club)
            .type_column
            .map(RelColumn::name),
    );
}

#[tokio::test]
async fn reflection__test_aggregation_reflection() {
    // `reflect_on_all_aggregations`: a model does not list what it is composed of.
    if known_gap(Dialect::Sqlite, "aggregation-list")
        || known_gap(Dialect::Postgres, "aggregation-list")
    {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The reflections the test builds by hand, as values.
    let for_address = AggregateInfo {
        name: "address",
        model: "Customer",
        class: "Address",
        mapping: vec![
            (RelColumn::new("customers", "address_street"), "street"),
            (RelColumn::new("customers", "address_city"), "city"),
            (RelColumn::new("customers", "address_country"), "country"),
        ],
        allow_nil: true,
    };
    let for_balance = AggregateInfo {
        name: "balance",
        model: "Customer",
        class: "Money",
        mapping: vec![(RelColumn::new("customers", "balance"), "amount")],
        allow_nil: false,
    };
    let for_gps_location = AggregateInfo {
        name: "gps_location",
        model: "Customer",
        class: "GpsLocation",
        mapping: vec![(RelColumn::new("customers", "gps_location"), "gps_location")],
        allow_nil: true,
    };
    // `Customer.reflect_on_all_aggregations`: the `composed_of` impls of the model.
    let all = [
        aggregate_of::<Customer, Address>(),
        aggregate_of::<Customer, Money>(),
        aggregate_of::<Customer, GpsLocation>(),
    ];
    check("L254", &all.contains(&for_gps_location));
    check("L255", &all.contains(&for_balance));
    check("L256", &all.contains(&for_address));
    check(
        "L258",
        &(aggregate_of::<Customer, Address>() == for_address),
    );
    check("L260", &Class(aggregate_of::<Customer, Address>().class));
    check("L262", &Class(aggregate_of::<Customer, Money>().class));
}

#[tokio::test]
async fn reflection__test_counter_cache_column_defaults_when_counter_cache_hash_omits_column() {
    let _cx = Cx::new(&[]).await;
    let books = RelationInfo::describe(hc::CounterInactiveAuthor::books);
    check("L746", &books.counter_cache.map(RelColumn::name));
}

#[tokio::test]
async fn reflection__test_association_primary_key_raises_when_missing_primary_key() {
    let _cx = Cx::new(&[]).await;
    // `Reflection.create(:has_many, :edge, nil, {}, Author)`: a link to a model with no key.
    check_err(
        "L457",
        &RelationInfo::describe(hc::Author::edges).try_association_primary_key(),
    );
    // A `through` whose source reaches it (`Vertex -> sinks -> sink_edges`).
    check_err(
        "L462",
        &RelationInfo::describe(Vertex::sink_sink_edges).try_association_primary_key(),
    );
}

#[tokio::test]
async fn reflection__test_active_record_primary_key_raises_when_missing_primary_key() {
    let _cx = Cx::new(&[]).await;
    // `Reflection.create(:has_many, :author, nil, {}, Edge)`: Rust declares the link from the
    // keyless model as the `belongs_to` it has.
    check_err(
        "L472",
        &RelationInfo::describe(Edge::source).try_active_record_primary_key(),
    );
}

// ---- hooks that record database state (`callback-instance-state`) ------------------------------

fn count_after_create() -> Option<i64> {
    let seen = hc::COUNT_AFTER_CREATE.load(Ordering::SeqCst);
    (seen >= 0).then_some(seen)
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_from_association_should_respect_passed_attributes_over_default_scope(
) {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = hc::CountCar::new()
        .set(hc::CountCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let exotic = || {
        car.related(hc::CountCar::bulbs)
            .filter(hc::CountBulb::name.eq("exotic"))
    };
    // Each bulb is a new object: the count a hook took inside `after_create` starts unset.
    hc::COUNT_AFTER_CREATE.store(-1, Ordering::SeqCst);
    let built = exotic().build(hc::CountBulb::new());
    check("L235", &built.get(hc::CountBulb::name));
    check("L236", &count_after_create());
    hc::COUNT_AFTER_CREATE.store(-1, Ordering::SeqCst);
    let created = exotic().create(hc::CountBulb::new()).on(&tx).await.unwrap();
    check("L239", &created.name);
    check("L240", &count_after_create());
    hc::COUNT_AFTER_CREATE.store(-1, Ordering::SeqCst);
    let created = exotic().create(hc::CountBulb::new()).on(&tx).await.unwrap();
    check("L243", &created.name);
    check("L244", &count_after_create());
    let named = || hc::CountBulb::new().set(hc::CountBulb::name, "exotic");
    let built = car.assoc(hc::CountCar::bulbs).build(named());
    check("L247", &built.get(hc::CountBulb::name));
    let created = car
        .assoc(hc::CountCar::bulbs)
        .create(named())
        .on(&tx)
        .await
        .unwrap();
    check("L250", &created.name);
    let created = car
        .assoc(hc::CountCar::bulbs)
        .create(named())
        .on(&tx)
        .await
        .unwrap();
    check("L253", &created.name);
    let not_awesome = || hc::CountBulb::new().set(hc::CountBulb::frickinawesome, false);
    let built = car.assoc(hc::CountCar::awesome_bulbs).build(not_awesome());
    check("L256", &built.get(hc::CountBulb::frickinawesome));
    let created = car
        .assoc(hc::CountCar::awesome_bulbs)
        .create(not_awesome())
        .on(&tx)
        .await
        .unwrap();
    check("L259", &created.frickinawesome);
    let created = car
        .assoc(hc::CountCar::awesome_bulbs)
        .create(not_awesome())
        .on(&tx)
        .await
        .unwrap();
    check("L262", &created.frickinawesome);
}

#[tokio::test]
async fn associations__has_many_associations__test_create_children_could_be_rolled_back_by_after_save(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let firm = hc::RollbackFirm::new()
        .set(hc::RollbackFirm::type_, "Firm")
        .set(hc::RollbackFirm::name, "A New Firm, Inc")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Client.count`, as `assert_no_difference` reads it after the block.
    let clients = || {
        hc::RollbackClient::query()
            .filter(hc::RollbackClient::type_.eq("Client"))
            .count()
            .on(&tx)
    };
    let called = || match hc::ROLLBACK_ON_CREATE_CALLED.load(Ordering::SeqCst) {
        -1 => None,
        seen => Some(seen == 1),
    };
    hc::ROLLBACK_ON_CREATE_CALLED.store(-1, Ordering::SeqCst);
    // `cli.rollback_on_save = true; assert_not cli.rollback_on_create_called`
    hc::ROLLBACK_ON_SAVE.store(true, Ordering::SeqCst);
    check("L3179/0:refute", &called());
    // `create` runs in a transaction of its own: a savepoint of the test's.
    let created = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            firm.assoc(hc::RollbackFirm::clients)
                .create(hc::RollbackClient::new().set(hc::RollbackClient::name, "New Client"))
                .on(sp)
                .await
        })
        .await;
    hc::ROLLBACK_ON_SAVE.store(false, Ordering::SeqCst);
    if let Ok(client) = created {
        panic!("the after_save rollback left the client stored: {client:?}");
    }
    check("L3179/1:assert", &called().unwrap_or(false));
    check("L3179/4:assert_equal", &clients().await.unwrap());
}

// ---- the models the harness lacked -----------------------------------------------------------------

#[tokio::test]
#[allow(
    clippy::match_wildcard_for_single_variants,
    reason = "the wildcard stands for every other dialect; test code"
)]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through_with_nonstandard_id(
) {
    // Rails ran this on 2026-12-02 (SQLite) and 2026-12-05 (Postgres) at 17:02:33 UTC;
    // `updated_on` is the day it stamped.
    let at = match Dialect::current() {
        Dialect::Postgres => 1_796_490_153,
        _ => 1_796_230_953,
    };
    let now = loco_orm::Timestamp::from_timestamp(at, 0).unwrap_or_default();
    let cx = Cx::at(&["books", "citations", "posts"], now).await;
    let tx = cx.tx().await;
    let awdr = hc::EnumBook::find(books::AWDR).on(&tx).await.unwrap();
    let references = || {
        awdr.related(hc::EnumBook::references)
            .order(hc::EnumBook::id)
            .all()
            .on(&tx)
    };
    let before = references().await.unwrap();
    let book = hc::EnumBook::new()
        .set(hc::EnumBook::name, "Getting Real")
        .create()
        .on(&tx)
        .await
        .unwrap();
    awdr.assoc(hc::EnumBook::references)
        .push(&book)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L564",
        &(awdr
            .related(hc::EnumBook::references)
            .count()
            .on(&tx)
            .await
            .unwrap()),
    );
    let with_book = references().await.unwrap();
    awdr.assoc(hc::EnumBook::references)
        .delete(&book)
        .on(&tx)
        .await
        .unwrap();
    let after = references().await.unwrap();
    // `delete` answers the records it removed from the collection.
    let removed: Vec<_> = with_book
        .iter()
        .filter(|r| !after.iter().any(|a| a.id == r.id))
        .collect();
    check("L566", &removed);
    check("L567", &after.len());
    check(
        "L568",
        &awdr
            .related(hc::EnumBook::references)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L569",
        &before
            .iter()
            .filter(|b| !after.iter().any(|a| a.id == b.id))
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
#[allow(
    clippy::match_wildcard_for_single_variants,
    reason = "the wildcard stands for every other dialect; test code"
)]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_and_belongs_to_many(
) {
    // The tables are the test's own (Rails' `setup` creates them, `teardown` drops them).
    let cx = Cx::isolated(&[]).await;
    let (key, int) = match Dialect::current() {
        Dialect::Postgres => ("bigserial PRIMARY KEY", "integer"),
        _ => ("integer PRIMARY KEY AUTOINCREMENT NOT NULL", "integer"),
    };
    for sql in [
        format!("CREATE TABLE crises_messes (crisis_id {int}, mess_id {int})"),
        format!("CREATE TABLE messes (id {key}, name varchar)"),
        format!("CREATE TABLE crises (id {key}, name varchar)"),
    ] {
        loco_orm::raw::execute(&sql)
            .run()
            .on(cx.db())
            .await
            .unwrap();
    }
    let loaded = async {
        hc::Crisis::query()
            .includes(hc::Crisis::messes)
            .all()
            .on(cx.db())
            .await?;
        // the value of the block is the last `to_a`
        let messes = hc::Mess::query()
            .includes(hc::Mess::crises)
            .all()
            .on(cx.db())
            .await?;
        Ok::<_, loco_orm::Error>(
            messes
                .iter()
                .map(|m| m.id.get().to_owned())
                .collect::<Vec<i64>>(),
        )
    }
    .await;
    for table in ["crises_messes", "messes", "crises"] {
        loco_orm::raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(cx.db())
            .await
            .unwrap();
    }
    check("L126", &loaded);
}

/// `assert_equal_after_sort`'s sort: by id.
fn by_id(mut posts: Vec<hc::EagerPost>) -> Vec<hc::EagerPost> {
    posts.sort_by_key(|p| *p.id.get());
    posts
}

/// `[Author, Category].each`: the three eager shapes of one model (`includes(:posts, :other_posts,
/// :special_posts)`, `includes(:posts, :other_posts)`, `includes(:posts, :special_posts)`) read
/// against the records loaded without any.
macro_rules! eager_post_types {
    ($tx:expr, $model:ident) => {{
        let tx = $tx;
        let plain = hc::$model::query()
            .order(hc::$model::id)
            .all()
            .on(tx)
            .await
            .unwrap();
        let all = hc::$model::query()
            .order(hc::$model::id)
            .includes(hc::$model::posts)
            .includes(hc::$model::other_posts)
            .includes(hc::$model::special_posts)
            .all()
            .on(tx)
            .await
            .unwrap();
        let with_other = hc::$model::query()
            .order(hc::$model::id)
            .includes(hc::$model::posts)
            .includes(hc::$model::other_posts)
            .all()
            .on(tx)
            .await
            .unwrap();
        let with_special = hc::$model::query()
            .order(hc::$model::id)
            .includes(hc::$model::posts)
            .includes(hc::$model::special_posts)
            .all()
            .on(tx)
            .await
            .unwrap();
        for i in 0..plain.len() {
            check("L1047", &*all[i]);
            let lazy_posts = |m: &hc::$model| {
                m.related(hc::$model::posts)
                    .order(hc::EagerPost::id)
                    .all()
                    .on(tx)
            };
            let lazy_other = |m: &hc::$model| {
                m.related(hc::$model::other_posts)
                    .order(hc::EagerPost::id)
                    .all()
                    .on(tx)
            };
            let lazy_special = |m: &hc::$model| {
                m.related(hc::$model::special_posts)
                    .order(hc::EagerPost::id)
                    .all()
                    .on(tx)
            };
            check("L1781", &by_id(all[i].posts().to_vec()));
            // `post_types[1..-1]`: `other_posts`, then `special_posts`
            check("L1052", &*with_other[i]);
            check("L1781", &by_id(with_other[i].posts().to_vec()));
            check("L1781", &by_id(all[i].other_posts().to_vec()));
            check("L1782", &by_id(with_other[i].other_posts().to_vec()));
            check("L1052", &*with_special[i]);
            check("L1781", &by_id(with_special[i].posts().to_vec()));
            check("L1781", &by_id(all[i].special_posts().to_vec()));
            check("L1782", &by_id(with_special[i].special_posts().to_vec()));
            // what the eager loads must agree with: the records read without them
            let (posts, other, special) = (
                lazy_posts(&plain[i]).await.unwrap(),
                lazy_other(&plain[i]).await.unwrap(),
                lazy_special(&plain[i]).await.unwrap(),
            );
            let ids = |posts: Vec<hc::EagerPost>| -> Vec<i64> {
                by_id(posts).iter().map(|p| *p.id.get()).collect()
            };
            must(
                "posts: eager and lazy agree",
                ids(all[i].posts().to_vec()) == ids(posts),
            );
            must(
                "other_posts: eager and lazy agree",
                ids(all[i].other_posts().to_vec()) == ids(other),
            );
            must(
                "special_posts: eager and lazy agree",
                ids(all[i].special_posts().to_vec()) == ids(special),
            );
        }
    }};
}

#[tokio::test]
async fn associations__eager__test_eager_with_multiple_associations_with_same_table_has_many_and_habtm(
) {
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "categories",
        "categories_posts",
    ])
    .await;
    let tx = cx.tx().await;
    eager_post_types!(&tx, EagerAuthor);
    eager_post_types!(&tx, EagerCategory);
}

/// A fact the Rails assertion states by comparing two reads: the port stops when it does not hold.
fn must(what: &str, holds: bool) {
    if !holds {
        panic!("{what}");
    }
}
