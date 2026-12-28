//! Unit DS (D217): the association rows of the default-scope, `create_with` and `extending`
//! families that wait on a framework limit (GAPS-PP.md, slugs in each stub).
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::sr::{SrDeveloper, SrShipDefault, SrShipDefaultFirst};
use loco_orm_conformance::ar::assoc::sx::SxMember;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__belongs_to_associations__test_default() {
    let cx = Cx::new(&["developers", "ships"]).await;
    let tx = cx.tx().await;
    let jamis = SrDeveloper::filter(SrDeveloper::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();

    let ship = SrShipDefault::new().create().on(&tx).await.unwrap();
    check(
        "L208",
        &ship
            .related(SrShipDefault::developer)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );

    let ship = SrShipDefault::new()
        .set(SrShipDefault::developer_id, jamis.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L211",
        &ship
            .related(SrShipDefault::developer)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );

    let ship = ship
        .change()
        .set(SrShipDefault::developer_id, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L214",
        &ship
            .related(SrShipDefault::developer)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_default_with_lambda() {
    let cx = Cx::new(&["developers", "ships"]).await;
    let tx = cx.tx().await;
    let jamis = SrDeveloper::filter(SrDeveloper::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();

    let ship = SrShipDefaultFirst::new().create().on(&tx).await.unwrap();
    check(
        "L229",
        &ship
            .related(SrShipDefaultFirst::developer)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );

    let ship = SrShipDefaultFirst::new()
        .set(SrShipDefaultFirst::developer_id, jamis.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L232",
        &ship
            .related(SrShipDefaultFirst::developer)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_join_model_ignores_default_includes()
{
    let cx = Cx::new(&["authors", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = ScAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let comments = david
        .related(ScAuthor::comments_on_posts_with_default_include)
        .order(DefaultIncludeComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L677", &comments);
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer =
        EagerDeveloperWithDefaultScope::filter(EagerDeveloperWithDefaultScope::name.eq("David"))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L929/0:assert_equal", &Relation("Project", projects));
    check("L929/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_class_method() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithClassMethodDefaultScope::filter(
        EagerDeveloperWithClassMethodDefaultScope::name.eq("David"),
    )
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L937/0:assert_equal", &Relation("Project", projects));
    check("L937/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_class_method_using_find_method() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithClassMethodDefaultScope::query()
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L946/0:assert_equal", &Relation("Project", projects));
    check("L946/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_class_method_using_find_by_method() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithClassMethodDefaultScope::query()
        .find_by(EagerDeveloperWithClassMethodDefaultScope::name.eq("David"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L954/0:assert_equal", &Relation("Project", projects));
    check("L954/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_lambda() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithLambdaDefaultScope::filter(
        EagerDeveloperWithLambdaDefaultScope::name.eq("David"),
    )
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L962/0:assert_equal", &Relation("Project", projects));
    check("L962/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_block() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithBlockDefaultScope::filter(
        EagerDeveloperWithBlockDefaultScope::name.eq("David"),
    )
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L972/0:assert_equal", &Relation("Project", projects));
    check("L972/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_default_scope_as_callable() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developer = EagerDeveloperWithCallableDefaultScope::filter(
        EagerDeveloperWithCallableDefaultScope::name.eq("David"),
    )
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap();
    let (projects, sql) = capture(async { developer.projects().to_vec() }).await;
    check("L980/0:assert_equal", &Relation("Project", projects));
    check("L980/3:assert_equal", &sql.statements.len());
}

/// `Member`, `Membership` and `Club` with a default scope of `Club` that joins `categories`.
macro_rules! joining_club {
    ($name:ident, $join:literal) => {
        mod $name {
            use loco_orm_conformance::ar::assoc::n1::Category;
            use loco_orm_conformance::prelude::*;

            fn default_scope(q: Query<Club>) -> Query<Club> {
                q.joins_sql($join)
            }

            #[model(table_name = "clubs", default_scope = default_scope)]
            #[belongs_to(category: Category, foreign_key = category_id)]
            pub struct Club {
                pub id: Id<Club>,
                pub category_id: Option<Id<Category>>,
            }

            #[model(table_name = "memberships")]
            #[belongs_to(club: Club)]
            pub struct Membership {
                pub id: Id<Membership>,
                pub club_id: Option<Id<Club>>,
                pub member_id: Option<Id<Member>>,
                #[column(name = "type")]
                pub type_: Option<i32>,
            }

            #[model(table_name = "members")]
            #[has_one(current_membership: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::type_.eq(1)))]
            #[has_one(club: Club, through = current_membership, source = club)]
            #[has_one(club_category: Category, through = club, source = category)]
            pub struct Member {
                pub id: Id<Member>,
            }
        }
    };
}
joining_club!(
    joined,
    "INNER JOIN categories categories_clubs ON categories_clubs.id = clubs.category_id"
);
joining_club!(
    outer,
    "LEFT OUTER JOIN categories categories_clubs ON categories_clubs.id = clubs.category_id"
);

#[tokio::test]
async fn associations__nested_through_associations__test_joins_and_includes_from_through_models_not_included_in_association(
) {
    // Rails loops `[:includes, :preload, :joins, :eager_load]`, replacing `Club.default_scopes`
    // each time. `includes`/`preload` are `default_load = [category]` (D246). A default scope cannot
    // widen the query's tables (D451), so the join of the `joins`/`eager_load` passes is SQL text.
    let cx = Cx::new(&["categories", "clubs", "members", "memberships"]).await;
    let tx = cx.tx().await;
    let groucho = SxMember::find(1).on(&tx).await.unwrap();
    check(
        "L404",
        &groucho
            .related(SxMember::club_category)
            .first()
            .on(&tx)
            .await,
    );
    check(
        "L404#1",
        &groucho
            .related(SxMember::club_category)
            .first()
            .on(&tx)
            .await,
    );
    let groucho = joined::Member::find(1).on(&tx).await.unwrap();
    check(
        "L404#2",
        &groucho
            .related(joined::Member::club_category)
            .first()
            .on(&tx)
            .await,
    );
    let groucho = outer::Member::find(1).on(&tx).await.unwrap();
    check(
        "L404#3",
        &groucho
            .related(outer::Member::club_category)
            .first()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_custom_select_on_join_model_default_scope(
) {
    let cx = Cx::new(&["members", "clubs", "memberships"]).await;
    let tx = cx.tx().await;
    // `members(:groucho).selected_club`: the join model's default scope narrows its select
    // list; the join reads `clubs.*` and the scope's condition only.
    let groucho = MgMember::find(1).on(&tx).await.unwrap();
    let club = groucho
        .related(MgMember::selected_club)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L421", &club);
}

#[tokio::test]
async fn associations__inner_join_association__test_the_default_scope_of_the_target_is_applied_when_joining_associations(
) {
    let cx = Cx::new(&["authors", "categorizations"]).await;
    let tx = cx.tx().await;
    let author = ScAuthor::new()
        .set(ScAuthor::name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ScCategorization::new()
        .set(ScCategorization::author_id, Some(author.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    ScCategorization::new()
        .set(ScCategorization::author_id, Some(author.id))
        .set(ScCategorization::special, Some(true))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let joined = ScAuthor::filter(ScAuthor::id.eq(author.id))
        .joins(ScAuthor::special_categorizations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L199", &Relation("Author", joined));
}

#[tokio::test]
async fn associations__inner_join_association__test_the_default_scope_of_the_target_is_correctly_aliased_when_joining_associations(
) {
    let cx = Cx::new(&["authors", "categorizations", "categories"]).await;
    let tx = cx.tx().await;
    let author = ScAuthor::new()
        .set(ScAuthor::name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(ScAuthor::categories)
        .create(ScCategory::new().set(ScCategory::name, "Not Special"))
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(ScAuthor::special_categories)
        .create(ScCategory::new().set(ScCategory::name, "Special"))
        .on(&tx)
        .await
        .unwrap();
    let categories = author
        .related(ScAuthor::categories)
        .includes(ScCategory::special_categorizations)
        .references(ScCategory::special_categorizations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L208", &categories.len());
}

#[tokio::test]
async fn associations__inner_join_association__test_the_correct_records_are_loaded_when_including_an_aliased_association(
) {
    let cx = Cx::new(&["authors", "categorizations", "categories"]).await;
    let tx = cx.tx().await;
    let author = ScAuthor::new()
        .set(ScAuthor::name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(ScAuthor::categories)
        .create(ScCategory::new().set(ScCategory::name, "Not Special"))
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(ScAuthor::special_categories)
        .create(ScCategory::new().set(ScCategory::name, "Special"))
        .on(&tx)
        .await
        .unwrap();
    let categories = author
        .related(ScAuthor::categories)
        .eager_load(ScCategory::special_categorizations)
        .order(ScCategory::name.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L217", &categories[0].special_categorizations().len());
    check("L218", &categories[1].special_categorizations().len());
}

#[tokio::test]
async fn associations__left_outer_join_association__test_the_default_scope_of_the_target_is_applied_when_joining_associations(
) {
    let cx = Cx::new(&["authors", "categorizations"]).await;
    let tx = cx.tx().await;
    let author = ScAuthor::new()
        .set(ScAuthor::name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ScCategorization::new()
        .set(ScCategorization::author_id, Some(author.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    ScCategorization::new()
        .set(ScCategorization::author_id, Some(author.id))
        .set(ScCategorization::special, Some(true))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let joined = ScAuthor::filter(ScAuthor::id.eq(author.id))
        .left_joins(ScAuthor::special_categorizations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L124", &Relation("Author", joined));
}

// ---- ported rows ---------------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::mg::MgMember;
use loco_orm_conformance::ar::assoc::q3::Relation;
use loco_orm_conformance::ar::assoc::t4::LazyReader;
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::ar::ds::{DsAuthor, DsLazyPost, FirstComment, FirstPost};
use loco_orm_conformance::ar::sc::{
    DefaultIncludeComment, EagerDeveloperWithBlockDefaultScope,
    EagerDeveloperWithCallableDefaultScope, EagerDeveloperWithClassMethodDefaultScope,
    EagerDeveloperWithDefaultScope, EagerDeveloperWithLambdaDefaultScope, ScAuthor,
    ScCategorization, ScCategory,
};

const FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "people",
    "readers",
];

#[tokio::test]
async fn associations__eager__test_preload_has_many_with_association_condition_and_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = DsLazyPost::new()
        .set(DsLazyPost::title, "Beaches")
        .set(DsLazyPost::body, "I like beaches!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Reader.create! person: david, post: post`: a reader that is not a skimmer.
    LazyReader::new()
        .set(LazyReader::post_id, post.id.into_inner())
        .set(LazyReader::person_id, 2)
        .set(LazyReader::skimmer, false)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `LazyReader.create! person: susan, post: post`: a skimmer.
    LazyReader::new()
        .set(LazyReader::post_id, post.id.into_inner())
        .set(LazyReader::person_id, 3)
        .set(LazyReader::skimmer, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let lazy = post
        .related(DsLazyPost::lazy_readers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1214", &lazy.len());
    let both = post
        .related(DsLazyPost::lazy_readers_skimmers_or_not)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1215", &both.len());
    let loaded = DsLazyPost::filter(DsLazyPost::id.eq(post.id))
        .includes(DsLazyPost::lazy_readers_skimmers_or_not)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1218", &loaded.lazy_readers_skimmers_or_not().len());
}

#[tokio::test]
async fn associations__has_one_through_associations__test_has_one_through_with_default_scope_on_join_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `authors(:david).comment_on_first_post`: through `FirstPost`, whose default scope is
    // `where(id: 1)`.
    let david = DsAuthor::filter(DsAuthor::name.eq("David"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = david
        .related(DsAuthor::comment_on_first_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L368", &comment);
}

#[tokio::test]
async fn associations__eager__test_circular_preload_does_not_modify_unscoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `FirstPost.preload(comments: :first_post).find(1)`: the nested read of the default-scoped
    // post leaves `FirstPost.unscoped` alone.
    // The oracle records no assertion for the preload itself (only the `unscoped` read after it),
    // so the rows it loads have no key to be checked under.
    FirstPost::query()
        .includes(FirstPost::comments.includes(FirstComment::first_post))
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("preload failed: {e}"));
    let after = FirstPost::unscoped()
        .filter(FirstPost::id.eq(Id::new(2)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1404", &after);
}

#[tokio::test]
async fn associations__eager__test_scoping_with_a_circular_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.preload(post: :comments).scoping { Comment.find(1) }`: the scope is a value; the
    // read through it is the comment itself.
    let scope = Comment::query()
        .includes(Comment::post.includes(Post::comments))
        .scoping();
    let found = scope
        .all()
        .filter(Comment::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1398", &found.as_deref());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_scope_can_unscope() {
    use loco_orm_conformance::ar::assoc::d1::CalledDavid;
    use loco_orm_conformance::ar::ds::DsProject;
    let cx = Cx::new(&["projects", "developers", "developers_projects"]).await;
    let tx = cx.tx().await;
    let project = DsProject::new().create().on(&tx).await.unwrap();
    // `LazyBlockDeveloperCalledDavid.new(name: "Not David")`: the row's own name wins over the
    // default scope's.
    let developer = CalledDavid::new()
        .set(CalledDavid::name, "Not David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(DsProject::developers)
        .push(&developer)
        .on(&tx)
        .await
        .unwrap();
    let loaded = DsProject::filter(DsProject::id.eq(project.id))
        .includes(DsProject::developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L951", &loaded.developers().len());
}

#[tokio::test]
async fn associations__extension__test_association_with_default_scope() {
    use loco_orm_conformance::ar::assoc::hb::{ExtPost, OopsExtension};
    use loco_orm_conformance::fixtures::posts as post_fx;
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let welcome = ExtPost::find(post_fx::WELCOME).on(&tx).await.unwrap();
    // `assert_raises(OopsError) { posts(:welcome).comments.destroy_all }`
    let outcome = welcome
        .assoc(ExtPost::comments)
        .extending()
        .destroy_all(&tx)
        .await;
    check_err("L84", &outcome);
}
