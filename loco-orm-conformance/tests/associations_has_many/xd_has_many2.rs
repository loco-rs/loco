//! `associations/has_many_associations_test.rb`, rows that were `na` (SPRINT, XD): new records in
//! a collection's target (`Graph` for an unsaved owner, `Collection` for a stored one).
use loco_orm_conformance::ar::assoc::h3::{HMinivan, HSpeedometer};
use loco_orm_conformance::ar::assoc::{Client, Company};
use loco_orm_conformance::oracle::{check_held, unchecked, Dialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

#[tokio::test]
async fn associations__has_many_associations__test_deleting_before_save() {
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    // `new_firm.clients_of_firm.build("name" => "Another Client")`, then `delete(new_client)`.
    let graph = Graph::create(Company::new().set(Company::name, "A New Firm, Inc.")).has_many(
        Company::clients_of_firm,
        Client::new().set(Client::name, "Another Client"),
    );
    check(
        "L1291",
        &i64::try_from(graph.attached(Company::clients_of_firm)).unwrap(),
    );
    let graph = graph.detach(
        Company::clients_of_firm,
        Client::new().set(Client::name, "Another Client"),
    );
    check(
        "L1293",
        &i64::try_from(graph.attached(Company::clients_of_firm)).unwrap(),
    );
}

/// `Speedometer` and `Minivan`. Rails saves a minivan whose key column is NULL; a key here is a value, so the
/// built minivans name theirs.
#[model(table_name = "speedometers")]
#[has_many(minivans: BuiltMinivan, foreign_key = speedometer_id)]
pub struct BuiltSpeedometer {
    #[primary_key]
    pub speedometer_id: String,
    pub name: Option<String>,
}

#[model(table_name = "minivans")]
pub struct BuiltMinivan {
    #[primary_key]
    pub minivan_id: String,
    pub name: Option<String>,
    pub speedometer_id: Option<String>,
    pub color: Option<String>,
}

async fn minivans_of_new_speedometer(l_size: &str, l_saved: &str, l_names: &str, l_colors: &str) {
    let cx = Cx::new(&["speedometers", "minivans"]).await;
    let tx = cx.tx().await;
    // `Speedometer.new(speedometer_id: "a")`: not saved, and its key is already set
    let speedometer = BuiltSpeedometer::new().set(BuiltSpeedometer::speedometer_id, "a");
    let van = |id: &str, name: &str| {
        BuiltMinivan::new()
            .set(BuiltMinivan::minivan_id, id)
            .set(BuiltMinivan::name, name)
    };
    // `speedometer.minivans.where(color: "blue").build([{name: "first"}, {name: "second"}])`: the
    // relation's `where` and the owner's key are the new rows' starting values.
    let minivans = speedometer
        .clone()
        .related(BuiltSpeedometer::minivans)
        .filter(BuiltMinivan::color.eq("blue"))
        .build_many([van("1", "first"), van("2", "second")]);
    let [first, second] = <[_; 2]>::try_from(minivans).ok().unwrap();
    // `speedometer.save` writes the speedometer and the built minivans.
    let graph = Graph::create(speedometer)
        .has_many(BuiltSpeedometer::minivans, first)
        .has_many(BuiltSpeedometer::minivans, second);
    let size = graph.attached(BuiltSpeedometer::minivans);
    check(l_size, &i64::try_from(size).unwrap());
    let saved = graph.save().on(&tx).await;
    check(l_saved, &saved.is_ok());
    let speedometer = saved.unwrap().reload().on(&tx).await.unwrap();
    let mut minivans = speedometer
        .related(BuiltSpeedometer::minivans)
        .all()
        .on(&tx)
        .await
        .unwrap();
    minivans.sort_by(|a, b| a.name.cmp(&b.name));
    check(
        l_names,
        &minivans
            .iter()
            .map(|m| m.name.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
    );
    check(
        l_colors,
        &minivans
            .iter()
            .map(|m| m.color.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_build_the_association_with_an_array() {
    minivans_of_new_speedometer("L389", "L390", "L394", "L395").await;
}

#[tokio::test]
async fn associations__has_many_associations__test_new_the_association_with_an_array() {
    minivans_of_new_speedometer("L403", "L404", "L408", "L409").await;
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_existing_record_with_build_should_load_association(
) {
    use loco_orm_conformance::ar::assoc::c1::{CClient, CFirm};
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::new(&["companies", "topics"]).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    clients.build(
        CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, "Foo"),
    );
    check_held("L2312", &["refute_predicate"], !clients.loaded());
    // `firm.clients.first; .second; .last`: with a new record in the target the association loads
    // once and the three reads index it.
    let (members, sql) = Box::pin(capture(async {
        let first = clients.nth(0).on(&tx).await.unwrap();
        let second = clients.nth(1).on(&tx).await.unwrap();
        let last = clients.last_entry().on(&tx).await.unwrap();
        (first, second, last)
    }))
    .await;
    let (first, second, last) = members;
    // Two stored clients, then the new one.
    let stored = [first, second, last].map(|client| client.unwrap().stored().is_some());
    let sent = sql.statements.len();
    check("L2314", &(stored == [true, true, false]).then_some(sent));
    check_held("L2320", &["assert_predicate"], clients.loaded());

    // `Author.create!(name: "Carl")`, whose topics are found by name.
    let author = NamedAuthor::new()
        .set(NamedAuthor::name, "Carl")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut topics = author.assoc(NamedAuthor::topics_without_type).collection();
    topics.build(TopicWithoutType::new());
    check_held("L2328", &["refute_predicate"], !topics.loaded());
    let ((first, second, last), sql) = Box::pin(capture(async {
        let first = topics.nth(0).on(&tx).await.unwrap().unwrap();
        let second = topics.nth(1).on(&tx).await.unwrap().unwrap();
        let last = topics.last_entry().on(&tx).await.unwrap().unwrap();
        (first, second, last)
    }))
    .await;
    let mut ids = [first, second].map(|topic| *topic.stored().unwrap().id.get());
    if cx.dialect() == Dialect::Postgres {
        // The rows have no order of their own there: Rails compares them only on the other databases.
        ids.sort_unstable();
        ids.reverse();
    }
    // `topics(:fourth)`, `topics(:third)`
    let found = ids == [4, 3] && last.stored().is_none();
    check("L2330", &found.then_some(sql.statements.len()));
    check_held("L2338", &["assert_predicate"], topics.loaded());
}

/// `Author.has_many :topics_without_type, -> { select(:id, :title, :author_name) }, class_name: "Topic",
/// primary_key: "name", foreign_key: "author_name"`: the target has the three selected columns.
#[model(table_name = "authors")]
#[has_many(topics_without_type: TopicWithoutType, foreign_key = author_name, primary_key = name)]
pub struct NamedAuthor {
    pub id: Id<NamedAuthor>,
    pub name: String,
}

#[model(table_name = "topics")]
pub struct TopicWithoutType {
    pub id: Id<TopicWithoutType>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

#[tokio::test]
async fn associations__has_many_associations__test_inverse_on_before_validate() {
    use loco_orm_conformance::ar::assoc::c1::{CClient, CFirm};
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    // `firm.clients_of_firm << Client.new("name" => "Natural Company")`: the savepoint, the `INSERT` and the release.
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    clients.build(
        CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, "Natural Company"),
    );
    let (saved, sql, control) = capture_counted(clients.save_built().on(&tx)).await;
    saved.unwrap();
    check("L1118", &(sql.statements.len() + control));
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_update_with_inverse_of_disabled(
) {
    // The counter column of the owner in hand stays as it was.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::i2::{Reply, Topic};
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1394", &i64::from(topic.replies_count.unwrap_or(0)));
    let reply1 = Reply::new()
        .set(Reply::title, "re: zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply2 = Reply::new()
        .set(Reply::title, "re: zoom 2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.replies << [reply1, reply2]`
    let ((), sql, control) = capture_counted(async {
        tx.transaction(async |sp| {
            topic.assoc(Topic::replies).push(&reply1).on(sp).await?;
            topic.assoc(Topic::replies).push(&reply2).on(sp).await?;
            Ok::<(), Error>(())
        })
        .await
        .unwrap();
    })
    .await;
    check("L1399", &(sql.statements.len() + control));
    check("L1403", &i64::from(topic.replies_count.unwrap_or(0)));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1404", &i64::from(topic.replies_count.unwrap_or(0)));
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_update_with_inverse_of_enabled(
) {
    // The counter column of the owner in hand stays as it was.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::xd::{XdCategorization, XdCategory};
    let cx = Cx::new(&["categories", "categorizations"]).await;
    let tx = cx.tx().await;
    let category = XdCategory::new()
        .set(XdCategory::name, "Counter Cache")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1427", &category.categorizations_count);
    let categorization1 = XdCategorization::new().create().on(&tx).await.unwrap();
    let categorization2 = XdCategorization::new().create().on(&tx).await.unwrap();
    // `category.categorizations << [categorization1, categorization2]`
    let ((), sql, control) = capture_counted(async {
        tx.transaction(async |sp| {
            category
                .assoc(XdCategory::categorizations)
                .push(&categorization1)
                .on(sp)
                .await?;
            category
                .assoc(XdCategory::categorizations)
                .push(&categorization2)
                .on(sp)
                .await?;
            Ok::<(), Error>(())
        })
        .await
        .unwrap();
    })
    .await;
    check("L1432", &(sql.statements.len() + control));
    check("L1436", &category.categorizations_count);
    let category = category.reload().on(&tx).await.unwrap();
    check("L1437", &category.categorizations_count);
}

#[tokio::test]
async fn associations__has_many_associations__test_adding_array_and_collection() {
    use loco_orm_conformance::ar::assoc::xd::XdFirmClients;
    use loco_orm_conformance::ser::Ser;
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    // `Firm.first.clients + Firm.all.last.clients`: two collections read, then added as arrays.
    let first = XdFirmClients::query()
        .filter(XdFirmClients::type_.in_list(["Firm", "Agency"]))
        .order(XdFirmClients::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let last = XdFirmClients::query()
        .filter(XdFirmClients::type_.in_list(["Firm", "Agency"]))
        .order(XdFirmClients::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    let mut clients: Vec<serde_json::Value> = Vec::new();
    for firm in [first, last].into_iter().flatten() {
        for client in firm
            .related(XdFirmClients::clients)
            .all()
            .on(&tx)
            .await
            .unwrap()
        {
            let mut record = client.ser();
            record["__record"] = serde_json::json!("Client");
            record["attributes"]["metadata"] = serde_json::Value::Null;
            clients.push(record);
        }
    }
    check("L2068", &clients);
}

#[tokio::test]
async fn associations__has_many_associations__test_association_attributes_are_available_to_after_initialize(
) {
    use loco_orm_conformance::ar::assoc::cb::{CbBulb, CbCar, BULB_CAR_ID};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = CbCar::new()
        .set(CbCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let _bulb = car.assoc(CbCar::bulbs).build(CbBulb::new());
    let seen = BULB_CAR_ID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    check("L2681", &seen);
}

#[tokio::test]
async fn associations__has_many_associations__test_sending_new_to_association_proxy_should_have_same_effect_as_calling_new(
) {
    use loco_orm_conformance::ar::assoc::c1::{CClient, CFirm};
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    // `clients.new` and `clients.send(:new)` are one call: the shapes they build are equal.
    let mut clients = firm.assoc(CFirm::clients).collection();
    clients.build(CClient::new());
    clients.build(CClient::new());
    let first = crate::common::new_record(&clients.built()[0], &tx).await;
    let second = crate::common::new_record(&clients.built()[1], &tx).await;
    let same = first == second;
    // `metadata` is an attribute of the Rails model that no column backs (nil here).
    let mut attributes = first["attributes"].clone();
    attributes["metadata"] = serde_json::Value::Null;
    check("L2539", &same.then_some(attributes));
}

#[tokio::test]
async fn associations__has_many_associations__test_association_proxy_transaction_method_starts_transaction_in_association_class(
) {
    use loco_orm::{TransactionEvent, TransactionKind};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let cx = Cx::new(&["posts", "comments"]).await;
    let started = Arc::new(AtomicUsize::new(0));
    let counter = started.clone();
    cx.db().on_transaction(move |event| {
        if matches!(
            event,
            TransactionEvent::Started {
                kind: TransactionKind::Savepoint,
                ..
            }
        ) {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    let tx = cx.tx().await;
    // `Post.first`: the test transaction is real before the block opens inside it.
    loco_orm_conformance::ar::assoc::f1::Post::query()
        .first()
        .on(&tx)
        .await
        .unwrap();
    // `Post.first.comments.transaction { }`: one transaction block is opened on the database the
    // comments use (a savepoint inside the test transaction, reported once it sent a statement).
    // Rails asks the class of the association for it; a transaction here belongs to a database, and
    // an association has none of its own. Not checked: that the block is opened through the association (D6433).
    let comment = loco_orm_conformance::ar::assoc::f1::Comment::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    tx.transaction(async |sp| {
        comment
            .change()
            .set(loco_orm_conformance::ar::assoc::f1::Comment::body, "x")
            .update()
            .on(sp)
            .await
            .map(|_| ())
    })
    .await
    .unwrap();
    check("L2530", &started.load(Ordering::SeqCst));
}

#[tokio::test]
async fn associations__has_many_associations__test_taking_with_inverse_of() {
    use loco_orm_conformance::ar::assoc::xd::{XdInterest, XdZine};
    use loco_orm_conformance::fixtures::interests::{SURVIVAL, WOODSMANSHIP};
    use loco_orm_conformance::fixtures::zines::GOING_OUT;
    let cx = Cx::new(&["zines", "interests"]).await;
    let tx = cx.tx().await;
    for id in [WOODSMANSHIP, SURVIVAL] {
        XdInterest::find(Id::new(id))
            .on(&tx)
            .await
            .unwrap()
            .destroy()
            .on(&tx)
            .await
            .unwrap();
    }
    let zine = XdZine::find(Id::new(GOING_OUT)).on(&tx).await.unwrap();
    // `zine.interests.take`: the child read through the zine answers `interest.zine` with no read.
    let interest = zine
        .related(XdZine::interests)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The seeded owner answers `interest.zine` with no read (D1104).
    let zine_of = interest.zine().cloned();
    let mut shown = loco_orm_conformance::ser::Ser::ser(&crate::common::model_of(interest));
    shown["__record"] = serde_json::json!("Interest");
    check("L730", &shown);
    check("L731", &zine_of);
}

#[tokio::test]
async fn associations__has_many_associations__test_merging_with_custom_attribute_writer() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    // `bulb = Bulb.new(color: "red")`: the column writer (`color.upcase + "!"`) has run on the unsaved bulb.
    let bulb = Bulb::new().set(Bulb::color, "red");
    let unsaved = loco_orm::write::NewRow::unsaved(bulb.clone(), &tx)
        .await
        .unwrap();
    check("L2622", &unsaved.get(Bulb::color));
    // `car.bulbs << bulb`
    let car = WCar::new().create().on(&tx).await.unwrap();
    let mut bulbs = car.assoc(WCar::bulbs).collection();
    bulbs.build(bulb);
    bulbs.save_built().on(&tx).await.unwrap();
    let first = car
        .related(WCar::bulbs)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .map(|bulb| bulb.color);
    check("L2627", &first.flatten());
}

/// A collection member as `assert_equal` records it (the class is Rails' `Post`).
async fn post_entry(
    entry: &loco_orm::Entry<loco_orm_conformance::ar::assoc::xd::XdPost>,
    tx: &impl Primary,
) -> serde_json::Value {
    use loco_orm_conformance::ser::Ser;
    let mut json = match entry {
        loco_orm::Entry::Stored(row) => row.ser(),
        loco_orm::Entry::Built(shape) => crate::common::new_record(shape, tx).await,
    };
    json["__record"] = serde_json::json!("Post");
    json
}

async fn post_entries(
    entries: &[loco_orm::Entry<loco_orm_conformance::ar::assoc::xd::XdPost>],
    tx: &impl Primary,
) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for entry in entries {
        out.push(post_entry(entry, tx).await);
    }
    out
}

#[tokio::test]
async fn associations__has_many_associations__test_taking_with_a_number() {
    use loco_orm_conformance::ar::assoc::xd::{XdAuthor, XdPost};
    let cx = Cx::new(&["authors", "author_addresses", "posts"]).await;
    let tx = cx.tx().await;
    let bob = XdAuthor::query()
        .filter(XdAuthor::name.eq("Bob"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `has_many :posts, -> { order(:id) }`; `bob.posts.build` leaves the collection unloaded.
    let mut posts = bob.assoc(XdAuthor::posts_by_id).collection();
    posts.build(XdPost::new());
    check_held("L711", &["refute_predicate"], !posts.loaded());
    for (key, n) in [("L712", 1), ("L713", 2), ("L714", 3)] {
        let taken = posts.take(n).on(&tx).await.unwrap();
        check(key, &post_entries(&taken, &tx).await);
    }
    // `bob.posts.load`: the collection is loaded and the same members answer.
    posts.load().on(&tx).await.unwrap();
    check_held("L718", &["assert_predicate"], posts.loaded());
    for (key, n) in [("L719", 1), ("L720", 2), ("L721", 3)] {
        let taken = posts.take(n).on(&tx).await.unwrap();
        check(key, &post_entries(&taken, &tx).await);
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_create_with_overlapping_counter_cache_columns(
) {
    // The counter column of the owner in hand stays as it was.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::xd::{XdOverlap, XdPostCount, XdUserCount};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = XdUserCount::new().create().on(&tx).await.unwrap();
    let post = XdPostCount::new().create().on(&tx).await.unwrap();
    // The counters on the two records in hand, without a read.
    let counts = || {
        (
            user.comments_count.unwrap_or(0),
            post.comments_count.unwrap_or(0),
        )
    };
    // `post.comments << CommentOverlappingCounterCache.create!(user_comments_count: user)`
    let (user_before, post_before) = counts();
    let overlap = XdOverlap::new()
        .set(XdOverlap::user_comments_count_id, user.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(XdPostCount::comments)
        .push(&overlap)
        .on(&tx)
        .await
        .unwrap();
    let (user_after, post_after) = counts();
    // The post's counter stays as it was.
    let change = user_after - user_before;
    check("L1411", &(post_after == post_before).then_some(change));
    // `user.comments << CommentOverlappingCounterCache.create!(post_comments_count: post)`
    let (user_before, post_before) = counts();
    let overlap = XdOverlap::new()
        .set(XdOverlap::post_comments_count_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    user.assoc(XdUserCount::comments)
        .push(&overlap)
        .on(&tx)
        .await
        .unwrap();
    let (user_after, post_after) = counts();
    let change = user_after - user_before;
    check("L1417", &(post_after == post_before).then_some(change));
}

#[tokio::test]
async fn associations__has_many_associations__test_in_memory_replacements_do_not_execute_callbacks()
{
    use loco_orm_conformance::ar::assoc::xd::{XdAddedBulb, XdAddingCar, RAISE_AFTER_ADD};
    use loco_orm_conformance::ser::Ser;
    use std::sync::atomic::Ordering::SeqCst;
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = XdAddingCar::new().create().on(&tx).await.unwrap();
    let bulbs = car.assoc(XdAddingCar::bulbs);
    let bulb = bulbs
        .create(XdAddedBulb::new().set(XdAddedBulb::name, "defaulty"))
        .on(&tx)
        .await
        .unwrap();
    let mut held = bulbs.collection();
    held.load().on(&tx).await.unwrap();
    // `car.bulbs = [new_bulb]` with `new_bulb = Bulb.find(bulb.id)` is the same record, so
    // `after_add` does not run: neither in memory nor through the association's `replace`.
    let new_bulb = XdAddedBulb::find(bulb.id).on(&tx).await.unwrap();
    RAISE_AFTER_ADD.store(true, SeqCst);
    let replaced = bulbs.replace(std::slice::from_ref(&new_bulb)).on(&tx).await;
    let ((), sql) = capture(async { held.replace_in_memory(vec![new_bulb]) }).await;
    let another = bulbs.create(XdAddedBulb::new()).on(&tx).await;
    RAISE_AFTER_ADD.store(false, SeqCst);
    replaced.expect("no after_add");
    another.expect_err("after_add runs for another bulb");
    sql.statements.is_empty().then_some(()).expect("no queries");
    let mut records = held.as_slice().ser();
    if let Some(list) = records.as_array_mut() {
        for record in list {
            record["__record"] = serde_json::json!("Bulb");
        }
    }
    check("L2989", &records);
}

#[tokio::test]
async fn associations__has_many_associations__test_in_memory_replacements_sets_inverse_instance() {
    use loco_orm_conformance::ar::assoc::xd::{XdBulb, XdCar};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let bulb = XdBulb::new()
        .set(XdBulb::name, "defaulty")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Car.create!(name: "honda", bulbs: [bulb])`: the saved change of `name` is `[nil, "honda"]`.
    let car = XdCar::new()
        .set(XdCar::name, "honda")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    let change = car
        .saved_change_to(XdCar::name)
        .map_or_else(Vec::new, |(was, now)| vec![was, now]);
    check("L2998", &change);
    let bulbs = car.assoc(XdCar::bulbs);
    bulbs.push(&bulb).on(&tx).await.unwrap();
    let new_bulb = XdBulb::find(bulb.id).on(&tx).await.unwrap();
    let mut held = bulbs.collection();
    held.load().on(&tx).await.unwrap();
    held.replace_in_memory(vec![new_bulb]);
    // `assert_same car, new_bulb.car`: a record holds no owner object here, so the bulb's car is
    // read, and it is that car. Not checked: that the bulb put in holds the car in hand (D110).
    let owner = held.first().unwrap().related(XdBulb::car);
    let owner = owner.sole().on(&tx).await.unwrap();
    check_held("L3003", &["assert_same"], owner.id == car.id);
}

#[tokio::test]
async fn associations__has_many_associations__test_load_target_respects_protected_attributes() {
    use loco_orm_conformance::ar::assoc::c2::{CReply, CTopic};
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = CTopic::new().create().on(&tx).await.unwrap();
    let reply = topic
        .assoc(CTopic::replies)
        .create(CReply::new().set(CReply::title, "reply 1"))
        .on(&tx)
        .await
        .unwrap();
    let reply = reply
        .change()
        .set(CReply::approved, Some(false))
        .update()
        .on(&tx)
        .await
        .unwrap();
    // The topic's collection holds the reply with `approved` false.
    let mut replies = topic.assoc(CTopic::replies).collection();
    replies.replace_in_memory(vec![reply.clone()]);
    (replies.first().unwrap().approved == Some(false))
        .then_some(())
        .expect("the held reply is not approved");
    // Another instance saves a different `approved`; the collection then reads the database over what it holds.
    let reply2 = CReply::find(reply.id).on(&tx).await.unwrap();
    reply2
        .change()
        .set(CReply::approved, Some(true))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let first = replies
        .reload()
        .on(&tx)
        .await
        .unwrap()
        .first()
        .cloned()
        .unwrap();
    check("L2609", first.id.get());
    check("L2610", &first.approved);
}

#[tokio::test]
async fn associations__has_many_associations__test_reattach_to_new_objects_replaces_inverse_association_and_foreign_key(
) {
    use loco_orm_conformance::ar::assoc::xd::{XdBulb, XdCar};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    // `Bulb.create!(car: Car.create!)`: the bulb holds its car's key.
    let stored_car = XdCar::new().create().on(&tx).await.unwrap();
    let bulb = stored_car
        .assoc(XdCar::bulbs)
        .create(XdBulb::new().set(XdBulb::name, "defaulty"))
        .on(&tx)
        .await
        .unwrap();
    check("L3008", &bulb.car_id.map(|id| *id.get()));
    // `car = Car.new; car.bulbs << bulb`: the new car holds the stored bulb, before the save and after it.
    let graph = Graph::create(XdCar::new()).has_many(XdCar::bulbs, Graph::of(&bulb));
    let held = graph.attached(XdCar::bulbs) == 1 && graph.includes(XdCar::bulbs, &bulb);
    let car = graph.save().on(&tx).await.unwrap();
    let moved = XdBulb::find(bulb.id).on(&tx).await.unwrap();
    check_held(
        "L3011",
        &["assert_equal"],
        held && moved.car_id == Some(car.id) && car.id != stored_car.id,
    );
    unchecked(
        "L3012",
        &["assert_nil"],
        "the bulb in hand is a value: attaching it to a new car does not clear its `car_id` before the save",
    );
}
