//! `associations/callbacks_test.rb` (unit AU, D209): the add and remove callbacks of a collection.
//! Each owner's log (`post_log`, `developers_log`, `log`) is the process-wide `take_cb_log`.
#![allow(non_snake_case)]
use crate::common::relation;
use loco_orm::{Member, Owner};
use loco_orm_conformance::ar::au::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :author_addresses, :projects, :developers`.
const FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "projects",
    "developers",
];

async fn david(tx: &Transaction<'_>) -> CbAuthor {
    CbAuthor::find(1).on(tx).await.expect("david")
}

async fn thinking(tx: &Transaction<'_>) -> CbPost {
    CbPost::find(2).on(tx).await.expect("thinking")
}

/// `assert_empty @david.post_log` of the setup.
fn setup_log() {
    check("L18", &take_cb_log());
}

#[tokio::test]
async fn associations__callbacks__test_adding_macro_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let (david, thinking) = (david(&tx).await, thinking(&tx).await);
    david
        .assoc(CbAuthor::posts_with_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    let mut log = take_cb_log();
    check("L23", &log);
    david
        .assoc(CbAuthor::posts_with_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    log.extend(take_cb_log());
    check("L25", &log);
}

#[tokio::test]
async fn associations__callbacks__test_adding_with_proc_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let (david, thinking) = (david(&tx).await, thinking(&tx).await);
    david
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    let mut log = take_cb_log();
    check("L31", &log);
    david
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    log.extend(take_cb_log());
    check("L33", &log);
}

async fn first_two(david: &CbAuthor, tx: &Transaction<'_>) -> (CbPost, CbPost) {
    let mut posts = david
        .related(CbAuthor::posts_with_callbacks)
        .order(CbPost::id)
        .all()
        .on(tx)
        .await
        .expect("posts")
        .into_iter();
    (posts.next().expect("first"), posts.next().expect("second"))
}

#[tokio::test]
async fn associations__callbacks__test_removing_with_macro_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let david = david(&tx).await;
    let (first, second) = first_two(&david, &tx).await;
    david
        .assoc(CbAuthor::posts_with_callbacks)
        .delete(&first)
        .on(&tx)
        .await
        .expect("delete");
    let mut log = take_cb_log();
    check("L40", &log);
    david
        .assoc(CbAuthor::posts_with_callbacks)
        .delete(&second)
        .on(&tx)
        .await
        .expect("delete");
    log.extend(take_cb_log());
    check("L42", &log);
}

#[tokio::test]
async fn associations__callbacks__test_removing_with_proc_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let david = david(&tx).await;
    let (first, second) = first_two(&david, &tx).await;
    david
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .delete(&first)
        .on(&tx)
        .await
        .expect("delete");
    let mut log = take_cb_log();
    check("L49", &log);
    david
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .delete(&second)
        .on(&tx)
        .await
        .expect("delete");
    log.extend(take_cb_log());
    check("L51", &log);
}

#[tokio::test]
async fn associations__callbacks__test_multiple_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let (david, thinking) = (david(&tx).await, thinking(&tx).await);
    david
        .assoc(CbAuthor::posts_with_multiple_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    let mut log = take_cb_log();
    check("L57", &log);
    david
        .assoc(CbAuthor::posts_with_multiple_callbacks)
        .push(&thinking)
        .on(&tx)
        .await
        .expect("push");
    log.extend(take_cb_log());
    check("L60", &log);
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_halt_execution_when_abort_is_trown_when_adding_to_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let author = CbAuthor::new()
        .set(CbAuthor::name, "Roger")
        .create()
        .on(&tx)
        .await
        .expect("author");
    let post = CbPost::new()
        .set(CbPost::title, "hello")
        .set(CbPost::body, "abc")
        .create()
        .on(&tx)
        .await
        .expect("post");
    // `before_add` throws `:abort`: `<<` adds nothing.
    let refused = author
        .assoc(CbAuthor::posts_with_thrown_callbacks)
        .push(&post)
        .on(&tx)
        .await;
    match refused {
        Err(Error::Aborted { .. }) => {}
        other => panic!("expected the add to be aborted, got {other:?}"),
    }
    let (rows, sql) = capture(author.related(CbAuthor::posts_with_callbacks).all().on(&tx)).await;
    check_relation_sql("L70", &sql);
    loco_orm_conformance::oracle::check_passes("L70#0", rows.expect("posts").is_empty());
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_halt_execution_when_abort_is_trown_when_removing_from_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let author = CbAuthor::new()
        .set(CbAuthor::name, "Roger")
        .create()
        .on(&tx)
        .await
        .expect("author");
    let post = CbPost::new()
        .set(CbPost::title, "hello")
        .set(CbPost::body, "abc")
        .set(CbPost::author_id, author.id)
        .create()
        .on(&tx)
        .await
        .expect("post");
    check(
        "L77",
        &author
            .related(CbAuthor::posts_with_thrown_callbacks)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
    // `before_remove` throws `:abort`: the destroy is refused and the post stays.
    let refused = author
        .assoc(CbAuthor::posts_with_thrown_callbacks)
        .destroy(&post)
        .on(&tx)
        .await;
    match refused {
        Err(Error::Aborted { .. }) => {}
        other => panic!("expected the destroy to be aborted, got {other:?}"),
    }
    check(
        "L79",
        &author
            .related(CbAuthor::posts_with_thrown_callbacks)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_with_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let morten = CbAuthor::new()
        .set(CbAuthor::name, "Morten")
        .create()
        .on(&tx)
        .await
        .expect("author");
    morten
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .create(
            CbPost::new()
                .set(CbPost::title, "Hello")
                .set(CbPost::body, "How are you doing?"),
        )
        .on(&tx)
        .await
        .expect("post");
    check("L85", &take_cb_log());
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_with_create_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let morten = CbAuthor::new()
        .set(CbAuthor::name, "Morten")
        .create()
        .on(&tx)
        .await
        .expect("author");
    morten
        .assoc(CbAuthor::posts_with_proc_callbacks)
        .create(
            CbPost::new()
                .set(CbPost::title, "Hello")
                .set(CbPost::body, "How are you doing?"),
        )
        .on(&tx)
        .await
        .expect("post");
    check("L91", &take_cb_log());
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_for_save_on_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    // Rails runs both callbacks at `build` and none at `save`. A graph runs them when its save starts, before
    // anything is written, so one log is compared with both of Rails' logs, and when the callbacks run is not
    // checked (D6256).
    let saved = Graph::create(CbAuthor::new().set(CbAuthor::name, "Jack"))
        .has_many(
            CbAuthor::posts_with_callbacks,
            CbPost::new()
                .set(CbPost::title, "Call me back!")
                .set(CbPost::body, "Before you wake up and after you sleep"),
        )
        .save()
        .on(&tx)
        .await;
    let log = take_cb_log();
    check("L99", &log);
    let (jack, ok) = match saved {
        Ok(jack) => (jack, true),
        Err(Error::Validation(errors)) => panic!("validation failed: {errors:?}"),
        Err(error) => panic!("save failed: {error}"),
    };
    check("L100", &ok);
    check(
        "L101",
        &jack
            .related(CbAuthor::posts_with_callbacks)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
    check("L102", &log);
}

#[tokio::test]
async fn associations__callbacks__test_has_many_callbacks_for_destroy_on_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let firm = CbFirm::new()
        .set(CbFirm::type_, "Firm")
        .set(CbFirm::name, "Firm")
        .create()
        .on(&tx)
        .await
        .expect("firm");
    firm.assoc(CbFirm::clients)
        .create(
            CbClient::new()
                .set(CbClient::type_, "Client")
                .set(CbClient::name, "Client"),
        )
        .on(&tx)
        .await
        .expect("client");
    take_cb_log();
    firm.destroy().on(&tx).await.expect("destroy");
    check("L110", &take_cb_log());
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_add_callback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let david = CbDeveloper::find(1).on(&tx).await.expect("david");
    let ar = CbProject::find(1).on(&tx).await.expect("active_record");
    check("L116", &take_cb_log());
    ar.assoc(CbProject::developers_with_callbacks)
        .push(&david)
        .on(&tx)
        .await
        .expect("push");
    let mut log = take_cb_log();
    check("L118", &log);
    ar.assoc(CbProject::developers_with_callbacks)
        .push(&david)
        .on(&tx)
        .await
        .expect("push");
    log.extend(take_cb_log());
    check("L120", &log);
}

/// The test's own project class: `before_add` keeps the record it is told about (`dev`) and whether it was new.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(
    developers_with_callbacks: CbDeveloper,
    join_table = "developers_projects",
    foreign_key = "project_id",
    association_foreign_key = "developer_id",
    before_add = hear_developer
)]
pub struct HearingProject {
    pub id: Id<HearingProject>,
}

static HEARD: std::sync::Mutex<Vec<(bool, Option<String>)>> = std::sync::Mutex::new(Vec::new());

#[allow(
    clippy::unnecessary_wraps,
    reason = "the callback shape this fn is registered as"
)]
fn hear_developer(_: Owner<'_, HearingProject>, dev: Member<'_, CbDeveloper>) -> Result<()> {
    HEARD.lock().unwrap().push(match dev {
        Member::New(values) => (true, values.get(CbDeveloper::name)),
        Member::Stored(row) => (false, row.name.clone()),
    });
    Ok(())
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_before_add_called_before_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = HearingProject::new()
        .create()
        .on(&tx)
        .await
        .expect("create!");
    let alice = CbDeveloper::new().set(CbDeveloper::name, "alice");
    // `rec.developers_with_callbacks << alice`: `before_add` hears a record with no id yet.
    let alice = project
        .assoc(HearingProject::developers_with_callbacks)
        .create(alice)
        .on(&tx)
        .await
        .expect("<<");
    let heard = std::mem::take(&mut *HEARD.lock().unwrap());
    // `assert_equal alice, dev`: the record compared by its id, which it got after the callback; the callback
    // reads the name it was built with.
    check_held(
        "L139",
        &["assert_equal"],
        heard.len() == 1 && heard[0].1 == alice.name && alice.name.as_deref() == Some("alice"),
    );
    let new_dev = heard.first().map(|(new, _)| *new);
    check("L140", &new_dev);
    check("L141", &new_dev.unwrap_or(false));
    // the pushed record is stored now: it has an id (`assert_not_predicate alice, :new_record?`)
    check("L142", &(*alice.id.get() > 0));
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_remove_callback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let david = CbDeveloper::find(1).on(&tx).await.expect("david");
    let jamis = CbDeveloper::find(2).on(&tx).await.expect("jamis");
    let ar = CbProject::find(1).on(&tx).await.expect("active_record");
    check("L163", &take_cb_log());
    ar.assoc(CbProject::developers_with_callbacks)
        .delete(&david)
        .on(&tx)
        .await
        .expect("delete");
    let mut log = take_cb_log();
    check("L165", &log);
    ar.assoc(CbProject::developers_with_callbacks)
        .delete(&jamis)
        .on(&tx)
        .await
        .expect("delete");
    log.extend(take_cb_log());
    check("L168", &log);
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_does_not_fire_callbacks_on_clear() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_log();
    let ar = CbProject::find(1).on(&tx).await.expect("active_record");
    check("L174", &take_cb_log());
    if ar
        .related(CbProject::developers_with_callbacks)
        .count()
        .on(&tx)
        .await
        .expect("size")
        == 0
    {
        for id in [1, 2] {
            let developer = CbDeveloper::find(id).on(&tx).await.expect("developer");
            ar.assoc(CbProject::developers)
                .push(&developer)
                .on(&tx)
                .await
                .expect("<<");
        }
    }
    let ar = CbProject::find(1).on(&tx).await.expect("reload");
    check(
        "L179",
        &(ar.related(CbProject::developers_with_callbacks)
            .count()
            .on(&tx)
            .await
            .expect("size")
            == 2),
    );
    ar.assoc(CbProject::developers_with_callbacks)
        .clear()
        .on(&tx)
        .await
        .expect("clear");
    let left = ar
        .related(CbProject::developers_with_callbacks)
        .all()
        .on(&tx)
        .await;
    check("L182", &relation("Developer", &left));
    check("L183", &take_cb_log());
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_callbacks_for_save_on_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails runs both callbacks at `build` and none at `save`. A graph runs them when its save starts, so one log is
    // compared with both of Rails' logs, and when the callbacks run is not checked (D6256).
    let saved = Graph::create(CbProject::new().set(CbProject::name, "Callbacks"))
        .habtm(
            CbProject::developers_with_callbacks,
            CbDeveloper::new().set(CbDeveloper::name, "Jack"),
        )
        .save()
        .on(&tx)
        .await
        .expect("save");
    let log = take_cb_log();
    check("L191", &log);
    check("L192", &(*saved.id.get() > 0));
    check(
        "L193",
        &saved
            .related(CbProject::developers_with_callbacks)
            .count()
            .on(&tx)
            .await
            .expect("size"),
    );
    check("L194", &log);
}
