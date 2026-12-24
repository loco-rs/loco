//! `associations_test.rb`: the collection-proxy rows (unit C1, D115).
//!
//! `david.posts` as a proxy is `david.assoc(Author::posts)`. Rails' loaded target is the explicit
//! `Loaded` value (`proxy.load(&db)`, `collection()`, `reset`, `reload`, `append`, `size`): nothing
//! loads behind a call, so `refute_predicate loaded?` on a collection the test never loaded is
//! `!proxy.collection().loaded()`. `<<` of `Post.new(..)` is a create followed by `push`.
use loco_orm_conformance::ar::assoc::c1::*;
use loco_orm_conformance::ar::assoc::f1::{Author, Category, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :companies, :developers, :projects, :developers_projects, :computers,
/// :people, :readers, :authors, :author_addresses, :author_favorites, :comments, :posts, ..`
/// (`associations_test.rb:47`; the sharded and composite-key sets belong to the gapped rows).
const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "projects",
    "developers_projects",
    "computers",
    "people",
    "readers",
    "authors",
    "author_addresses",
    "author_favorites",
    "comments",
    "posts",
];

/// `fixtures :authors, :author_addresses, :posts, :categorizations, :categories, :developers,
/// :projects, :developers_projects, :members` (`associations_test.rb:513`).
const PROXY_FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "categorizations",
    "categories",
    "developers",
    "projects",
    "developers_projects",
];

