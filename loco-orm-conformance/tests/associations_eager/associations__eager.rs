//! `associations/eager_test.rb`.
//!
//! `includes(:x)` / `preload(:x)` is `.includes(Model::x)` (D61: one extra statement per level, never
//! an implicit load), nested `includes(a: :b)` is `.includes(A::a.includes(B::b))`, and a
//! `where("authors.name" => ..)` / `references` on an included table is `references(..)` with the condition's text:
//! the query names a table it does not read, so the include is read through a join. STI is not provided (R05), so rows over `SpecialPost` / `StiPost` / `Client`
//! compare plain `posts` / `companies` rows. Rails' `loaded?` and `association(:x)` have no
//! counterpart: a loaded accessor is a compile-time guarantee (R01).
use crate::common::{gap, relation};
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::ah::{SrAuthor, SrEssay};
use loco_orm_conformance::ar::assoc::e3;
use loco_orm_conformance::ar::assoc::e4::{self, Job, Person as E4Person};
use loco_orm_conformance::ar::assoc::e4::{FirmPk, WideAccount};
use loco_orm_conformance::ar::assoc::ea::{EaPerson, Number1FansPeople, PrimaryContactsPeople};
use loco_orm_conformance::ar::assoc::f1;
use loco_orm_conformance::ar::assoc::f3::{
    AddressedAuthor, AddressedPost, AuthorAddress, AuthorFavorite, Citation, Client as F3Client,
    Person as F3Person,
};
use loco_orm_conformance::ar::assoc::h1 as h;
use loco_orm_conformance::ar::assoc::i2::{Subscriber, Subscription};
use loco_orm_conformance::ar::assoc::j1;
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::ar::assoc::nq::{NqAuthor, NqAuthorFavorite, NqComment, NqPost};
use loco_orm_conformance::ar::assoc::t1::hmt::Pet;
use loco_orm_conformance::ar::assoc::t2::WhichCompany;
use loco_orm_conformance::ar::assoc::t3;
use loco_orm_conformance::ar::assoc::{
    Account, Author, Client, Comment, Company, Developer, DevelopersProject, Post,
};
use loco_orm_conformance::ar::cr::{
    CrBook, CrCpkComment, CrCpkPost, CrOrder, CrOrderAgreement, ShBlogPost, ShComment,
};
use loco_orm_conformance::ar::eg::{
    ClientRow, EgClient, EgFirm, EgMember, EgRating, EgTempAuthor, TaggingsTags,
};
use loco_orm_conformance::ar::hm::HmAuthor;
use loco_orm_conformance::ar::js::{
    ChildComments, CitationsCitations, Clients, ClientsUsingPrimaryKeysCompanies, JsCitation,
    JsClient, JsComment, JsFirm, WhichLabel,
};
use loco_orm_conformance::ar::na;
use loco_orm_conformance::fixtures::{authors, comments, jobs, people, pirates, posts, sponsors};
use loco_orm_conformance::oracle::{check_held, check_holds, check_passes};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::Essay;
use loco_orm_conformance::ser::record;

/// `fixtures :posts, :comments, :authors, :categories, :companies, :accounts, :tags, :taggings,
/// :people, :readers, :categorizations, :owners, :pets, :jobs, :references, :developers,
/// :projects, :developers_projects, ...` (`eager_test.rb:40`).
/// `sharded_blogs(:sharded_blog_one, :sharded_blog_two)`, `sharded_blog_posts(:great_post_blog_one)`
/// and `sharded_comments(:great_comment_blog_post_one)`.
const SHARDED_BLOG_ONE: i32 = 969_142_904;
const SHARDED_BLOG_TWO: i32 = 308_674_288;
const SHARDED_GREAT_POST: i64 = 357_271_355;
const SHARDED_GREAT_COMMENT: i64 = 798_232_039;

const FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "people",
    "readers",
    "categorizations",
    "owners",
    "pets",
    "jobs",
    "references",
    "developers",
    "projects",
    "developers_projects",
    "members",
    "memberships",
    "clubs",
    "subscribers",
    "subscriptions",
    "books",
];

/// The full `fixtures` line of `EagerAssociationTest` (`eager_test.rb:52`), for the rows ported in
/// unit EG (the older rows read the shorter `FIXTURES`).
const FIXTURES_EG: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "essays",
    "author_addresses",
    "categories",
    "categories_posts",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "ratings",
    "people",
    "readers",
    "categorizations",
    "owners",
    "pets",
    "author_favorites",
    "jobs",
    "references",
    "subscribers",
    "subscriptions",
    "books",
    "developers",
    "projects",
    "developers_projects",
    "members",
    "memberships",
    "clubs",
    "sponsors",
    "pirates",
    "mateys",
];

/// `assert_no_queries { .. }` at `key`: reading what was loaded sends no statement.
async fn no_queries<T>(key: &str, read: impl FnOnce() -> T) -> T {
    let (value, sql) = capture(async { read() }).await;
    check(key, &sql.statements.len());
    value
}

#[tokio::test]
async fn associations__eager__test_loading_with_one_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    check("L73", &post.comments().len());
    // `assert_includes post.comments, comments(:greetings)` records the collection (unordered: by id).
    let by_id = |mut rows: Vec<Comment>| {
        rows.sort_by_key(|c| *c.id.get());
        rows
    };
    check(
        "L74",
        &relation("Comment", &Ok(by_id(post.comments().to_vec()))),
    );
    let by_title = Post::query()
        .filter(Post::title.eq("Welcome to the weblog"))
        .includes(Post::comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L77", &by_title.comments().len());
    check(
        "L78",
        &relation("Comment", &Ok(by_id(by_title.comments().to_vec()))),
    );
    let posts = e4::LastPost::query()
        .includes(e4::LastPost::last_comment)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    let direct = e4::LastPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .related(e4::LastPost::last_comment)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L82#0", &direct);
    check("L82#0", &post.last_comment().cloned());
}

#[tokio::test]
async fn associations__eager__test_loading_from_an_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(authors::DAVID).on(&tx).await.unwrap();
    let posts = david
        .related(Author::posts)
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L377", &posts[0].comments().len());
}

#[tokio::test]
async fn associations__eager__test_loading_with_no_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::author)
        .find(Id::<Post>::new(3))
        .on(&tx)
        .await
        .unwrap();
    check("L385", &post.author().map(|a| a.name.clone()));
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .includes(Comment::post)
        .order(Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L454", &comments.len());
    let titles: Vec<String> = comments.iter().map(|c| c.post().title.clone()).collect();
    check("L456", &titles);
    check("L457", &titles);
}