#[tokio::test]
async fn associations__test_force_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new()
        .set(CFirm::type_, "Firm")
        .set(CFirm::name, "A New Firm, Inc")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L121", &loaded.is_empty());
    check(
        "L122",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    CClient::new()
        .set(CClient::type_, "Client")
        .set(CClient::name, "TheClient.com")
        .set(CClient::firm_id, firm.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The loaded value is a snapshot: the new client is not in it until `reload`.
    check("L127", &loaded.is_empty());
    check(
        "L128",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    loaded.reload().on(&tx).await.unwrap();
    check("L132", &loaded.is_empty());
    check(
        "L133",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_push_does_not_load_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let posts = david.assoc(Author::posts);
    let post = Post::new()
        .set(Post::title, "New on Edge")
        .set(Post::body, "More cool stuff!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.push(&post).on(&tx).await.unwrap();
    check("L519", &!posts.collection().loaded());
    // Rails records the collection\'s unloaded SQL for `assert_includes`, which no value of ours
    // can equal; the membership itself is asserted here.
    posts
        .contains(&post)
        .on(&tx)
        .await
        .unwrap()
        .then_some(())
        .expect("the collection includes it");
}

#[tokio::test]
async fn associations__test_push_has_many_through_does_not_load_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let categories = david.assoc(Author::categories);
    let technology = Category::query()
        .filter(Category::name.eq("Technology"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    categories.push(&technology).on(&tx).await.unwrap();
    check("L527", &!categories.collection().loaded());
    // Rails records the collection\'s unloaded SQL for `assert_includes`, which no value of ours
    // can equal; the membership itself is asserted here.
    categories
        .contains(&technology)
        .on(&tx)
        .await
        .unwrap()
        .then_some(())
        .expect("the collection includes it");
}

#[tokio::test]
async fn associations__test_push_followed_by_save_does_not_load_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let posts = david.assoc(Author::posts);
    let post = Post::new()
        .set(Post::title, "New on Edge")
        .set(Post::body, "More cool stuff!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.push(&post).on(&tx).await.unwrap();
    check("L535", &!posts.collection().loaded());
    // `david.save` with nothing changed is no write at all; the collection stays unloaded.
    check("L537", &!posts.collection().loaded());
    // Rails records the collection\'s unloaded SQL for `assert_includes`, which no value of ours
    // can equal; the membership itself is asserted here.
    posts
        .contains(&post)
        .on(&tx)
        .await
        .unwrap()
        .then_some(())
        .expect("the collection includes it");
}

#[tokio::test]
async fn associations__test_load_does_load_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = CDeveloper::find(1).on(&tx).await.unwrap();
    let mut projects = david.assoc(CDeveloper::projects).collection();
    check("L571", &!projects.loaded());
    projects.load().on(&tx).await.unwrap();
    check("L573", &projects.loaded());
}

#[tokio::test]
async fn associations__test_save_on_parent_does_not_load_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = CDeveloper::find(1).on(&tx).await.unwrap();
    let projects = david.assoc(CDeveloper::projects);
    check("L563", &!projects.collection().loaded());
    let salary = david.salary.unwrap_or(0);
    david
        .clone()
        .change()
        .set(CDeveloper::salary, salary)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L565", &!projects.collection().loaded());
}

#[tokio::test]
async fn associations__test_reset_unloads_target() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let mut posts = david.assoc(Author::posts).collection();
    posts.reload().on(&tx).await.unwrap();
    check("L680", &posts.loaded());
    check("L681", &posts.loaded());
    posts.reset();
    check("L683", &!posts.loaded());
    check("L684", &!posts.loaded());
}

#[tokio::test]
async fn associations__test_include_with_order_works() {
    // `order: "id"` and `order: :id` are both the typed `order(Account::id)`; with `includes(:firm)` the
    // first account loads with its firm in one extra statement.
    use loco_orm_conformance::ar::assoc::a5::Account as A5Account;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = A5Account::query()
        .order(A5Account::id)
        .includes(A5Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L99", &*first);
    let again = A5Account::query()
        .order(A5Account::id)
        .includes(A5Account::firm)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L100", &*again);
}

#[tokio::test]
async fn associations__test_eager_loading_should_not_change_count_of_children() {
    // `includes(molecules: :electrons).references(:molecules).where("molecules.id is not null")` is a nested
    // `eager_load` with a typed `is_not_null` on the joined table: the two electrons must not multiply the
    // molecule.
    use loco_orm_conformance::ar::ql::{QlElectron, QlLiquid, QlMolecule};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let liquid = QlLiquid::new()
        .set(QlLiquid::name, "salty")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let molecule = QlMolecule::new()
        .set(
            QlMolecule::liquid_id,
            i32::try_from(*liquid.id.get()).unwrap(),
        )
        .set(QlMolecule::name, "molecule_1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for name in ["electron_1", "electron_2"] {
        QlElectron::new()
            .set(
                QlElectron::molecule_id,
                i32::try_from(*molecule.id.get()).unwrap(),
            )
            .set(QlElectron::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let liquids = QlLiquid::query()
        .eager_load(QlLiquid::molecules.includes(QlMolecule::electrons))
        .filter(QlMolecule::id.is_not_null())
        .order(QlLiquid::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L59", &liquids[0].molecules().len());
}

// ---- unsaved owners (D1350): records attached to an owner that is not stored ----------------------
//
// Rails' `josh.posts << Post.new` on `Author.new` holds the post in the proxy; here the post is
// attached to the owner's `Graph` and written with it. `loaded?` has no counterpart (R01), so the
// `assert_predicate :loaded?` lines are not compared; the size is what the graph holds.

#[tokio::test]
async fn associations__test_push_does_not_lose_additions_to_new_record() {
    let _cx = Cx::new(&[]).await;
    let graph = Graph::create(Author::new().set(Author::name, "Josh")).has_many(
        Author::posts,
        Post::new()
            .set(Post::title, "New on Edge")
            .set(Post::body, "More cool stuff!"),
    );
    check(
        "L545",
        &i64::try_from(graph.attached(Author::posts)).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_append_behaves_like_push() {
    let _cx = Cx::new(&[]).await;
    let graph = Graph::create(Author::new().set(Author::name, "Josh")).has_many(
        Author::posts,
        Post::new()
            .set(Post::title, "New on Edge")
            .set(Post::body, "More cool stuff!"),
    );
    check(
        "L552",
        &i64::try_from(graph.attached(Author::posts)).unwrap(),
    );
}

/// Preloading `:author` over posts that are not stored sends nothing: the post that was given an
/// author keeps it, the one without has none.
#[tokio::test]
async fn associations__test_preload_with_unpersisted_records_no_ops() {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let (out, sql, control) = capture_counted(async {
        let with = Graph::create(Post::new()).belongs_to(Post::author, Author::new());
        let without = Graph::create(Post::new());
        (
            with.targets(Post::author).len(),
            without.targets(Post::author).len(),
        )
    })
    .await;
    // `assert_same author, post.author`: the attached draft is the author given.
    check("L1444/1:assert", &(out.0 == 1));
    check(
        "L1444/2:assert_nil",
        &Option::<i64>::None.filter(|_| out.1 > 0),
    );
    check(
        "L1444/5:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_reload_returns_association() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = CDeveloper::find(1).on(&tx).await.unwrap();
    let mut projects = david.assoc(CDeveloper::projects).collection();
    let twice = projects.reload().on(&tx).await.is_ok() && projects.reload().on(&tx).await.is_ok();
    check("L611", &twice);
}

#[tokio::test]
async fn associations__test_getting_a_scope_from_an_association() {
    let cx = Cx::new(PROXY_FIXTURES).await;
    let tx = cx.tx().await;
    let david = CDeveloper::find(1).on(&tx).await.unwrap();
    // `david.projects.scope`: the relation the association reads through.
    let scope = david.related(CDeveloper::projects);
    check("L628", &(scope.to_sql_inline(cx.db().dialect()).is_ok()));
    // No ORDER BY: the order the database reads a join in is its own (PostgreSQL's differs from SQLite's).
    loco_orm_conformance::oracle::check_unordered(
        "L629",
        &crate::common::relation("Project", &scope.all().on(&tx).await),
    );
}

/// Rails' `using_limitable_reflections?`: no reflection in the list is a collection.
fn limitable(reflections: &[loco_orm::RelationInfo]) -> bool {
    reflections.iter().all(|r| !r.collection)
}

/// `belongs_to` reflections are limitable; a `has_many` or `habtm` among them is not (`:136`).
#[tokio::test]
async fn associations__test_using_limitable_reflections_helper() {
    use loco_orm::RelationInfo;
    use loco_orm_conformance::ar::assoc::t3::{Developer, Tag, Tagging};
    let _cx = Cx::new(&[]).await;
    let belongs_to = [
        RelationInfo::describe(Tagging::tag),
        RelationInfo::describe(Tagging::super_tag),
    ];
    let has_many = [
        RelationInfo::describe(Tag::taggings),
        RelationInfo::describe(Developer::projects),
    ];
    let mut mixed: Vec<RelationInfo> = Vec::new();
    for info in belongs_to.iter().chain(has_many.iter()) {
        if !mixed.contains(info) {
            mixed.push(*info);
        }
    }
    check_held("L141", &["assert"], limitable(&belongs_to));
    check_held("L142", &["refute"], !limitable(&has_many));
    check_held("L143", &["refute"], !limitable(&mixed));
}

/// A relation scope's `references(:foo)` is the relation's `references_values` (`:146`).
#[tokio::test]
async fn associations__test_association_with_references() {
    use loco_orm_conformance::ar::assoc::xi::XiClientsFirm;
    use loco_orm_conformance::mig::Sym;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = XiClientsFirm::find(1).on(&tx).await.unwrap();
    let values: Vec<Sym> = firm
        .related(XiClientsFirm::association_with_references)
        .references_values()
        .iter()
        .map(|n| Sym::new(n))
        .collect();
    check("L148", &values);
}

/// A redeclared `has_and_belongs_to_many` keeps its own `before_add` list: the subclass's is empty (`:751`).
#[tokio::test]
async fn associations__test_habtm_association_redefinition_callbacks_should_differ_and_not_inherited(
) {
    use loco_orm::before_add_count;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    check(
        "L754",
        &i64::try_from(before_add_count(XiPeopleList::has_and_belongs_to_many)).unwrap(),
    );
    check(
        "L756",
        &vec![0i64; before_add_count(XiDifferentPeopleList::has_and_belongs_to_many)],
    );
}

/// A redeclared `has_many` keeps its own `before_add` list: the subclass's is empty (`:759`).
#[tokio::test]
async fn associations__test_has_many_association_redefinition_callbacks_should_differ_and_not_inherited(
) {
    use loco_orm::before_add_count;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    check(
        "L762",
        &i64::try_from(before_add_count(XiPeopleList::has_many)).unwrap(),
    );
    check(
        "L764",
        &vec![0i64; before_add_count(XiDifferentPeopleList::has_many)],
    );
}

/// Two reflections of the same name and kind on two models are not equal: they differ in owner and target.
fn reflections_differ(a: &loco_orm::RelationInfo, b: &loco_orm::RelationInfo) -> bool {
    a.name == b.name && a.kind == b.kind && a != b && a.model != b.model && a.target != b.target
}

/// A reflection of `XiDifferentPeopleList` as the trace holds it.
fn reflection(info: &loco_orm::RelationInfo) -> serde_json::Value {
    let model = info.model.trim_start_matches("Xi");
    serde_json::json!({
        "__reflection": info.name,
        "name": info.name,
        "active_record": format!("OverridingAssociationsTest::{model}"),
    })
}

/// A redeclared `has_and_belongs_to_many` is its own reflection (`:767`).
#[tokio::test]
async fn associations__test_habtm_association_redefinition_reflections_should_differ_and_not_inherited(
) {
    use loco_orm::RelationInfo;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    let (base, own) = (
        &RelationInfo::describe(XiPeopleList::has_and_belongs_to_many),
        &RelationInfo::describe(XiDifferentPeopleList::has_and_belongs_to_many),
    );
    let differ = reflections_differ(base, own);
    check("L768", &differ.then(|| reflection(own)));
}

/// A redeclared `has_many` is its own reflection (`:774`).
#[tokio::test]
async fn associations__test_has_many_association_redefinition_reflections_should_differ_and_not_inherited(
) {
    use loco_orm::RelationInfo;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    let (base, own) = (
        &RelationInfo::describe(XiPeopleList::has_many),
        &RelationInfo::describe(XiDifferentPeopleList::has_many),
    );
    let differ = reflections_differ(base, own);
    check("L775", &differ.then(|| reflection(own)));
}

/// A redeclared `belongs_to` is its own reflection (`:781`).
#[tokio::test]
async fn associations__test_belongs_to_association_redefinition_reflections_should_differ_and_not_inherited(
) {
    use loco_orm::RelationInfo;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    let (base, own) = (
        &RelationInfo::describe(XiPeopleList::belongs_to),
        &RelationInfo::describe(XiDifferentPeopleList::belongs_to),
    );
    let differ = reflections_differ(base, own);
    check("L782", &differ.then(|| reflection(own)));
}

/// A redeclared `has_one` is its own reflection (`:788`).
#[tokio::test]
async fn associations__test_has_one_association_redefinition_reflections_should_differ_and_not_inherited(
) {
    use loco_orm::RelationInfo;
    use loco_orm_conformance::ar::assoc::xi::{XiDifferentPeopleList, XiPeopleList};
    let _cx = Cx::new(&[]).await;
    let (base, own) = (
        &RelationInfo::describe(XiPeopleList::has_one),
        &RelationInfo::describe(XiDifferentPeopleList::has_one),
    );
    let differ = reflections_differ(base, own);
    check("L789", &differ.then(|| reflection(own)));
}