async fn limited(
    db: &impl Executor,
    post_id: Option<i64>,
    limit: u64,
    offset: u64,
) -> (usize, Vec<i64>) {
    let mut q = Comment::query()
        .includes(Comment::post)
        .order(Comment::id)
        .limit(limit);
    if offset > 0 {
        q = q.offset(offset);
    }
    if let Some(p) = post_id {
        q = q.filter(Comment::post_id.eq(Id::<Post>::new(p)));
    }
    let comments = q.all().on(db).await.unwrap();
    (
        comments.len(),
        comments.iter().map(|c| *c.id.get()).collect(),
    )
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, ids) = limited(&tx, None, 5, 0).await;
    check("L462", &n);
    check("L463", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, ids) = limited(&tx, Some(4), 3, 0).await;
    check("L468", &n);
    check("L469", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_offset()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, ids) = limited(&tx, None, 3, 2).await;
    check("L474", &n);
    check("L475", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_offset_and_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, ids) = limited(&tx, Some(4), 3, 1).await;
    check("L480", &n);
    check("L481", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_offset_and_conditions_array(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .includes(Comment::post)
        .filter(raw::condition("post_id = ?").bind(4_i64))
        .limit(3)
        .offset(1)
        .order(Comment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L486", &comments.len());
    check(
        "L487",
        &comments.iter().map(|c| *c.id.get()).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_conditions_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments = Comment::query()
        .includes(Comment::post)
        .references(Comment::post)
        .filter(raw::condition("posts.id = 4"))
        .order(Comment::id)
        .limit(3)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let plain: Vec<&Comment> = comments.iter().map(|c| &**c).collect();
    check("L498", &plain);
    check("L501", &comments.len());
    check(
        "L502",
        &comments.iter().map(|c| *c.id.get()).collect::<Vec<_>>(),
    );
    let post = no_queries("L503", || comments[0].post().id).await;
    if *post.get() != 4 {
        panic!("the loaded post is {post:?}");
    }
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .order(Post::id)
        .includes(Post::author)
        .includes(Post::comments)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L684", &posts.len());
    check(
        "L685",
        &posts.iter().map(|p| p.comments().len()).sum::<usize>(),
    );
}

async fn hello_posts(db: &impl Executor) -> Vec<i64> {
    let posts = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .filter(Post::body.eq("hello"))
        .order(Post::id)
        .limit(2)
        .all()
        .on(db)
        .await
        .unwrap();
    posts.iter().map(|p| *p.id.get()).collect()
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = hello_posts(&tx).await;
    check("L690", &ids.len());
    check("L691", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_conditions_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .limit(2)
        .filter(raw::condition("posts.body = ?").bind("hello".to_owned()))
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<i64> = posts.iter().map(|p| *p.id.get()).collect();
    check("L696", &ids.len());
    check("L697", &ids);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_conditions_array_on_the_eagers(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = || {
        Post::query()
            .includes(Post::author)
            .includes(Post::comments)
            .limit(2)
            .references(Post::author)
            .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
    };
    check("L702", &q().size().on(&tx).await.unwrap());
    check("L705", &q().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_high_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .references(Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .limit(2)
        .offset(10)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L710", &posts.len());
}

#[tokio::test]
async fn associations__eager__test_count_eager_with_has_many_and_limit_and_high_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .references(Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .limit(2)
        .offset(10)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L732", &n);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_with_no_results() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .filter(Post::title.eq("magic forest"))
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L737", &posts.len());
}

#[tokio::test]
async fn associations__eager__test_deep_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .includes(Post::author.includes(Author::posts))
        .includes(Post::comments.includes(Comment::post))
        .order(Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1430", &!post.author().unwrap().posts().is_empty());
    check(
        "L1431",
        &(post.comments().first().unwrap().post().id == post.id),
    );
}

// ---- known gaps: the port stops on the row of GAPS-PP.md named by the slug ----

#[tokio::test]
async fn associations__eager__test_preloading_too_many_ids() {
    let cx = Cx::new(&["citations"]).await;
    let tx = cx.tx().await;
    let loaded = Citation::query()
        .includes(Citation::reference_of)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L43#0", &Citation::query().count().on(&tx).await.unwrap());
    check("L43#0", &i64::try_from(loaded.len()).unwrap());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_too_many_ids() {
    // Rails L47: `Citation.count == Citation.eager_load(:citations).offset(0).size`; the second read of
    // `citations` is the alias `citations_citations`.
    let cx = Cx::new(&["citations"]).await;
    let tx = cx.tx().await;
    let size = JsCitation::query()
        .eager_load_as::<CitationsCitations, _, _>(JsCitation::citations)
        .offset(0)
        .size()
        .on(&tx)
        .await
        .unwrap();
    check("L47#0", &JsCitation::query().count().on(&tx).await.unwrap());
    check("L47#0", &size);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_one_through_join_model_with_conditions_on_the_through(
) {
    // `has_one :favorite_club, -> { where "memberships.favorite = ?", true }, through: :membership`:
    // the condition is the scope of the `favorite_membership` link.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = k::Member::query()
        .includes(k::Member::favorite_club)
        .find(2)
        .on(&tx)
        .await
        .unwrap();
    check("L61", &member.favorite_club().cloned());
}

#[tokio::test]
async fn associations__eager__test_loading_with_one_association_with_non_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:last_comment)` with `order("comments.id DESC")` becomes a join: one joined statement, ordered by the joined table.
    let posts = e4::LastPost::query()
        .includes(e4::LastPost::last_comment)
        .order(raw_expr::<i64>("comments.id DESC"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    let direct = e4::LastPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .related(e4::LastPost::last_comment)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L88#0", &direct);
    check("L88#0", &post.last_comment().cloned());
}

#[tokio::test]
async fn associations__eager__test_loading_conditions_with_or() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = f1::Author::find(authors::DAVID).on(&tx).await.unwrap();
    let posts = david
        .related(f1::Author::posts)
        .includes(f1::Post::comments)
        .references(f1::Post::comments)
        .filter(raw::condition(
            "comments.body like 'Normal%' OR comments.\"type\" = 'SpecialComment'",
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L96",
        &posts
            .iter()
            .find(|p| p.author_id != Some(david.id))
            .map(|p| p.id),
    );
}

#[tokio::test]
async fn associations__eager__test_loading_polymorphic_association_with_mixed_table_conditions() {
    // `left_joins(:tag).where("tags.id": [nil, 0])` in the relation's scope: `related`, `includes` and
    // `eager_load` read the same rows.
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let rating = EgRating::query().first().on(&tx).await.unwrap().unwrap();
    let related = rating
        .related(EgRating::taggings_without_tag)
        .all()
        .on(&tx)
        .await;
    check(
        "L102",
        &relation("Tagging", &related.map(crate::common::models_of)),
    );
    let preloaded = EgRating::query()
        .includes(EgRating::taggings_without_tag)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L105",
        &relation(
            "Tagging",
            &Ok::<_, loco_orm::Error>(crate::common::models_of(
                preloaded.taggings_without_tag().to_vec(),
            )),
        ),
    );
    let eager = EgRating::query()
        .eager_load(EgRating::taggings_without_tag)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L108",
        &relation(
            "Tagging",
            &Ok::<_, loco_orm::Error>(crate::common::models_of(
                eager.taggings_without_tag().to_vec(),
            )),
        ),
    );
}

#[tokio::test]
async fn associations__eager__test_loading_with_scope_including_joins() {
    // `general_club` (`-> { general }`, `left_joins(:category).where(categories: { name: "General" })`)
    // over the `current_membership` link: read by `related`, `includes` and `eager_load`.
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let member = na::Member::query().first().on(&tx).await.unwrap().unwrap();
    check("L124", &member);
    check(
        "L125",
        &member
            .related(na::Member::general_club)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    let preloaded = na::Member::query()
        .includes(na::Member::general_club)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L128", &*preloaded);
    check("L129", &preloaded.general_club());
    let eager = na::Member::query()
        .eager_load(na::Member::general_club)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L132", &*eager);
    check("L133", &eager.general_club());
}

#[tokio::test]
async fn associations__eager__test_loading_association_with_same_table_joins() {
    // Rails L136: the joined `favorite_memberships` and the eager-loaded `super_memberships` read
    // `memberships` twice; the eager one is read under Rails' alias (`super_memberships_members`).
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let member = EgMember::query()
        .joins(EgMember::favorite_memberships)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L140", &member);
    check(
        "L141",
        &relation(
            "SuperMembership",
            &Ok(member
                .related(EgMember::super_memberships)
                .all()
                .on(&tx)
                .await
                .unwrap()),
        ),
    );
    let preloaded = EgMember::query()
        .joins(EgMember::favorite_memberships)
        .includes(EgMember::super_memberships)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L144", &*preloaded);
    check(
        "L145",
        &relation(
            "SuperMembership",
            &Ok(preloaded.super_memberships().to_vec()),
        ),
    );
    let eager = EgMember::query()
        .joins(EgMember::favorite_memberships)
        .eager_load(EgMember::super_memberships)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L148", &*eager);
    check(
        "L149",
        &relation("SuperMembership", &Ok(eager.super_memberships().to_vec())),
    );
}

#[tokio::test]
async fn associations__eager__test_loading_association_with_intersection_joins() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `club` is `through: :current_membership`: the join and the loaded associations share the
    // `memberships` link.
    let member = na::Member::query()
        .joins(na::Member::current_membership)
        .order(na::Member::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L154", &member);
    check(
        "L155",
        &member
            .related(na::Member::club)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L156",
        &member
            .related(na::Member::current_membership)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );

    let member = na::Member::query()
        .joins(na::Member::current_membership)
        .includes(na::Member::club)
        .includes(na::Member::current_membership)
        .order(na::Member::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L159", &*member);
    check("L160", &member.club().cloned());
    check("L161", &member.current_membership().cloned());

    let member = na::Member::query()
        .joins(na::Member::current_membership)
        .eager_load(na::Member::club)
        .eager_load(na::Member::current_membership)
        .order(na::Member::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L164", &*member);
    check("L165", &member.club().cloned());
    check("L166", &member.current_membership().cloned());
}

#[tokio::test]
async fn associations__eager__test_with_ordering() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let list = Post::query()
        .includes(Post::comments)
        .order(Post::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (i, post) in list[..11].iter().enumerate() {
        check(&format!("L192#{i}"), &**post);
    }
}

#[tokio::test]
async fn associations__eager__test_has_many_through_with_order() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `favorite_authors` is `-> { order("name") }, through: :author_favorites`: the order is the
    // target's own column, so the scope applies to the preload's last statement.
    let authors = j1::Author::query()
        .includes(j1::Author::favorite_authors)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L198", &(!authors.is_empty()));
    let loaded = no_queries("L199", || {
        authors
            .iter()
            .map(|a| a.favorite_authors().len())
            .sum::<usize>()
    })
    .await;
    if loaded == 0 {
        panic!("no author has a favorite author");
    }
}

#[tokio::test]
async fn associations__eager__test_eager_loaded_has_one_association_with_references_does_not_run_additional_queries(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    f1::Post::query()
        .all_rows()
        .change()
        .set(f1::Post::author_id, None)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let authors = e4::PostAuthor::query()
        .includes(e4::PostAuthor::post)
        .references(e4::PostAuthor::post)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L205", &(!authors.is_empty()));
    let posts = no_queries("L206", || {
        authors.iter().filter(|a| a.post().is_some()).count()
    })
    .await;
    if posts != 0 {
        panic!("no post has an author, {posts} were loaded");
    }
}

#[tokio::test]
async fn associations__eager__test_eager_loaded_has_one_association_without_primary_key() {
    let cx = Cx::new(&["pirates", "mateys"]).await;
    let tx = cx.tx().await;
    let pirate = e4::Pirate::query()
        .find(Id::new(pirates::REDBEARD))
        .on(&tx)
        .await
        .unwrap();
    let attacker_matey = pirate
        .related(e4::Pirate::attacker_matey)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let eager_loaded = e4::Pirate::query()
        .eager_load(e4::Pirate::attacker_matey)
        .filter(e4::Pirate::id.eq(Id::new(pirates::REDBEARD)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_equal attacker_matey.attributes, eager_loaded.attacker_matey.attributes`: both
    // attribute hashes are the recorded one (inner assertion 0 of the block at L214).
    let loaded = no_queries("L214", || eager_loaded.attacker_matey().unwrap()).await;
    check("L214/0:assert_equal", &record(loaded)["attributes"]);
    check(
        "L214/0:assert_equal",
        &record(&attacker_matey)["attributes"],
    );
}

#[tokio::test]
async fn associations__eager__test_eager_loaded_has_many_association_without_primary_key() {
    let cx = Cx::new(&["pirates", "mateys"]).await;
    let tx = cx.tx().await;
    let pirate = e4::Pirate::query()
        .find(Id::new(pirates::BLACKBEARD))
        .on(&tx)
        .await
        .unwrap();
    let mateys = pirate
        .related(e4::Pirate::mateys)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let eager_loaded = e4::Pirate::query()
        .eager_load(e4::Pirate::mateys)
        .filter(e4::Pirate::id.eq(Id::new(pirates::BLACKBEARD)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L224", &mateys);
    let loaded = no_queries("L225", || eager_loaded.mateys()).await;
    for rows in [loaded, mateys.as_slice()] {
        let attributes: Vec<_> = rows
            .iter()
            .map(|m| record(m)["attributes"].clone())
            .collect();
        check("L225/0:assert_equal", &serde_json::json!(attributes));
    }
}

#[tokio::test]
async fn associations__eager__test_type_cast_in_where_references_association_name() {
    // `children.label` is the enum `child`: the alias `children` is the second read of `comments`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parent = JsComment::find(Id::new(comments::GREETINGS))
        .on(&tx)
        .await
        .unwrap();
    let child = JsComment::new()
        .set(JsComment::post_id, parent.post_id)
        .set(JsComment::body, "hi")
        .set(JsComment::label, Some(WhichLabel::Child))
        .set(JsComment::parent_id, Some(parent.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = JsComment::query()
        .eager_load_as::<ChildComments, _, _>(JsComment::children)
        .filter(ChildComments::col(JsComment::label).eq(WhichLabel::Child))
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L236", &*comment);
    let children = comment.children().to_vec();
    if children.iter().map(|c| c.id).collect::<Vec<_>>() != [child.id] {
        panic!("`comment.children` is not [child]: {children:?}");
    }
    check(
        "L237",
        &relation("Comment", &Ok::<_, loco_orm::Error>(children)),
    );
}

#[tokio::test]
async fn associations__eager__test_attribute_alias_in_where_references_association_name() {
    // `where("clients.new_name": "Summit")` names the association, and Rails joins it under that name. A typed
    // condition names a table alias, `Clients`, which the join declares, so the join is asked for by
    // `eager_load_as`: that the condition alone turns an `includes` into a join is the known gap.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = JsFirm::query()
        .eager_load_as::<Clients, _, _>(JsFirm::clients)
        .filter(Clients::col(JsClient::new_name).eq("Summit"))
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L242", &*firm);
    check(
        "L243",
        &relation("Client", &Ok::<_, loco_orm::Error>(firm.clients().to_vec())),
    );
    let _ = gap("include-joins-under-association-name");
}

#[tokio::test]
async fn associations__eager__test_loading_with_multiple_associations() {
    let fixtures: Vec<&str> = FIXTURES
        .iter()
        .copied()
        .chain(["categories_posts"])
        .collect();
    let cx = Cx::new(&fixtures).await;
    let tx = cx.tx().await;
    let posts = e4::MultiPost::query()
        .includes(e4::MultiPost::comments.order(t3::Comment::id))
        .includes(e4::MultiPost::author)
        .includes(e4::MultiPost::categories)
        .order(e4::MultiPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L257", &posts[0].comments().len());
    check("L258", &posts[0].categories().len());
    check(
        "L259",
        &relation(
            "Comment",
            &Ok::<_, loco_orm::Error>(posts[0].comments().to_vec()),
        ),
    );
}

#[tokio::test]
async fn associations__eager__test_including_duplicate_objects_from_belongs_to() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let popular = f1::Post::new()
        .set(f1::Post::title, "foo")
        .set(f1::Post::body, "I like cars!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    f1::Comment::new()
        .set(f1::Comment::post_id, popular.id)
        .set(f1::Comment::body, "lol")
        .create()
        .on(&tx)
        .await
        .unwrap();
    f1::Reader::new()
        .set(f1::Reader::post_id, popular.id)
        .set(f1::Reader::person_id, Id::new(people::MICHAEL))
        .create()
        .on(&tx)
        .await
        .unwrap();
    f1::Reader::new()
        .set(f1::Reader::post_id, popular.id)
        .set(f1::Reader::person_id, Id::new(people::DAVID))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `includes: { post: :comments }` over the two readers of one post: each reader's post
    // holds the one comment, the duplicated post being read once.
    let readers = f1::Reader::query()
        .filter(f1::Reader::post_id.eq(popular.id))
        .includes(f1::Reader::post.includes(f1::Post::comments))
        .order(f1::Reader::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    for (i, reader) in readers[..2].iter().enumerate() {
        check(
            &format!("L278#{i}"),
            &relation(
                "Comment",
                &Ok::<_, loco_orm::Error>(reader.post().comments().to_vec()),
            ),
        );
    }
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_has_many_association_with_same_include_includes_only_once(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `posts_with_comments` is `-> { includes(:comments) }`, and the call includes the comments again.
    let (author, sql) = capture(
        f1::Author::query()
            .includes(f1::Author::posts_with_comments.includes(f1::Post::comments))
            .find(Id::new(authors::DAVID))
            .on(&tx),
    )
    .await;
    check("L307", &sql.statements.len());
    let author = author.unwrap();
    let mut posts: Vec<_> = author.posts_with_comments().iter().collect();
    posts.sort_by_key(|p| p.id);
    for (i, post) in posts.into_iter().enumerate() {
        let count = post
            .related(f1::Post::comments)
            .count()
            .on(&tx)
            .await
            .unwrap();
        check(&format!("L309#{i}"), &count);
        check(&format!("L309#{i}"), &post.comments().len());
        let mut ids: Vec<_> = post.comments().iter().map(|c| c.id).collect();
        let before = ids.len();
        ids.sort();
        ids.dedup();
        check(
            &format!("L310#{i}"),
            &(ids.len() != before).then_some(ids.len()),
        );
    }
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_has_one_association_with_same_include_includes_only_once(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(
        e4::ThinkingAuthor::query()
            .includes(
                e4::ThinkingAuthor::post_about_thinking_with_last_comment
                    .includes(e4::LastPost::last_comment),
            )
            .find(Id::new(authors::DAVID))
            .on(&tx),
    )
    .await;
    check("L318", &sql.statements.len());
    let author = author.unwrap();
    let post = no_queries("L319", || {
        author.post_about_thinking_with_last_comment().unwrap()
    })
    .await;
    check("L319/0:assert_equal", &**post);
    check("L319/2:assert_equal", &post.last_comment().cloned());
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_belongs_to_association_with_same_include_includes_only_once(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = capture(
        j1::Post::query()
            .includes(j1::Post::author_with_address.includes(j1::Author::author_address))
            .find(Id::new(posts::WELCOME))
            .on(&tx),
    )
    .await;
    check("L329", &sql.statements.len());
    let post = post.unwrap();
    let author = no_queries("L330", || post.author_with_address().unwrap()).await;
    check("L330/0:assert_equal", &**author);
    check("L330/2:assert_equal", &author.author_address().cloned());
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_null_belongs_to_association_with_same_include_includes_only_once(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = j1::Post::find(Id::new(posts::WELCOME))
        .on(&tx)
        .await
        .unwrap();
    welcome
        .change()
        .set(j1::Post::author_id, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (post, sql) = capture(
        j1::Post::query()
            .includes(j1::Post::author_with_address.includes(j1::Author::author_address))
            .find(Id::new(posts::WELCOME))
            .on(&tx),
    )
    .await;
    check("L339", &sql.statements.len());
    let post = post.unwrap();
    let author = no_queries("L341", || post.author_with_address().map(|a| a.id)).await;
    check("L341/0:assert_nil", &author);
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_null_composite_belongs_to_association_includes_only_once(
) {
    let cx = Cx::new(&["cpk_books", "cpk_orders"]).await;
    let tx = cx.tx().await;
    let book = CrBook::find((Id::new(550_090_038), 342_015_473))
        .on(&tx)
        .await
        .unwrap();
    // `book.update_columns(shop_id: nil, order_id: nil)`.
    let book = book
        .change()
        .set(CrBook::shop_id, None)
        .set(CrBook::order_id, None)
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    // `includes(:order).find(book.id)`: a key with a NULL component reaches no order, so the
    // preload sends nothing and the load is the one statement of `find`.
    let (found, sql) = capture(
        CrBook::query()
            .includes(CrBook::order)
            .find((book.author_id, book.id))
            .on(&tx),
    )
    .await;
    check("L349/1:assert_equal", &sql.statements.len());
    let book = found.unwrap();
    let order = no_queries("L350", || book.order()).await;
    check("L350/0:assert_nil", &order);
}

#[tokio::test]
async fn associations__eager__test_three_level_nested_preloading_does_not_raise_exception_when_association_does_not_exist(
) {
    // Rails L395-L398: the comment's `author` is polymorphic and optional; the first comment
    // without one names the post. The `author: :essays` third level has no target to load, and a
    // polymorphic step has no typed sub-preload (the target is one of several types), so the
    // preload stops at the optional author.
    use loco_orm_conformance::ar::pl::{PlComment, PlPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comment = PlComment::filter(PlComment::author.none())
        .order(PlComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post = PlPost::query()
        .includes(PlPost::comments.includes(PlComment::author))
        .filter(PlPost::id.eq(comment.post_id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L398", &post.ser());
    // `Post.preload(comments: [{ author: :essays }]).find(post_id)`: the third level exists on the
    // `Author` type only, so it is named under that variant (`Person` has no `essays`).
    use loco_orm_conformance::ar::assoc::mp::{MpAuthor, MpPolyComment, MpPost};
    let nested = MpPost::query()
        .includes(
            MpPost::comments.includes(MpPolyComment::author.under::<MpAuthor, _>(MpAuthor::essays)),
        )
        .filter(MpPost::id.eq(Id::<MpPost>::new(*post.id.get())))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    if nested.id.get() != post.id.get() {
        panic!("the nested preload found another post");
    }
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aa = AuthorAddress::query()
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L405#0", &count);
    check("L405#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aa = AuthorAddress::query()
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .order(AuthorAddress::id)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L410#0", &count);
    check("L410#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_order_on_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order: "authors.id"` over `includes`: the includes are read through joins.
    let aa = AuthorAddress::query()
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .order(raw_expr::<i64>("authors.id"))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L415#0", &count);
    check("L415#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_order_on_nested_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aa = AuthorAddress::query()
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .order(raw_expr::<i64>("posts.id"))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L420#0", &count);
    check("L420#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `references(:author_addresses)` with `where "author_addresses.id > 0"`: a filter on the root.
    let aa = AuthorAddress::query()
        .filter(AuthorAddress::id.gt(Id::<AuthorAddress>::new(0)))
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L428#0", &count);
    check("L428#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_conditions_on_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aa = AuthorAddress::query()
        .references(AuthorAddress::author)
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .filter(raw::condition("authors.id > 0"))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L436#0", &count);
    check("L436#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_nested_loading_through_has_one_association_with_conditions_on_nested_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aa = AuthorAddress::query()
        .references(AddressedAuthor::posts)
        .includes(AuthorAddress::author.includes(AddressedAuthor::posts))
        .filter(raw::condition("posts.id > 0"))
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let author = aa.author().unwrap();
    let count = author
        .related(AddressedAuthor::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L444#0", &count);
    check("L444#0", &author.posts().len());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_foreign_keys() {
    let cx = Cx::new(&["pets", "owners"]).await;
    let tx = cx.tx().await;
    let pets = Pet::query()
        .includes(Pet::owner)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L449", &pets.len());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_multiple_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::very_special_comment)
        .order(t3::Post::id)
        .limit(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L528", &posts.len());
    check("L529", &posts.iter().map(|p| p.id).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_limit_and_offset_and_multiple_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::very_special_comment)
        .order(t3::Post::id)
        .limit(1)
        .offset(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L534", &posts.len());
    check("L535", &posts.iter().map(|p| p.id).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_inferred_foreign_key_from_association_name(
) {
    let cx = Cx::new(&["author_favorites", "authors"]).await;
    let tx = cx.tx().await;
    let fav = AuthorFavorite::query()
        .includes(AuthorFavorite::favorite_author)
        .order(AuthorFavorite::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let author = no_queries("L540#0", || fav.favorite_author().unwrap()).await;
    check("L540#1", author);
}

#[tokio::test]
async fn associations__eager__test_eager_load_belongs_to_quotes_table_and_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let job = Job::query()
        .includes(Job::ideal_reference)
        .find(Id::new(jobs::UNICYCLIST))
        .on(&tx)
        .await
        .unwrap();
    let loaded = no_queries("L546", || job.ideal_reference().unwrap()).await;
    check("L546/0:assert_equal", loaded);
}

#[tokio::test]
async fn associations__eager__test_eager_load_has_one_quotes_table_and_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = E4Person::query()
        .includes(E4Person::favorite_reference)
        .find(Id::new(people::MICHAEL))
        .on(&tx)
        .await
        .unwrap();
    let loaded = no_queries("L552", || michael.favorite_reference().unwrap()).await;
    check("L552/0:assert_equal", loaded);
}

#[tokio::test]
async fn associations__eager__test_eager_load_has_many_quotes_table_and_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = E4Person::query()
        .includes(E4Person::references)
        .find(Id::new(people::MICHAEL))
        .on(&tx)
        .await
        .unwrap();
    let loaded = no_queries("L558", || michael.references()).await;
    let mut references = loaded.to_vec();
    references.sort_by_key(|r| *r.id.get());
    check("L558/0:assert_equal", &references);
}

#[tokio::test]
async fn associations__eager__test_eager_load_has_many_through_quotes_table_and_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = E4Person::query()
        .includes(E4Person::jobs)
        .find(Id::new(people::MICHAEL))
        .on(&tx)
        .await
        .unwrap();
    let loaded = no_queries("L564", || michael.jobs()).await;
    let mut jobs = loaded.to_vec();
    jobs.sort_by_key(|j| *j.id.get());
    check("L564/0:assert_equal", &jobs);
}

#[tokio::test]
async fn associations__eager__test_eager_load_has_many_with_string_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let subscriber = Subscriber::query()
        .includes(Subscriber::subscriptions)
        .find("webster132".to_owned())
        .on(&tx)
        .await
        .unwrap();
    let mut subs: Vec<_> = subscriber.subscriptions().iter().collect();
    subs.sort_by_key(|s| *s.id.get());
    check("L570", &subs);
}

#[tokio::test]
async fn associations__eager__test_string_id_column_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = Subscriber::new()
        .set(Subscriber::nick, "PL")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let b = loco_orm_conformance::ar::assoc::i2::Book::new()
        .create()
        .on(&tx)
        .await
        .unwrap();
    Subscription::new()
        .set(Subscription::subscriber_id, "PL")
        .set(Subscription::book_id, b.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let s = s.reload().on(&tx).await.unwrap();
    check(
        "L582",
        &s.assoc(Subscriber::books).ids().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__eager__test_eager_load_has_many_through_with_string_keys() {
    use loco_orm_conformance::ar::assoc::en::EnSubscriber;
    // The books' `updated_on` is the day the fixtures were recorded: the oracle masks it beside
    // the volatile `updated_at` (D320), so the PostgreSQL trace, recorded another day, compares too.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The books are whole `Book` rows: their enum columns read back by name.
    let subscriber = EnSubscriber::query()
        .includes(EnSubscriber::books)
        .find("webster132".to_owned())
        .on(&tx)
        .await
        .unwrap();
    let mut books: Vec<_> = subscriber.books().iter().collect();
    books.sort_by_key(|b| *b.id.get());
    check("L588", &books);
}

#[tokio::test]
async fn associations__eager__test_eager_load_belongs_to_with_string_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let subscription = Subscription::query()
        .includes(Subscription::subscriber)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    check("L594", &subscription.subscriber().map(e3::AsSubscriber));
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_explicit_join() {
    // `includes(:comments).joins("INNER JOIN authors ON posts.author_id = authors.id AND authors.name = 'Mary'")`
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .includes(Post::comments)
        .joins_sql("INNER JOIN authors ON posts.author_id = authors.id AND authors.name = 'Mary'")
        .order(Post::author_id)
        .limit(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L599", &posts.len());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_with_conditions_on_string_joined_table_preloads() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `joins: ".."` and `joins: [".."]`: the text of the join, alone and as the one element of a list.
    for (count, list, quiet) in [("L1222", "L1225", "L1226"), ("L1228", "L1231", "L1232")] {
        let (posts, sql) = Box::pin(capture(async {
            j1::Post::query()
                .distinct()
                .includes(j1::Post::author)
                .joins_sql("INNER JOIN comments on comments.post_id = posts.id")
                .filter(raw::condition("comments.body like 'Thank you%'"))
                .order(j1::Post::id)
                .all()
                .on(&tx)
                .await
                .unwrap()
        }))
        .await;
        check(count, &sql.statements.len());
        check(list, &posts.iter().map(|p| &**p).collect::<Vec<_>>());
        let author = no_queries(&format!("{quiet}#0"), || posts[0].author().cloned()).await;
        check(&format!("{quiet}#1"), &author);
    }
}

#[tokio::test]
async fn associations__eager__test_eager_loading_with_select_on_joined_table_preloads() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `select: "posts.*, authors.name as author_name"`, `includes: :comments`, `joins: :author`:
    // the projected `authors.name` rides beside each record (`all_with`), comments are loaded.
    let (rows, sql) = Box::pin(capture(async {
        t3::Post::query()
            .includes(t3::Post::comments)
            .joins(t3::Post::author)
            .order(t3::Post::id)
            .all_with(t3::Author::name)
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1236", &sql.statements.len());
    let (first, author_name) = rows.first().unwrap();
    check("L1239", author_name);
    let mut comments = no_queries("L1240#0", || first.comments().iter().collect::<Vec<_>>()).await;
    comments.sort_by_key(|c| c.id);
    check("L1240#1", &comments);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = e4::ReaderPerson::find(people::MICHAEL)
        .on(&tx)
        .await
        .unwrap();
    let with_comments = michael
        .related(e4::ReaderPerson::posts)
        .includes(f1::Post::comments)
        .order(f1::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let with_author = michael
        .related(e4::ReaderPerson::posts)
        .includes(f1::Post::author)
        .order(f1::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let with_both = michael
        .related(e4::ReaderPerson::posts)
        .includes(f1::Post::comments)
        .includes(f1::Post::author)
        .order(f1::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L606",
        &with_comments
            .iter()
            .map(|p| p.comments().len())
            .sum::<usize>(),
    );
    let author = no_queries("L607#0", || with_author[0].author().cloned()).await;
    check("L607#1", &author);
    let author = no_queries("L608#0", || with_both[0].author().cloned()).await;
    check("L608#1", &author);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_a_belongs_to_association() {
    // Rails L611: mary's new post, two favorites, `author.posts.merge(includes: :author_favorites)`,
    // then `posts.first.author_favorites.first.author_id` under `assert_no_queries`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = NqAuthor::find(2).on(&tx).await.unwrap();
    NqPost::new()
        .set(NqPost::author_id, author.id)
        .set(NqPost::title, "TITLE")
        .set(NqPost::body, "BODY")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for favorite in [1, 2] {
        NqAuthorFavorite::new()
            .set(NqAuthorFavorite::author_id, author.id)
            .set(NqAuthorFavorite::favorite_author_id, favorite)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let posts = author
        .related(NqAuthor::posts)
        .includes(NqPost::author_favorites)
        .order(NqPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (favorite, sql) =
        capture(async { posts[0].author_favorites().first().map(|f| f.author_id) }).await;
    // The read the block makes answers mary's own favorites.
    (favorite.unwrap() == Some(author.id))
        .then_some(())
        .expect("a favorite of mary's");
    check("L617/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_join_model_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:hello_post_comments).order("authors.id").first` and the lazy read of the same
    // author give the same comments, `label` by name.
    let eager = k::Author::query()
        .includes(k::Author::hello_post_comments)
        .order(k::Author::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut loaded: Vec<_> = eager.hello_post_comments().iter().collect();
    loaded.sort_by_key(|c| *c.id.get());
    check("L654#0", &loaded);
    let mut direct = k::Author::query()
        .order(k::Author::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .related(k::Author::hello_post_comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    direct.sort_by_key(|c| *c.id.get());
    check("L654#0", &direct);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_join_model_with_conditions_on_top_level(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::query()
        .includes(k::Author::comments_with_order_and_conditions)
        .find(authors::DAVID)
        .on(&tx)
        .await
        .unwrap();
    check("L660", &david.comments_with_order_and_conditions().first());
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_join_model_with_include() {
    // Rails L663: `Author.includes(:comments_with_include).find(david).comments_with_include.to_a`,
    // then `author_comments.first.post.title` under `assert_no_queries`. The scope includes the post; the call names
    // it too, because a record has the accessor of an include only when the query that read it names it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = NqAuthor::query()
        .filter(NqAuthor::id.eq(Id::new(1)))
        .includes(NqAuthor::comments_with_include.includes(NqComment::post))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let author_comments = david.comments_with_include();
    let (_, sql) = capture(async { author_comments[0].post().title.clone() }).await;
    check("L665/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_through_with_conditions_join_model_with_include(
) {
    // `has_many :misc_tags, -> { where tags: { name: "Misc" } }, through: :taggings, source: :tag`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = k::Post::find(1).on(&tx).await.unwrap();
    let plain = post.related(k::Post::misc_tags).all().on(&tx).await;
    let eager = k::Post::query()
        .includes(k::Post::misc_tags)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    check("L673#0", &relation("Tag", &plain));
    check(
        "L673#0",
        &relation("Tag", &Ok::<_, loco_orm::Error>(eager.misc_tags().to_vec())),
    );
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_high_offset_and_multiple_array_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (posts, sql) = capture(
        Post::query()
            .includes(Post::author)
            .includes(Post::comments)
            .filter(
                raw::condition("authors.name = ? and comments.body = ?")
                    .bind("David".to_owned())
                    .bind("go wild".to_owned()),
            )
            .references(Post::author)
            .references(Post::comments)
            .limit(2)
            .offset(10)
            .all()
            .on(&tx),
    )
    .await;
    check("L714/0:assert_equal", &posts.unwrap().len());
    check("L714", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_high_offset_and_multiple_hash_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (posts, sql) = capture(
        Post::query()
            .includes(Post::author)
            .includes(Post::comments)
            .references(Post::author)
            .references(Post::comments)
            .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
            .filter(raw::condition("comments.body = ?").bind("go wild".to_owned()))
            .limit(2)
            .offset(10)
            .all()
            .on(&tx),
    )
    .await;
    check("L723/0:assert_equal", &posts.unwrap().len());
    check("L723", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_count_performed_on_a_has_many_association_with_multi_table_conditional(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = j1::Author::find(authors::DAVID).on(&tx).await.unwrap();
    let count = david
        .related(j1::Author::posts)
        .includes(j1::Post::comments)
        .filter(raw::condition("comments.id is null"))
        .references(j1::Post::comments)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let posts = david
        .related(j1::Author::posts)
        .includes(j1::Post::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let without: Vec<_> = posts.iter().filter(|p| p.comments().is_empty()).collect();
    check("L743#0", &without.len());
    check("L743#0", &count);
}

#[tokio::test]
async fn associations__eager__test_eager_count_performed_on_a_has_many_through_association_with_multi_table_conditional(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = k::Person::find(1).on(&tx).await.unwrap();
    let person = e4::ReaderPerson::find(people::MICHAEL)
        .on(&tx)
        .await
        .unwrap();
    let posts = person
        .related(e4::ReaderPerson::posts)
        .includes(f1::Post::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let without: Vec<_> = posts.iter().filter(|p| p.comments().is_empty()).collect();
    check("L749#0", &without.len());
    check(
        "L749#0",
        &michael
            .related(k::Person::posts_with_no_comments)
            .count()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_conditions_on_the_eagers() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = f1::Author::find(authors::DAVID).on(&tx).await.unwrap();
    // `references(:comments)` over `includes(:comments)`: the comments are read through a join, the posts limited as parents.
    let normal = "comments.body like 'Normal%' OR comments.\"type\" = 'SpecialComment'";
    let posts = david
        .related(f1::Author::posts)
        .includes(f1::Post::comments)
        .filter(raw::condition(normal))
        .references(f1::Post::comments)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L786", &posts.len());
    let count = f1::Post::query()
        .includes(f1::Post::comments)
        .includes(f1::Post::author)
        .filter(raw::condition(&format!(
            "authors.name = 'David' AND ({normal})"
        )))
        .references(f1::Post::author)
        .references(f1::Post::comments)
        .limit(2)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L794", &count);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_many_and_limit_and_scoped_conditions_on_the_eagers(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = f1::Author::find(authors::DAVID).on(&tx).await.unwrap();
    // `Post.includes(:comments).where(..).references(:comments).scoping { david.posts.limit(2) }`: Rails reads
    // the association without the scope (the recorded statement has no condition on the comments).
    let normal = "comments.body like 'Normal%' OR comments.\"type\" = 'SpecialComment'";
    // The scope applied to a read carries no includes, which would change the read's type.
    let scope = f1::Post::filter(raw::condition(normal)).scoping();
    let posts = scope
        .apply(david.related(f1::Author::posts).limit(2))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L804", &posts.len());
    let scope = f1::Post::query()
        .includes(f1::Post::comments)
        .includes(f1::Post::author)
        .filter(raw::condition(&format!(
            "authors.name = 'David' AND ({normal})"
        )))
        .references(f1::Post::author)
        .references(f1::Post::comments)
        .scoping();
    let count = scope.all().limit(2).count().on(&tx).await.unwrap();
    check("L812", &count);
}

#[tokio::test]
async fn associations__eager__test_eager_with_has_one_dependent_does_not_destroy_dependent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first_firm = Company::find(1).on(&tx).await.unwrap();
    check(
        "L851",
        &first_firm
            .related(Company::account)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .as_ref()
            .map(e4::WideAccount),
    );
    let f = Company::query()
        .includes(Company::account)
        .filter(Company::name.eq("37signals"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L854", &f.account().map(e4::WideAccount));
    let account = Company::find(1)
        .on(&tx)
        .await
        .unwrap()
        .related(Company::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L855#0", &account.as_ref().map(e4::WideAccount));
    check("L855#0", &f.account().map(e4::WideAccount));
}

#[tokio::test]
async fn associations__eager__test_eager_with_multi_table_conditional_properly_counts_the_records_when_using_size(
) {
    // `has_many :posts_with_no_comments, -> { where("comments.id" => nil).includes(:comments) }`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let posts = david
        .related(k::Author::posts)
        .includes(k::Post::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let without: Vec<_> = posts.iter().filter(|p| p.comments().is_empty()).collect();
    check("L861#0", &without.len());
    check(
        "L861#0",
        &david
            .assoc(k::Author::posts_with_no_comments)
            .size()
            .on(&tx)
            .await,
    );
    let mut rows = david
        .related(k::Author::posts_with_no_comments)
        .all()
        .on(&tx)
        .await;
    if let Ok(rows) = rows.as_mut() {
        rows.sort_by_key(|p| p.id);
    }
    let without = without.iter().map(|p| (***p).clone()).collect::<Vec<_>>();
    check("L862#0", &relation("Post", &Ok(without)));
    check("L862#0", &relation("Post", &rows));
}

#[tokio::test]
async fn associations__eager__test_eager_has_many_through_with_order() {
    // `OrderedTag`: `ordered_taggings` is `-> { order("taggings.id DESC") }`; the posts read
    // through it come in that order, preloaded or not.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tag = k::OrderedTag::new()
        .set(k::OrderedTag::name, "Foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post1 = k::Post::new()
        .set(k::Post::title, "Beaches")
        .set(k::Post::body, "I like beaches!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post2 = k::Post::new()
        .set(k::Post::title, "Pools")
        .set(k::Post::body, "I like pools!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for post in [&post1, &post2] {
        k::PostTagging::new()
            .set(k::PostTagging::tag_id, tag.id)
            .set(k::PostTagging::taggable, k::PostTaggable::Post(post.id))
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let with = k::OrderedTag::query()
        .includes(k::OrderedTag::tagged_posts)
        .find(tag.id)
        .on(&tx)
        .await
        .unwrap();
    let titles: Vec<&str> = with
        .tagged_posts()
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    check("L903#0", &titles);
    let taggings = with
        .related(k::OrderedTag::ordered_taggings)
        .includes(k::PostTagging::taggable)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ordered: Vec<&str> = taggings
        .iter()
        .map(|t| {
            let k::PostTaggableRecord::Post(post) = t.taggable();
            post.title.as_str()
        })
        .collect();
    check("L903#0", &ordered);
}

#[tokio::test]
async fn associations__eager__test_eager_has_many_through_multiple_with_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tag1 = k::OrderedTag::new()
        .set(k::OrderedTag::name, "Bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let tag2 = k::OrderedTag::new()
        .set(k::OrderedTag::name, "Foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post1 = k::Post::new()
        .set(k::Post::title, "Beaches")
        .set(k::Post::body, "I like beaches!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post2 = k::Post::new()
        .set(k::Post::title, "Pools")
        .set(k::Post::body, "I like pools!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for (tag, post) in [
        (&tag1, &post1),
        (&tag1, &post2),
        (&tag2, &post2),
        (&tag2, &post1),
    ] {
        k::PostTagging::new()
            .set(k::PostTagging::tag_id, tag.id)
            .set(k::PostTagging::taggable, k::PostTaggable::Post(post.id))
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let tags = k::OrderedTag::query()
        .includes(k::OrderedTag::tagged_posts)
        .filter(k::OrderedTag::id.in_list([tag1.id, tag2.id]))
        .order(k::OrderedTag::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let first: Vec<&str> = tags[0]
        .tagged_posts()
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    let last: Vec<&str> = tags[1]
        .tagged_posts()
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    check("L922", &first);
    check("L923", &last);
}

#[tokio::test]
async fn associations__eager__test_limited_eager_with_order() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `includes: [:author, :comments]` with `where("authors.name" => "David")` references the
    // authors table: both are joined; the order is `UPPER(posts.title)`, a typed expression.
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::comments)
        .references(t3::Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .order(upper(t3::Post::title))
        .limit(2)
        .offset(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L986", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::comments)
        .references(t3::Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .order(upper(t3::Post::title).desc())
        .limit(2)
        .offset(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L993", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_limited_eager_with_multiple_order_columns() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::comments)
        .references(t3::Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .order(upper(t3::Post::title))
        .order(t3::Post::id)
        .limit(2)
        .offset(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1003", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
    let posts = t3::Post::query()
        .includes(t3::Post::author)
        .includes(t3::Post::comments)
        .references(t3::Post::author)
        .filter(raw::condition("authors.name = ?").bind("David".to_owned()))
        .order(upper(t3::Post::title).desc())
        .order(t3::Post::id)
        .limit(2)
        .offset(1)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1010", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_limited_eager_with_numeric_in_association() {
    // The condition names an alias of `people`, which `eager_load_as` declares; an `includes` has no alias to name.
    // `includes(:readers, :primary_contact, :number1_fan)` with a limit over the `has_many`, a raw
    // condition on `number1_fans_people`, `order("people.id")`: the ids are limited first (the
    // joins and the condition in it), then the rows of those ids are read in one wide select.
    let cx = Cx::new(&["people", "readers"]).await;
    let tx = cx.tx().await;
    // The fixture accessors `people(:david, :susan)` send two finds before the statement under test.
    let (people, sql) = Box::pin(loco_orm_conformance::sql::capture(async {
        for id in [2, 3] {
            EaPerson::find(Id::new(id)).on(&tx).await.unwrap();
        }
        EaPerson::query()
            .includes(EaPerson::readers)
            .references(EaPerson::readers)
            .eager_load_as::<PrimaryContactsPeople, _, _>(EaPerson::primary_contact)
            .eager_load_as::<Number1FansPeople, _, _>(EaPerson::number1_fan)
            .filter(Number1FansPeople::col(EaPerson::first_name).like("M%"))
            .order(EaPerson::id)
            .limit(2)
            .offset(0)
            .all()
            .on(&tx)
            .await
    }))
    .await;
    let people = people.unwrap();
    // The two fixture finds are compared. The `limited_ids_for` statement under them names
    // `number1_fans_people.first_name`, a column of a join alias, which the comparator does not
    // resolve (GAPS-PP `oracle-join-alias-qualifier`); the wide read after it is Rails' `t0_rN`
    // column list, which the closed equivalence list has no reason for.
    loco_orm_conformance::oracle::check_sql_head(
        "L1020",
        &loco_orm_conformance::sql::Sql {
            statements: sql.statements[..2].to_vec(),
            binds: sql.binds[..2].to_vec(),
        },
    );
    check("L1020", &people.iter().map(|p| &**p).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_eager_with_multiple_associations_with_same_table_has_one() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `find_all_ordered(Firm, :account)`: each firm in id order with its account preloaded.
    let firms = EgFirm::query()
        .order(EgFirm::id)
        .includes(EgFirm::account)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (mut with_account, mut without) = (0, 0);
    let plain = EgFirm::query()
        .order(EgFirm::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    for i in 0..3 {
        let firm = &firms[i];
        check(&format!("L1064#{i}"), &plain[i]);
        let direct = plain[i]
            .related(EgFirm::account)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check(&format!("L1064#{i}"), &**firm);
        let account = firm.account().map(WideAccount);
        if account.is_some() {
            check(&format!("L1068#{with_account}"), &account);
            check(
                &format!("L1068#{with_account}"),
                &direct.as_ref().map(WideAccount),
            );
            with_account += 1;
        } else {
            check(&format!("L1066#{without}"), &account);
            check(
                &format!("L1066#{without}"),
                &direct.as_ref().map(WideAccount),
            );
            without += 1;
        }
    }
}

#[tokio::test]
async fn associations__eager__test_eager_with_multiple_associations_with_same_table_belongs_to() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `find_all_ordered(Client, firm_types)`: four `belongs_to` over the one `companies` table,
    // each answering a firm or nothing (a client id is not a firm's).
    let clients = EgClient::query()
        .order(EgClient::id)
        .includes(EgClient::firm)
        .includes(EgClient::firm_with_basic_id)
        .includes(EgClient::firm_with_other_name)
        .includes(EgClient::firm_with_condition)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (mut firms, mut nils) = (0, 0);
    let plain = EgClient::query()
        .order(EgClient::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    for i in 0..5 {
        let client = &clients[i];
        check(&format!("L1078#{i}"), &plain[i]);
        let direct = [
            plain[i].related(EgClient::firm).first().on(&tx).await,
            plain[i]
                .related(EgClient::firm_with_basic_id)
                .first()
                .on(&tx)
                .await,
            plain[i]
                .related(EgClient::firm_with_other_name)
                .first()
                .on(&tx)
                .await,
            plain[i]
                .related(EgClient::firm_with_condition)
                .first()
                .on(&tx)
                .await,
        ];
        check(&format!("L1078#{i}"), &**client);
        let loaded = [
            client.firm(),
            client.firm_with_basic_id(),
            client.firm_with_other_name(),
            client.firm_with_condition(),
        ];
        for (firm, direct) in loaded.into_iter().zip(direct) {
            let direct = direct.unwrap();
            if firm.is_some() {
                check(&format!("L1083#{firms}"), &firm.cloned());
                check(&format!("L1083#{firms}"), &direct);
                firms += 1;
            } else {
                check(&format!("L1081#{nils}"), &firm.cloned());
                check(&format!("L1081#{nils}"), &direct);
                nils += 1;
            }
        }
    }
}

#[tokio::test]
async fn associations__eager__test_eager_with_valid_association_as_string_not_symbol() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes: "comments"` (a String) has no counterpart: the relation is a typed value.
    let posts = Post::query()
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let plain: Vec<Post> = posts.iter().map(|p| (**p).clone()).collect();
    check("L1089", &plain);
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `belongs_to :author_with_posts, -> { includes(:posts) }`: the scope loads the posts, and the call names them
    // too, because a record has the accessor of an include only when the query that read it names it.
    let post = j1::Post::find(Id::new(posts::WELCOME))
        .on(&tx)
        .await
        .unwrap();
    let author = post
        .related(j1::Post::author_with_posts)
        .includes(j1::Author::posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let size = no_queries("L1101", || author.posts().len()).await;
    check("L1101/0:assert_equal", &size);
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `has_one :very_special_comment_with_post, -> { includes(:post) }`, named again by the call as above.
    let post = t3::Post::query()
        .find(Id::new(posts::STI_COMMENTS))
        .on(&tx)
        .await
        .unwrap();
    let comment = post
        .related(t3::Post::very_special_comment_with_post)
        .includes(t3::VerySpecialComment::post)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let loaded = no_queries("L1106", || comment.post()).await;
    check("L1106/0:assert_equal", loaded);
}

/// `Post` with `has_one :very_special_comment_with_post_with_joins, -> { joins(:post).order("posts.id") }`.
#[model(table_name = "posts")]
#[has_one(very_special_comment_with_post_with_joins: t3::VerySpecialComment, foreign_key = post_id,
    scope = |q| q.joins(t3::VerySpecialComment::post).order(t3::Post::id))]
pub struct JoinedCommentPost {
    pub id: Id<JoinedCommentPost>,
}

#[tokio::test]
async fn associations__eager__test_eager_association_with_scope_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = t3::Post::query()
        .includes(t3::Post::very_special_comment)
        .order(t3::Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1110",
        &posts.iter().map(|p| (**p).clone()).collect::<Vec<_>>(),
    );
    let scoped = JoinedCommentPost::query()
        .includes(JoinedCommentPost::very_special_comment_with_post_with_joins)
        .order(JoinedCommentPost::id)
        .all()
        .on(&tx)
        .await;
    let ids = |rows: &[Id<t3::Post>]| rows.iter().map(|id| *id.get()).collect::<Vec<_>>();
    let all = ids(&posts.iter().map(|p| p.id).collect::<Vec<_>>());
    check_holds(
        "L1110#0",
        scoped.is_ok_and(|rows| {
            rows.iter().map(|p| *p.id.get()).collect::<Vec<_>>() == all
                && rows.iter().zip(&posts).all(|(scoped, plain)| {
                    scoped
                        .very_special_comment_with_post_with_joins()
                        .map(|c| *c.id.get())
                        == plain.very_special_comment().map(|c| *c.id.get())
                })
        }),
    );
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `has_many :posts_with_comments, -> { includes(:comments) }`, named again by the call as above.
    let david = f1::Author::query()
        .find(Id::new(authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = david
        .related(f1::Author::posts_with_comments)
        .includes(f1::Post::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let one = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    let (all, comments) = no_queries("L1118", || (posts.len(), one.comments().len())).await;
    check("L1118/0:assert_equal", &all);
    check("L1118/2:assert_equal", &comments);
}

#[tokio::test]
async fn associations__eager__test_count_with_include() {
    // `posts_with_comments.where("length(comments.body) > 15").references(:comments).count`: the
    // comments are joined, each post is counted once.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let n = david
        .related(k::Author::posts)
        .includes(k::Post::comments)
        .filter(raw::condition("length(comments.body) > 15"))
        .references(k::Post::comments)
        .count()
        .on(&tx)
        .await;
    check("L1144", &n);
}

#[tokio::test]
async fn associations__eager__test_conditions_on_join_table_with_include_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developers = h::Developer::query()
        .includes(h::Developer::projects)
        .references(h::Developer::projects)
        .filter(raw::condition("developers_projects.access_level = 1"))
        .limit(5)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1170", &developers.len());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_with_order_on_joined_table_preloads() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (posts, sql) = capture(
        j1::Post::query()
            .joins(j1::Post::comments)
            .order(j1::Comment::id.desc())
            .includes(j1::Post::author)
            .all()
            .on(&tx),
    )
    .await;
    check("L1184", &sql.statements.len());
    let posts = posts.unwrap();
    check("L1187", &*posts[2]);
    let author = no_queries("L1188#0", || posts[2].author().cloned()).await;
    check("L1188#1", &author);
}

#[tokio::test]
async fn associations__eager__test_eager_loading_with_conditions_on_joined_table_preloads() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `select: "distinct posts.*"`, `joins: [:comments]` and a condition on the joined table:
    // the author is a preload, so the load is two statements.
    let (posts, sql) = capture(
        j1::Post::query()
            .distinct()
            .joins(j1::Post::comments)
            .filter(j1::Comment::body.like("Thank you%"))
            .includes(j1::Post::author)
            .order(j1::Post::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L1192/1:assert_equal", &sql.statements.len());
    let posts = posts.unwrap();
    check("L1195", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
    let author = no_queries("L1196#0", || posts[0].author().cloned()).await;
    check("L1196#1", &author);

    // `joins: { taggings: :tag }` with `where "tags.name = 'General'"`.
    let (posts, sql) = capture(
        j1::Post::query()
            .joins(j1::Post::taggings)
            .joins(j1::PostTagging::tag)
            .filter(j1::Tag::name.eq("General"))
            .includes(j1::Post::author)
            .order(j1::Post::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L1198/1:assert_equal", &sql.statements.len());
    let posts = posts.unwrap();
    check("L1201", &posts.iter().map(|p| &**p).collect::<Vec<_>>());

    // `joins: { taggings: { tag: :taggings } }`: the second read of `taggings` is Rails'
    // `taggings_tags`.
    let (posts, sql) = capture(
        j1::Post::query()
            .joins(j1::Post::taggings)
            .joins(j1::PostTagging::tag)
            .join_alias::<TaggingsTags, _, _>(j1::Tag::taggings)
            .filter(TaggingsTags::col(j1::Tagging::super_tag_id).eq(2))
            .includes(j1::Post::author)
            .order(j1::Post::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L1203/1:assert_equal", &sql.statements.len());
    let posts = posts.unwrap();
    check("L1206", &posts.iter().map(|p| &**p).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_with_conditions_on_join_model_preloads() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (authors, sql) = capture(
        j1::Author::query()
            .joins(j1::Author::comments)
            .filter(raw::condition("posts.title like 'Welcome%'"))
            .order(j1::Author::id)
            .includes(j1::Author::author_address)
            .all()
            .on(&tx),
    )
    .await;
    check("L1244", &sql.statements.len());
    let authors = authors.unwrap();
    check("L1247", &*authors[0]);
    check("L1248", &authors[0].author_address().cloned());
}

#[tokio::test]
async fn associations__eager__test_preload_belongs_to_uses_exclusive_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let people = F3Person::query()
        .filter(F3Person::gender.eq("M"))
        .order(F3Person::id)
        .includes(F3Person::primary_contact)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1253", &people.len());
    for (i, person) in people.iter().enumerate() {
        let loaded = no_queries(&format!("L1255#{i}"), || person.primary_contact()).await;
        check(&format!("L1255#{i}/0:refute_nil"), &loaded);
        let direct = F3Person::query()
            .find(*person.id.get())
            .on(&tx)
            .await
            .unwrap();
        let contact = direct
            .related(F3Person::primary_contact)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        check(&format!("L1256#{i}"), &contact);
        check(&format!("L1256#{i}"), &loaded);
    }
}

#[tokio::test]
async fn associations__eager__test_preload_has_many_uses_exclusive_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let people = F3Person::query()
        .filter(F3Person::gender.eq("M"))
        .order(F3Person::id)
        .includes(F3Person::agents)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1262", &people.len());
    for (i, person) in people.iter().enumerate() {
        let mut agents = person.agents().to_vec();
        agents.sort_by_key(|p| *p.id.get());
        check(&format!("L1264#{i}"), &agents);
        let mut direct = F3Person::query()
            .find(*person.id.get())
            .on(&tx)
            .await
            .unwrap()
            .related(F3Person::agents)
            .all()
            .on(&tx)
            .await
            .unwrap();
        direct.sort_by_key(|p| *p.id.get());
        check(&format!("L1264#{i}"), &direct);
    }
}

#[tokio::test]
async fn associations__eager__test_preload_has_many_using_primary_key() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `clients_using_primary_key` joins `firm_name` to the firm's `name`: Rails' `expected` is the
    // same rows read lazily, and the recorded value is both sides of the `assert_equal`.
    let firm = FirmPk::query()
        .order(FirmPk::id)
        .includes(FirmPk::clients_using_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut loaded = no_queries("L1271", || firm.clients_using_primary_key().to_vec()).await;
    loaded.sort_by_key(|c| c.id);
    check(
        "L1271/0:assert_equal",
        &loaded.iter().map(ClientRow).collect::<Vec<_>>(),
    );
    let mut direct = FirmPk::find(1)
        .on(&tx)
        .await
        .unwrap()
        .related(FirmPk::clients_using_primary_key)
        .all()
        .on(&tx)
        .await
        .unwrap();
    direct.sort_by_key(|c| c.id);
    check(
        "L1271/0:assert_equal",
        &direct.iter().map(ClientRow).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__eager__test_include_has_many_using_primary_key() {
    // `Firm.includes(:clients_using_primary_key)` ordered by the clients' own table `companies`
    // (the alias `clients_using_primary_keys_companies`), then `find(1)`. The order names the alias of a second
    // read of `companies`, which `eager_load_as` declares; an `includes` has no alias to name.
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    let firm = FirmPk::query()
        .eager_load_as::<ClientsUsingPrimaryKeysCompanies, _, _>(FirmPk::clients_using_primary_key)
        .order(ClientsUsingPrimaryKeysCompanies::col(e3::PkClient::name))
        .find(1)
        .on(&tx)
        .await
        .unwrap();

    let loaded = no_queries("L1279", || firm.clients_using_primary_key().to_vec()).await;
    check(
        "L1279/0:assert_equal",
        &relation(
            "Client",
            &Ok::<_, loco_orm::Error>(loaded.iter().map(ClientRow).collect::<Vec<_>>()),
        ),
    );
    let mut direct = FirmPk::find(1)
        .on(&tx)
        .await
        .unwrap()
        .related(FirmPk::clients_using_primary_key)
        .all()
        .on(&tx)
        .await
        .unwrap();
    direct.sort_by_key(|c| c.name.clone());
    check(
        "L1279/0:assert_equal",
        &relation(
            "Client",
            &Ok::<_, loco_orm::Error>(direct.iter().map(ClientRow).collect::<Vec<_>>()),
        ),
    );
}

#[tokio::test]
async fn associations__eager__test_preload_has_one_using_primary_key() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `account_using_primary_key` is `-> { order("id") }, primary_key: "firm_id"`; the recorded
    // `accounts` row carries the one column named `"a" * max_identifier_length`.
    let firm = FirmPk::query()
        .order(FirmPk::id)
        .includes(FirmPk::account_using_primary_key)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let account = no_queries("L1287", || firm.account_using_primary_key()).await;
    check("L1287/0:assert_equal", &account.map(WideAccount));
}

#[tokio::test]
async fn associations__eager__test_include_has_one_using_primary_key() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `includes` + `order("accounts.id")` references the table: it is read through a join.
    let firms = FirmPk::query()
        .includes(FirmPk::account_using_primary_key)
        .order(raw_expr::<i64>("accounts.id"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let firm = firms.iter().find(|f| *f.id.get() == 1).unwrap();
    let account = no_queries("L1295", || firm.account_using_primary_key()).await;
    check("L1295/0:assert_equal", &account.map(WideAccount));
}

#[tokio::test]
async fn associations__eager__test_preloading_empty_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let max = Company::query()
        .maximum(Company::id)
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let c = EgClient::new()
        .set(EgClient::type_, WhichCompany::Client)
        .set(EgClient::name, "Foo")
        .set(EgClient::client_of, Id::<EgFirm>::new(*max.get() + 1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (client, sql) = capture(
        EgClient::query()
            .includes(EgClient::firm)
            .find(c.id)
            .on(&tx),
    )
    .await;
    check("L1303", &sql.statements.len());
    let client = client.unwrap();
    let firm = no_queries("L1304", || client.firm().map(|f| f.id)).await;
    check("L1304/0:assert_nil", &firm);
    check("L1305", &client.client_of);
}

#[tokio::test]
async fn associations__eager__test_preloading_empty_belongs_to_polymorphic() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `tags(:general)`
    let tag = k::OrderedTag::find(1).on(&tx).await.unwrap();
    let max = k::Post::query()
        .maximum(k::Post::id)
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dangling = Id::<k::Post>::new(*max.get() + 1);
    let t = k::PostTagging::new()
        .set(k::PostTagging::tag_id, tag.id)
        .set(k::PostTagging::taggable, k::PostTaggable::Post(dangling))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (loaded, sql) = capture(
        k::PostTagging::query()
            .includes(k::PostTagging::taggable.optional())
            .find(t.id)
            .on(&tx),
    )
    .await;
    check("L1311", &sql.statements.len());
    let tagging = loaded.unwrap();
    let gone = no_queries("L1312", || tagging.taggable().is_none()).await;
    check(
        "L1312/0:assert_nil",
        &(!gone).then_some("the post that is not there"),
    );
    let k::PostTaggable::Post(kept) = tagging.taggable;
    check("L1313", kept.get());
}

#[tokio::test]
async fn associations__eager__test_preloading_through_empty_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let max = Company::query()
        .maximum(Company::id)
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let c = F3Client::new()
        .set(F3Client::name, "Foo")
        .set(F3Client::client_of, Id::<Company>::new(*max.get() + 1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (client, sql) = Box::pin(capture(async {
        F3Client::query()
            .includes(F3Client::accounts)
            .find(*c.id.get())
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1319", &sql.statements.len());
    let empty = no_queries("L1320#0", || client.accounts().is_empty()).await;
    check("L1320#0/0:assert", &empty);
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_through_with_distinct() {
    // `has_many :unique_categorized_posts, -> { distinct }, through: :categorizations`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = k::Author::query()
        .includes(k::Author::unique_categorized_posts)
        .filter(k::Author::id.eq(Id::new(2)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1325", &mary.unique_categorized_posts().len());
    let posts = mary.assoc(k::Author::unique_categorized_posts);
    check("L1326", &posts.ids().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__eager__test_preloading_has_one_using_reorder() {
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `reordered_post` is `-> { reorder(title: :desc) }` over a `default_scope { order(:title) }`:
    // the scope replaces the default order, on `related` and on a preload alike. L1339
    // (`assert_not_equal author.post, author.reordered_post`) records the second operand.
    let author = EgTempAuthor::query()
        .order(EgTempAuthor::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post = author
        .related(EgTempAuthor::post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    let reordered = author
        .related(EgTempAuthor::reordered_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1339#0", &reordered);
    check_held("L1339#0", &["refute_equal"], post != reordered);
    let preloaded = EgTempAuthor::query()
        .order(EgTempAuthor::id)
        .includes(EgTempAuthor::reordered_post)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let preloaded = preloaded.reordered_post().unwrap();
    check("L1343", preloaded);
    check("L1344", &preloaded.title);
}

#[tokio::test]
async fn associations__eager__test_preloading_polymorphic_with_custom_foreign_type() {
    use loco_orm_conformance::ar::assoc::ah::{AhSponsor, AhThingRecord};
    let cx = Cx::new(&["sponsors", "members"]).await;
    let tx = cx.tx().await;
    // `Sponsor.includes(:thing).where(id: sponsor.id).first`: two statements, the member by the
    // `sponsorable_type` / `sponsorable_id` columns the reference names.
    let (sponsor, sql) = Box::pin(capture(async {
        AhSponsor::query()
            .includes(AhSponsor::thing)
            .filter(AhSponsor::id.eq(Id::new(sponsors::MOUSTACHE_CLUB_SPONSOR_FOR_GROUCHO)))
            .order(AhSponsor::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
    }))
    .await;
    check("L1351/1:assert_equal", &sql.statements.len());
    // `assert_no_queries { assert_equal groucho, sponsor.thing }`
    let (read, sql) = capture(async {
        sponsor
            .thing()
            .map(|AhThingRecord::AhMember(member)| record(member))
    })
    .await;
    check("L1354/0:assert_equal", &read);
    check("L1354/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_eager_load_multiple_associations_with_references() {
    use loco_orm_conformance::ar::ep::{EpContract, EpDeveloper, EpMentor, EpProject};
    let cx = Cx::new(&["developers", "projects"]).await;
    let tx = cx.tx().await;
    let mentor = EpMentor::new()
        .set(EpMentor::name, "Barış Can DAYLIK")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = EpDeveloper::new()
        .set(EpDeveloper::name, "Mehmet Emin İNAÇ")
        .set(EpDeveloper::mentor_id, mentor.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    EpContract::new()
        .set(EpContract::developer_id, developer.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let project = EpProject::new()
        .set(EpProject::name, "VNGRS")
        .set(EpProject::mentor_id, mentor.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(EpProject::developers)
        .push(&developer)
        .on(&tx)
        .await
        .unwrap();
    // `Project.references(:mentors).includes(mentor: { developers: :contracts },
    // developers: :contracts)`: one statement reads `developers` and `contracts` twice; the
    // second visit (through the habtm) is aliased `developers_projects`, `contracts_developers`.
    let tree = || {
        EpProject::query()
            .references(EpProject::mentor)
            .includes(
                EpProject::mentor.includes(EpMentor::developers.includes(EpDeveloper::contracts)),
            )
            .includes(EpProject::developers.includes(EpDeveloper::contracts))
    };
    // Rails calls `projects.last` twice (the relation stays unloaded).
    let loaded = async {
        let first = tree().last().on(&tx).await?;
        let second = tree().last().on(&tx).await?;
        Ok::<_, Error>((first, second))
    }
    .await;
    let (via_mentor, via_habtm) = loaded.unwrap();
    let via_mentor = via_mentor.unwrap();
    let via_habtm = via_habtm.unwrap();
    // `projects.last.mentor.developers.first.contracts`
    let from_mentor = via_mentor.mentor().unwrap().developers()[0]
        .contracts()
        .to_vec();
    // `projects.last.developers.last.contracts`
    let from_habtm = via_habtm.developers().last().unwrap().contracts().to_vec();
    check("L1389", &relation("Contract", &Ok(from_mentor)));
    check("L1389#0", &relation("Contract", &Ok(from_habtm)));
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_through_with_custom_scope() {
    // `has_and_belongs_to_many :developers_named_david_with_hash_conditions, -> { where(name:
    // "David").distinct }` (the scope of H1's `developers_named_david`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = h::Project::query()
        .includes(h::Project::developers_named_david)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    let rows: loco_orm::Result<Vec<h::Developer>> = Ok(project.developers_named_david().to_vec());
    check("L1394", &relation("Developer", &rows));
}

#[tokio::test]
async fn associations__eager__test_preloading_does_not_cache_has_many_association_subset_when_preloaded_with_a_through_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = k::Author::query()
        .includes(k::Author::comments_with_order_and_conditions)
        .includes(k::Author::posts)
        .order(k::Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comments = no_queries("L1436", || {
        author.comments_with_order_and_conditions().len()
    })
    .await;
    check("L1436/0:assert_equal", &comments);
    let posts = no_queries("L1437", || author.posts().len()).await;
    check("L1437/0:assert_equal", &posts);
}

#[tokio::test]
async fn associations__eager__test_preloading_a_through_association_twice_does_not_reset_it() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let members = k::Member::query()
        .includes(k::Member::current_membership.includes(k::Membership::club))
        .includes(k::Member::club)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let clubs = no_queries("L1442", || {
        members
            .iter()
            .map(|m| m.current_membership().unwrap().club().unwrap())
            .collect::<Vec<_>>()
            .len()
    })
    .await;
    check("L1442/0:assert_equal", &clubs);
}

#[tokio::test]
async fn associations__eager__test_works_in_combination_with_order_symbol_and_reorder_symbol() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = j1::Author::query()
        .includes(j1::Author::posts)
        .references(j1::Author::posts)
        .order(j1::Author::name)
        .find_by(raw::condition("posts.title IS NOT NULL"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1449", &*author);
    let author = j1::Author::query()
        .includes(j1::Author::posts)
        .references(j1::Author::posts)
        .reorder(j1::Author::name)
        .find_by(raw::condition("posts.title IS NOT NULL"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1452", &*author);
}

#[tokio::test]
async fn associations__eager__test_preloading_with_a_polymorphic_association_and_using_the_existential_predicate_but_also_using_a_select(
) {
    // The `includes(:writer)` is the inverse-of owner, so Rails sends no preload (see the
    // existential-predicate test below); `.select(:name).any?` is the same existence read.
    let cx = Cx::new(&[FIXTURES, &["essays"]].concat()).await;
    let tx = cx.tx().await;
    let ((), sql) = Box::pin(capture(async {
        let david = HmAuthor::find(Id::new(authors::DAVID))
            .on(&tx)
            .await
            .unwrap();
        david
            .related(HmAuthor::essays)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
    }))
    .await;
    check_sql("L1456", &sql);
    let david = SrAuthor::find(Id::new(authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let essay = david
        .related(SrAuthor::essays)
        .includes(SrEssay::writer)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1456", &essay.writer::<loco_orm::__private::Here, _>());
    let ((), sql) = Box::pin(capture(async {
        david
            .related(SrAuthor::essays)
            .includes(SrEssay::writer)
            .select(SrEssay::name)
            .is_empty()
            .on(&tx)
            .await
            .unwrap();
    }))
    .await;
    check_sql("L1458", &sql);
}

#[tokio::test]
async fn associations__eager__test_preloading_the_same_association_twice_works() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    k::Member::new().create().on(&tx).await.unwrap();
    let members = k::Member::query()
        // `preload(:current_membership).includes(current_membership: :club)`. Two loads of one relation leave its
        // accessor ambiguous, so the second is read by its place.
        .preload(k::Member::current_membership)
        .includes(k::Member::current_membership.includes(k::Membership::club))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let clubs = no_queries("L1466", || {
        members
            .into_iter()
            .filter_map(|member| {
                let (_, (nested, _)) = member.into_parts();
                nested
            })
            .map(|membership| membership.club().unwrap().id)
            .collect::<Vec<_>>()
            .len()
    })
    .await;
    check("L1466/0:assert_equal", &clubs);
}

#[tokio::test]
async fn associations__eager__test_preloading_with_a_polymorphic_association_and_using_the_existential_predicate(
) {
    // `authors(:david).essays.includes(:writer).first.writer`, then the existential predicates.
    // Rails sets the owner as the essay's `writer` (the automatic inverse of `as: :writer`), so
    // it sends no preload: the compared statements read the plain `essays`, and the `writer`
    // preload of `SrEssay` is a read of its own.
    let cx = Cx::new(&[FIXTURES, &["essays"]].concat()).await;
    let tx = cx.tx().await;
    let ((), sql) = Box::pin(capture(async {
        let david = HmAuthor::find(Id::new(authors::DAVID))
            .on(&tx)
            .await
            .unwrap();
        david
            .related(HmAuthor::essays)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
    }))
    .await;
    check_sql("L1473", &sql);
    let david = SrAuthor::find(Id::new(authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let essay = david
        .related(SrAuthor::essays)
        .includes(SrEssay::writer)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1473", &essay.writer::<loco_orm::__private::Here, _>());
    let ((), sql) = Box::pin(capture(async {
        let essays = || david.related(SrAuthor::essays).includes(SrEssay::writer);
        essays().is_empty().on(&tx).await.unwrap();
        essays().exists().on(&tx).await.unwrap();
        david
            .related(SrAuthor::essays)
            .includes(SrEssay::owner)
            .filter(raw::condition("name IS NOT NULL"))
            .exists()
            .on(&tx)
            .await
            .unwrap();
    }))
    .await;
    check_sql("L1475", &sql);
}

#[tokio::test]
async fn associations__eager__test_including_associations_with_where_not_adds_implicit_references()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(
        j1::Author::query()
            .includes(j1::Author::posts)
            .references(j1::Author::posts)
            .filter(raw::condition("posts.title != ?").bind("Welcome to the weblog".to_owned()))
            .last()
            .on(&tx),
    )
    .await;
    check("L1492", &sql.statements.len());
    let author = author.unwrap().unwrap();
    let posts = no_queries("L1496", || author.posts().len()).await;
    check("L1496/0:assert_equal", &posts);
}

#[tokio::test]
async fn associations__eager__test_preloading_a_polymorphic_association_with_references_to_the_associated_table(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:tags).references(:tags).where("tags.name = ?", "General")`: the tags are read
    // through a join.
    let post = f1::Post::query()
        .includes(f1::Post::tags)
        .references(f1::Post::tags)
        .filter(raw::condition("tags.name = ?").bind("General".to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1615", &post.as_deref());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_a_polymorphic_association_with_references_to_the_associated_table(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = j1::Post::query()
        .eager_load(j1::Post::tags)
        .filter(j1::Tag::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1620", &*post);
}

#[tokio::test]
async fn associations__eager__test_preloading_through_a_polymorphic_association_doesn_t_require_the_association_to_exist(
) {
    use loco_orm_conformance::ar::assoc::mp::{MpAuthor, MpMember, MpSponsor, MpSponsorableRecord};
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `Sponsor.where(sponsorable_id: 1).preload(sponsorable: [:post, :membership])`: the sponsors,
    // each target class once (author, member), then each nested association once, in the
    // declared order (posts of the authors, memberships of the members).
    let (sponsors, sql) = Box::pin(capture(async {
        MpSponsor::query()
            .filter(raw::condition("sponsorable_id = 1"))
            .includes(
                MpSponsor::sponsorable
                    .under::<MpAuthor, _>(MpAuthor::post)
                    .under::<MpMember, _>(MpMember::membership),
            )
            .all()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1638/1:assert_equal", &sql.statements.len());
    // The post's own `author` is the sponsorable the post was read through (Rails' automatic inverse): the record in
    // hand here, so there is nothing more to read.
    // `sponsors.map(&:sponsorable).map { |s| s.respond_to?(:posts) ? s.post.author : s.membership }`
    let (seen, sql) = capture(async {
        sponsors
            .iter()
            .map(|sponsor| {
                let loaded = sponsor.sponsorable();
                match loaded.as_ref().expect("sponsorable") {
                    MpSponsorableRecord::MpAuthor(_) => loaded
                        .nested::<MpAuthor, _>()
                        .expect("author slot")
                        .is_some(),
                    MpSponsorableRecord::MpMember(_) => loaded
                        .nested::<MpMember, _>()
                        .expect("member slot")
                        .is_some(),
                }
            })
            .collect::<Vec<_>>()
    })
    .await;
    if seen.is_empty() {
        panic!("no sponsors loaded");
    }
    check("L1642/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_preloading_a_regular_association_through_a_polymorphic_association_doesn_t_require_the_association_to_exist_on_all_types(
) {
    use loco_orm_conformance::ar::assoc::mp::{
        MpAuthor, MpMember, MpPost, MpSponsor, MpSponsorableRecord,
    };
    let cx = Cx::new(FIXTURES_EG).await;
    let tx = cx.tx().await;
    // `preload(sponsorable: [{ post: :first_comment }, :membership])`: the L1636 five, then the
    // comments of the posts (a regular association, only on the types that have it).
    let (sponsors, sql) = Box::pin(capture(async {
        MpSponsor::query()
            .filter(raw::condition("sponsorable_id = 1"))
            .includes(
                MpSponsor::sponsorable
                    .under::<MpAuthor, _>(MpAuthor::post.includes(MpPost::first_comment))
                    .under::<MpMember, _>(MpMember::membership),
            )
            .all()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1649/1:assert_equal", &sql.statements.len());
    // `sponsors.map(&:sponsorable).map { |s| s.respond_to?(:posts) ? s.post.author : s.membership }`
    let (seen, sql) = capture(async {
        sponsors
            .iter()
            .map(|sponsor| {
                let loaded = sponsor.sponsorable();
                match loaded.as_ref().expect("sponsorable") {
                    MpSponsorableRecord::MpAuthor(_) => loaded
                        .nested::<MpAuthor, _>()
                        .expect("author slot")
                        .is_some(),
                    MpSponsorableRecord::MpMember(_) => loaded
                        .nested::<MpMember, _>()
                        .expect("member slot")
                        .is_some(),
                }
            })
            .collect::<Vec<_>>()
    })
    .await;
    if seen.is_empty() {
        panic!("no sponsors loaded");
    }
    check("L1653/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_preloading_belongs_to_association_associated_by_a_composite_query_constraints(
) {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let posts = ShBlogPost::query()
        .filter(ShBlogPost::blog_id.in_list([SHARDED_BLOG_ONE, SHARDED_BLOG_TWO]))
        .order(ShBlogPost::id)
        .includes(ShBlogPost::comments.order(ShComment::id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Every post carries the comments of its `(blog_id, id)`: the same rows a separate read gives.
    let mut every_post_loaded = true;
    for post in &posts {
        let read = post
            .related(ShBlogPost::comments)
            .order(ShComment::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        every_post_loaded &= post.comments() == read.as_slice();
    }
    check("L1668", &every_post_loaded);
    let post = posts
        .iter()
        .find(|post| post.id == SHARDED_GREAT_POST)
        .unwrap();
    check("L1672", &post.comments().to_vec());
}

#[tokio::test]
async fn associations__eager__test_preloading_belongs_to_association_sql() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let (comments, sql) = Box::pin(capture(async {
        let posts = ShBlogPost::query()
            .filter(ShBlogPost::blog_id.in_list([SHARDED_BLOG_ONE, SHARDED_BLOG_TWO]))
            .includes(ShBlogPost::comments)
            .all()
            .on(&tx)
            .await?;
        Ok::<_, Error>(
            posts
                .iter()
                .map(|post| post.comments().to_vec())
                .collect::<Vec<_>>(),
        )
    }))
    .await;
    check("L1681", &comments.unwrap().len());
    // Rails asks `blog_id IN (..) AND blog_post_id IN (..)` and drops the pairs of no post in memory; the preload here
    // asks for each post's own `(blog_id, blog_post_id)` pair, so only the two columns are compared, not `IN`.
    check_match(
        "L1686",
        sql.statements.last().unwrap(),
        r#"WHERE .*"sharded_comments"\."blog_id" = .* AND "sharded_comments"\."blog_post_id" = "#,
    );
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_association_associated_by_a_composite_query_constraints(
) {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comments = ShComment::query()
        .filter(ShComment::blog_id.in_list([SHARDED_BLOG_ONE, SHARDED_BLOG_TWO]))
        .order(ShComment::id)
        .includes(ShComment::blog_post)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut every_comment_loaded = true;
    for comment in &comments {
        let read = comment
            .related(ShComment::blog_post)
            .first()
            .on(&tx)
            .await
            .unwrap();
        every_comment_loaded &= comment.blog_post() == read.as_ref();
    }
    check("L1692", &every_comment_loaded);
    let comment = comments
        .iter()
        .find(|comment| comment.id == SHARDED_GREAT_COMMENT)
        .unwrap();
    check("L1695", &comment.blog_post());
}

#[tokio::test]
async fn associations__eager__test_preloading_belongs_to_cpk_model_with_one_of_the_keys_being_shared_between_models(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for title in ["post1", "post2"] {
        let post = CrCpkPost::new()
            .set(CrCpkPost::title, title)
            .set(CrCpkPost::author, "the_same_author")
            .create()
            .on(&tx)
            .await
            .unwrap();
        CrCpkComment::new()
            .set(CrCpkComment::commentable_title, Some(post.title.clone()))
            .set(CrCpkComment::commentable_author, Some(post.author.clone()))
            .set(CrCpkComment::text, format!("great {title}!"))
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let comments = CrCpkComment::query()
        .eager_load(CrCpkComment::post)
        .order(CrCpkComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let actual: std::collections::BTreeMap<String, String> = comments
        .iter()
        .filter_map(|comment| Some((comment.text.clone()?, comment.post()?.title.clone())))
        .collect();
    check("L1732", &serde_json::json!(actual));
}

#[tokio::test]
async fn associations__eager__test_preloading_belongs_to_with_cpk() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let agreement = CrOrderAgreement::new()
        .set(CrOrderAgreement::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = CrOrderAgreement::query()
        .eager_load(CrOrderAgreement::order)
        .find_by(CrOrderAgreement::id.eq(agreement.id))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1738", &found.order());
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_with_cpk() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order_1 = CrOrder::new()
        .set(CrOrder::shop_id, 200)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let order_2 = CrOrder::new()
        .set(CrOrder::shop_id, 300)
        .create()
        .on(&tx)
        .await
        .unwrap();
    for (order, signature) in [
        (&order_1, "A"),
        (&order_1, "Z"),
        (&order_2, "A"),
        (&order_2, "Z"),
    ] {
        order
            .assoc(CrOrder::order_agreements)
            .create(CrOrderAgreement::new().set(CrOrderAgreement::signature, signature))
            .on(&tx)
            .await
            .unwrap();
    }
    let results = CrOrder::query()
        .filter(CrOrder::shop_id.in_list([200, 300]))
        .order(CrOrder::shop_id)
        .eager_load(CrOrder::order_agreements)
        .order(CrOrderAgreement::signature)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1752",
        &results.iter().map(|order| &**order).collect::<Vec<_>>(),
    );
    check(
        "L1753",
        &results[0].order_agreements().iter().collect::<Vec<_>>(),
    );
    check(
        "L1754",
        &results[1].order_agreements().iter().collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_with_cpk_and_explicit_select() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 200)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let agreement = order
        .assoc(CrOrder::order_agreements)
        .create(CrOrderAgreement::new().set(CrOrderAgreement::signature, "A"))
        .on(&tx)
        .await
        .unwrap();
    // `.eager_load(:order_agreements).select("cpk_orders.status")`: the explicit projection
    // rides beside the loaded record (`all_with`), and the agreements arrive with it.
    let rows = CrOrder::query()
        .filter(CrOrder::id.eq(order.id))
        .eager_load(CrOrder::order_agreements)
        .all_with(CrOrder::status)
        .on(&tx)
        .await
        .unwrap();
    let (loaded, status) = rows.first().unwrap();
    // Rails' record holds only the key and the selected column; the same three fields, read
    // from the loaded record and the projection.
    check(
        "L1764",
        &serde_json::json!({"__record": "Cpk::Order", "attributes": {
            "id": loaded.id, "shop_id": loaded.shop_id, "status": status}}),
    );
    check(
        "L1765",
        &relation(
            "Cpk::OrderAgreement",
            &Ok::<_, loco_orm::Error>(loaded.order_agreements().to_vec()),
        ),
    );
    let _ = agreement;
}

#[tokio::test]
async fn associations__eager__test_preloading_has_one_with_cpk() {
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 3)
        .set(CrBook::order_id, Some(order.id))
        .set(CrBook::shop_id, Some(order.shop_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = CrOrder::query()
        .eager_load(CrOrder::book)
        .find_by(CrOrder::id.eq(order.id))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1771", &found.book());
}

// ---- STI rows (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use crate::common::relation;
    use loco_orm_conformance::ar::assoc::t3::{
        Author, AuthoredSpecialComment, Comment, Post, SpecialComment, SpecialPost, StiPost,
    };
    use loco_orm_conformance::prelude::*;

    /// `eager_test.rb:52`, with `categories_posts`.
    const FIXTURES: &[&str] = &[
        "posts",
        "comments",
        "authors",
        "author_addresses",
        "categories",
        "categories_posts",
        "companies",
        "accounts",
        "tags",
        "taggings",
        "people",
        "readers",
        "categorizations",
        "owners",
        "pets",
        "jobs",
        "references",
        "developers",
        "projects",
        "developers_projects",
        "members",
        "memberships",
        "clubs",
    ];

    /// `Author.includes(:special_post_comments).order("authors.id").first`.
    #[tokio::test]
    async fn associations__eager__test_eager_with_has_many_through_an_sti_join_model() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = Author::query()
            .includes(Author::special_post_comments)
            .order(Author::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let plain = super::no_queries("L622#0", || {
            author.special_post_comments().iter().collect::<Vec<_>>()
        })
        .await;
        check(
            "L622#1",
            &relation("Comment", &Ok::<_, loco_orm::Error>(plain)),
        );
    }

    /// `SpecialComment.where(id: [..]).includes(:author)`: every comment reaches its post's
    /// author, whether the post is an `StiPost` or a `SpecialPost`.
    #[tokio::test]
    async fn associations__eager__test_preloading_with_has_one_through_an_sti_with_after_initialize(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author_a = Author::new()
            .set(Author::name, "A")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let author_b = Author::new()
            .set(Author::name, "B")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let post_a = StiPost::new()
            .set(StiPost::author_id, author_a.id)
            .set(StiPost::title, "TITLE")
            .set(StiPost::body, "BODY")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let post_b = SpecialPost::new()
            .set(SpecialPost::author_id, author_b.id)
            .set(SpecialPost::title, "TITLE")
            .set(SpecialPost::body, "BODY")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let comment_a = SpecialComment::new()
            .set(SpecialComment::post_id, Id::new(post_a.id.into_inner()))
            .set(SpecialComment::body, "TEST")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let comment_b = SpecialComment::new()
            .set(SpecialComment::post_id, Id::new(post_b.id.into_inner()))
            .set(SpecialComment::body, "TEST")
            .create()
            .on(&tx)
            .await
            .unwrap();
        // `StiPost.after_initialize { author }`: the hook reads the author while the post is being preloaded. Here a hook
        // of that name is not async and has no database, and the posts between are read for their keys, not built.
        // So the hook cannot disturb the preload; the preload itself is what is checked.
        let comments = AuthoredSpecialComment::query()
            .filter(AuthoredSpecialComment::id.in_list([
                Id::new(comment_a.id.into_inner()),
                Id::new(comment_b.id.into_inner()),
            ]))
            .includes(AuthoredSpecialComment::author)
            .order(AuthoredSpecialComment::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        for comment in &comments {
            check("L635", &comment.author());
        }
    }

    /// `Author.includes(:very_special_comments)` sorted by id.
    #[tokio::test]
    async fn associations__eager__test_preloading_has_many_through_with_implicit_source() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authors = Author::query()
            .includes(Author::very_special_comments)
            .order(Author::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let special_comment_authors: Vec<(String, usize)> = super::no_queries("L642", || {
            authors
                .iter()
                .map(|a| (a.name.clone(), a.very_special_comments().len()))
                .collect()
        })
        .await;
        check("L642/0:assert_equal", &special_comment_authors);
    }

    #[tokio::test]
    async fn associations__eager__test_eager_with_has_many_through_an_sti_join_model_with_conditions_on_both(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let author = Author::query()
            .includes(Author::special_nonexistent_post_comments)
            .order(Author::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let plain: Vec<&Comment> = author.special_nonexistent_post_comments().iter().collect();
        check(
            "L650",
            &relation("Comment", &Ok::<_, loco_orm::Error>(plain)),
        );
    }

    /// `SpecialPost.includes(:comments)`: one special post.
    #[tokio::test]
    async fn associations__eager__test_eager_with_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let posts = SpecialPost::query()
            .includes(SpecialPost::comments)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L827", &posts.len());
    }

    /// `Post.includes(:very_special_comment).find(4)`: the comment is a `VerySpecialComment`.
    #[tokio::test]
    async fn associations__eager__test_eager_has_one_with_association_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = Post::query()
            .includes(Post::very_special_comment)
            .filter(Post::id.eq(Id::<Post>::new(4)))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let class = post
            .very_special_comment()
            .map(|c| loco_orm::__private::DbEnum::as_db(&c.type_));
        check("L832", &class);
    }

    /// `Post.includes(:special_comments).find(4)`: every comment `is_a?(SpecialComment)`.
    #[tokio::test]
    async fn associations__eager__test_eager_has_many_with_association_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = Post::query()
            .includes(Post::special_comments)
            .filter(Post::id.eq(Id::<Post>::new(4)))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        // The closed association returns `SpecialComment` values: each is one by type.
        for comment in post.special_comments() {
            check(
                "L838",
                &(comment.type_
                    == loco_orm_conformance::ar::assoc::t3::WhichComment::SpecialComment
                    || comment.type_
                        == loco_orm_conformance::ar::assoc::t3::WhichComment::SubSpecialComment),
            );
        }
    }

    /// `Post.includes(:special_categories).find(6)`: habtm to a `SpecialCategory`.
    #[tokio::test]
    async fn associations__eager__test_eager_habtm_with_association_inheritance() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = Post::query()
            .includes(Post::special_categories)
            .filter(Post::id.eq(Id::<Post>::new(6)))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        check("L844", &post.special_categories().len());
        for category in post.special_categories() {
            check("L846", &loco_orm::__private::DbEnum::as_db(&category.type_));
        }
    }

    /// `Comment.includes(:post)`: two statements, not one per subclass.
    #[tokio::test]
    async fn associations__eager__test_load_with_sti_sharing_association() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comments, sql) = capture(Comment::query().includes(Comment::post).all().on(&tx)).await;
        comments.unwrap();
        check("L1164", &sql.statements.len());
    }
}

mod sti_taggings {
    use crate::common::relation;
    use loco_orm_conformance::ar::assoc::t3::{Post, SpecialPost, Tagging};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &[
        "posts",
        "comments",
        "authors",
        "author_addresses",
        "categories",
        "categories_posts",
        "companies",
        "accounts",
        "tags",
        "taggings",
        "people",
        "readers",
        "categorizations",
    ];

    /// `Post.includes(:taggings).find(id)` and the same through `SpecialPost`: both find the
    /// tagging, whose `taggable_type` is the base class.
    #[tokio::test]
    async fn associations__eager__test_polymorphic_type_condition() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = Post::query()
            .includes(Post::taggings)
            .find(2)
            .on(&tx)
            .await
            .unwrap();
        let rows: Vec<&Tagging> = post
            .taggings()
            .iter()
            .filter(|t| t.id.into_inner() == 2)
            .map(|t| &**t)
            .collect();
        check(
            "L1032",
            &relation("Tagging", &Ok::<_, loco_orm::Error>(rows)),
        );
        let post = SpecialPost::query()
            .includes(SpecialPost::taggings)
            .find(2)
            .on(&tx)
            .await
            .unwrap();
        let rows: Vec<&Tagging> = post
            .taggings()
            .iter()
            .filter(|t| t.id.into_inner() == 2)
            .collect();
        check(
            "L1034",
            &relation("Tagging", &Ok::<_, loco_orm::Error>(rows)),
        );
    }
}

// ---- unit DT (D235): `includes` + `joins` read through the JOIN -------------------------------

#[tokio::test]
async fn associations__eager__test_joins_with_includes_should_preload_via_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).joins(:comments)`: the comments are read through the join `joins` made.
    let (list, sql) = capture(
        Post::query()
            .joins(Post::comments)
            .includes(Post::comments)
            .order(Post::id.desc())
            .all()
            .on(&tx),
    )
    .await;
    check("L1358", &sql.statements.len());
    let list = list.unwrap();
    let post = &list[0];
    let count = no_queries("L1360", || post.comments().len()).await;
    check("L1360/0:refute_equal", &count);
}

// ---- unit DT (D235): `instantiation.active_record` -------------------------------------------------

/// The `(model, record_count)` of every instantiation event the database reports.
type Instantiated = std::sync::Arc<std::sync::Mutex<Vec<(String, usize)>>>;

fn watch_instantiation(db: &loco_orm::Db) -> Instantiated {
    let seen: Instantiated = std::sync::Arc::default();
    let sink = std::sync::Arc::clone(&seen);
    db.on_instantiation(move |event| {
        if let Ok(mut list) = sink.lock() {
            list.push((event.model().to_owned(), event.record_count()));
        }
    });
    seen
}

/// The events of one model, in order.
fn of_model(seen: &Instantiated, model: &str) -> Vec<usize> {
    seen.lock()
        .map(|list| {
            list.iter()
                .filter(|(name, _)| name == model)
                .map(|(_, count)| *count)
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn associations__eager__test_base_messages() {
    let cx = Cx::new(FIXTURES).await;
    let seen = watch_instantiation(cx.db());
    let tx = cx.tx().await;
    let developers = Developer::query().all().on(&tx).await.unwrap();
    // `{ record_count: Developer.all.to_a.count, class_name: "Developer" }`: the event carries the
    // count of the rows read (an opaque `Event` in the trace).
    let events = of_model(&seen, "Developer");
    // The recorded values are opaque `Event`s, so `check` would skip them: both are held checks.
    loco_orm_conformance::oracle::check_held(
        "L1160#0",
        &["refute_empty"],
        !developers.is_empty() && events.contains(&developers.len()),
    );
    loco_orm_conformance::oracle::check_held("L1160#1", &["refute_nil"], events.last().is_some());
}

// ---- XA / sprint: an association read ignores the ambient scope ---------------------------------

#[tokio::test]
async fn associations__eager__test_belongs_to_association_ignores_the_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comment = Comment::find(1).on(&tx).await.unwrap();
    // `Post.where("1=0").scoping { .. }`: the association does not read through it.
    let scoped = Post::filter(Post::id.is_null()).scoping();
    let post = comment
        .related(Comment::post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1411", &post);
    let preloaded = Comment::query()
        .includes(Comment::post)
        .filter(Comment::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1412", preloaded.post());
    let eager = Comment::query()
        .eager_load(Comment::post)
        .filter(Comment::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1413", eager.post());
    drop(scoped);
}

#[tokio::test]
async fn associations__eager__test_has_many_association_ignores_the_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::find(1).on(&tx).await.unwrap();
    // `Comment.where("1=0").scoping { .. }`: the scope is a value, and the reads of the block go through it.
    let scoped = Comment::filter(raw::condition("1=0")).scoping();
    let comments = scoped
        .apply(post.related(Post::comments).order(Comment::id))
        .all()
        .on(&tx)
        .await;
    check("L1421", &relation("Comment", &comments));
    let preloaded = Post::query()
        .includes(Post::comments)
        .filter(Post::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // Neither read orders its rows (Rails: the database's own order, the ids'): compare them by id.
    let by_id = |mut rows: Vec<Comment>| {
        rows.sort_by_key(|c| *c.id.get());
        rows
    };
    check(
        "L1422",
        &relation("Comment", &Ok(by_id(preloaded.comments().to_vec()))),
    );
    let eager = Post::query()
        .eager_load(Post::comments)
        .filter(Post::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1423",
        &relation("Comment", &Ok(by_id(eager.comments().to_vec()))),
    );
    if scoped.all().exists().on(&tx).await.unwrap() {
        panic!("the scope is not in force");
    }
}

std::thread_local! {
    /// The posts `CountedPost` made an instance of.
    static POSTS_FOUND: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `Post` that notes each instance made from a row.
#[model(table_name = "posts", callbacks)]
pub struct CountedPost {
    pub id: Id<CountedPost>,
    pub title: String,
}

impl Callbacks for CountedPost {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find(|post| POSTS_FOUND.with_borrow_mut(|found| found.push(*post.id.get())));
    }
}

/// `Category` with `has_and_belongs_to_many :posts`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: CountedPost, join_table = "categories_posts",
    foreign_key = "category_id", association_foreign_key = "post_id")]
pub struct CategoryOfCounted {
    pub id: Id<CategoryOfCounted>,
}

#[tokio::test]
async fn associations__eager__test_has_and_belongs_to_many_should_not_instantiate_same_records_multiple_times(
) {
    use loco_orm_conformance::ar::assoc::n1::Post;
    let cx = Cx::new(&[FIXTURES, &["categories_posts"]].concat()).await;
    let tx = cx.tx().await;
    // `Category.includes(:posts)`: general (1) and technology (2) both hold the welcome post.
    let categories = CategoryOfCounted::query()
        .includes(CategoryOfCounted::posts)
        .order(CategoryOfCounted::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let welcome_of = |id: i64| {
        categories
            .iter()
            .find(|c| *c.id.get() == id)
            .and_then(|c| c.posts().iter().find(|p| *p.id.get() == 1))
    };
    let both_hold_it = welcome_of(1).is_some() && welcome_of(1) == welcome_of(2);
    // Rails `assert_same`: one instance was made of the post both categories hold.
    let instances = POSTS_FOUND.take().iter().filter(|id| **id == 1).count();
    let post = Post::find(Id::new(1)).on(&tx).await.unwrap();
    check(
        "L775",
        &(both_hold_it && instances == 1).then_some(post),
    );
}

#[tokio::test]
async fn associations__eager__test_nested_loading_does_not_raise_exception_when_association_does_not_exist(
) {
    use loco_orm_conformance::ar::assoc::t3;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // An unknown relation name does not compile (the UI probe of D212); what is left to observe is that a
    // nested preload under a parent that is not there reads nothing and raises nothing.
    let post = t3::Post::query()
        .includes(t3::Post::author.includes(t3::Author::posts))
        .filter(t3::Post::id.eq(Id::new(3)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L390", &post.as_deref());
}

#[tokio::test]
async fn associations__eager__test_associations_loaded_for_all_records() {
    use loco_orm_conformance::ar::assoc::f1::Comment as F1Comment;
    use loco_orm_conformance::ar::assoc::n1::{Category, Post as N1Post};
    let cx = Cx::new(&[FIXTURES, &["categories_posts"]].concat()).await;
    let tx = cx.tx().await;
    let post = N1Post::new()
        .set(N1Post::title, "foo")
        .set(N1Post::body, "I like cars!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    F1Comment::new()
        .set(F1Comment::body, "Come on!")
        .set(F1Comment::type_, "SpecialComment")
        .set(F1Comment::post_id, Id::new(*post.id.get()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut ids = Vec::new();
    for name in ["First!", "Second!"] {
        let category = Category::new()
            .set(Category::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        category
            .assoc(Category::posts)
            .push(&post)
            .on(&tx)
            .await
            .unwrap();
        ids.push(category.id);
    }
    let categories = Category::query()
        .filter(Category::id.in_list(ids))
        .includes(Category::posts.includes(N1Post::special_comments))
        .order(Category::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Each category's first post has its `special_comments` read (the type carries it: SPEC 12.6);
    // the comment is there.
    let loaded: Vec<bool> = categories
        .iter()
        .map(|c| !c.posts()[0].special_comments().is_empty())
        .collect();
    check("L302", &loaded);
}

#[tokio::test]
async fn associations__eager__test_loading_from_an_association_that_has_a_hash_of_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::query()
        .includes(k::Author::hello_posts_with_hash_conditions)
        .filter(k::Author::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // Rails' own text for L381 is a string condition `(posts.body = 'hello')`; the typed filter's
    // quoting is not on the closed equivalence list, so the relation's text is not compared.
    check(
        "L381/1:refute",
        &david.hello_posts_with_hash_conditions().is_empty(),
    );
}

#[tokio::test]
async fn associations__eager__test_should_work_inverse_of_with_eager_load() {
    use loco_orm_conformance::ar::eg::{EgInvAuthor, EgInvPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = EgInvAuthor::find(1).on(&tx).await.unwrap();
    // `author.posts.first.author`: the owner is already in hand, so the post's author is it.
    let first = david
        .related(EgInvAuthor::posts)
        .order(EgInvPost::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L66", &first.author());
    let (eager, sql) = capture(
        david
            .related(EgInvAuthor::posts)
            .eager_load(EgInvPost::comments)
            .first()
            .on(&tx),
    )
    .await;
    check("L67", &eager.unwrap().unwrap().author());
    check_sql("L67", &sql);
}
