//! `associations/has_many_through_associations_test.rb` rows taken over in the sprint (unit XN, D1970).
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::c2::CPost;
use loco_orm_conformance::ar::assoc::t1::hmt::{Person, Post};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

const FIXTURES: &[&str] = &[
    "posts",
    "readers",
    "people",
    "comments",
    "authors",
    "categories",
    "taggings",
    "tags",
    "owners",
    "pets",
    "toys",
    "jobs",
    "references",
    "companies",
    "members",
    "author_addresses",
    "subscribers",
    "books",
    "subscriptions",
    "developers",
    "categorizations",
    "essays",
    "clubs",
    "memberships",
    "organizations",
];

#[tokio::test]
async fn associations__has_many_through_associations__test_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person = Person.new; post = Post.new; person.posts << post; assert_includes person.posts, post`
    let graph = Graph::create(Person::new()).through(Person::posts, Post::new());
    let drafts = crate::common::drafts_of(
        &graph.targets(Person::posts),
        &Post::query().build(Post::new()),
        &tx,
    )
    .await;
    loco_orm_conformance::oracle::check_member("L225", &drafts);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_uses_the_through_model_to_create_transactions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CPost::find(2).on(&tx).await.unwrap();
    let david = Person::find(1).on(&tx).await.unwrap();
    let michael = Person::find(2).on(&tx).await.unwrap();
    // `post.people = [person, other_person]`: one transaction. Rails asks the join model for it; a model here has no
    // transaction of its own, so which one opens it is not checked.
    let (done, _sql, control) =
        capture_counted(post.assoc(CPost::people).replace(&[david, michael]).on(&tx)).await;
    done.unwrap();
    check("L937", &i64::try_from(control / 2).unwrap());
}

// ---- a post whose author is set but not saved: through reads over the author (`Post.new.author = mary`) ----------------

#[model(table_name = "authors")]
#[has_many(books: XtBook, foreign_key = author_id)]
#[has_many(subscriptions: XtSubscription, through = books, source = subscriptions)]
pub struct XtAuthor {
    pub id: Id<XtAuthor>,
    pub name: String,
}

#[model(table_name = "books")]
#[has_many(subscriptions: XtSubscription, foreign_key = book_id)]
pub struct XtBook {
    pub id: Id<XtBook>,
    pub author_id: Option<Id<XtAuthor>>,
    pub name: Option<String>,
}

#[model(table_name = "subscriptions")]
pub struct XtSubscription {
    pub id: Id<XtSubscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<XtBook>>,
}
loco_orm_conformance::ser_model!(XtSubscription);

/// `Post` with `has_many :subscriptions, through: :author` (an author with `has_many :subscriptions, through: :books`).
#[model(table_name = "posts")]
#[belongs_to(author: XtAuthor)]
#[has_many(subscriptions: XtSubscription, through = author, source = subscriptions)]
pub struct XtPost {
    pub id: Id<XtPost>,
    pub author_id: Option<Id<XtAuthor>>,
    pub title: String,
    pub body: String,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_single_has_many_through_association_with_unpersisted_parent_instance(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `post = ..new`: one post, not stored, that is given one author and then the other.
    let mut post = XtPost::new();
    for (author, name, first, key) in [
        (
            2_i64,
            "essays on single has many through associations 1",
            0_u64,
            "L1605",
        ),
        (
            3,
            "essays on single has many through associations 2",
            1,
            "L1612",
        ),
    ] {
        let author = XtAuthor::find(author).on(&tx).await.unwrap();
        // `post.author = author`.
        post = post.set(XtPost::author_id, Some(author.id));
        let book = XtBook::new()
            .set(XtBook::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let book = author
            .assoc(XtAuthor::books)
            .push(&book)
            .on(&tx)
            .await
            .unwrap();
        let subscription = XtSubscription::query()
            .order(XtSubscription::id)
            .offset(first)
            .limit(1)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        book.assoc(XtBook::subscriptions)
            .push(&subscription)
            .on(&tx)
            .await
            .unwrap();
        let read = post
            .clone()
            .related(XtPost::subscriptions)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check(key, &read);
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_has_many_through_with_conditions_should_not_preload(
) {
    use loco_orm_conformance::ar::ij::TaggedPost;
    use loco_orm_conformance::sql::capture;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    loco_orm::raw::execute(
        "INSERT INTO taggings (tag_id, taggable_type, taggable_id) VALUES (2, 'Post', 1)",
    )
    .run()
    .on(&tx)
    .await
    .unwrap();
    let welcome = TaggedPost::find(1).on(&tx).await.unwrap();
    // `posts(:welcome).misc_tag_ids`: one read of the keys, no preload statement behind it.
    let (ids, sql) = capture(welcome.related(TaggedPost::misc_tags).ids().on(&tx)).await;
    ids.unwrap();
    check("L903", &i64::try_from(sql.statements.len() - 1).unwrap());
}

// ---- built records through a graph: `person.references.build.build_job`, `author.posts.build.comments.build` ---------

#[tokio::test]
async fn associations__has_many_through_associations__test_include_method_in_association_through_should_return_true_for_instance_added_with_build(
) {
    use loco_orm_conformance::ar::assoc::t1::hmt::{Job, Reference};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person = Person.new; reference = person.references.build; job = reference.build_job; person.jobs.include?(job)`
    let graph = Graph::create(Person::new()).has_many(
        Person::references,
        Graph::create(Reference::new()).belongs_to(Reference::job, Job::new()),
    );
    let drafts = crate::common::drafts_of(
        &graph.through_targets(Person::jobs),
        &Job::query().build(Job::new()),
        &tx,
    )
    .await;
    loco_orm_conformance::oracle::check_member("L1092", &drafts);
}

#[model(table_name = "authors")]
#[has_many(posts: XtAPost, foreign_key = author_id)]
#[has_many(comments: XtAComment, through = posts, source = comments)]
pub struct XtAAuthor {
    pub id: Id<XtAAuthor>,
    pub name: String,
}

#[model(table_name = "posts")]
#[has_many(comments: XtAComment, foreign_key = post_id)]
pub struct XtAPost {
    pub id: Id<XtAPost>,
    pub author_id: Option<Id<XtAAuthor>>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "comments")]
pub struct XtAComment {
    pub id: Id<XtAComment>,
    pub post_id: Option<Id<XtAPost>>,
    pub body: Option<String>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_include_method_in_association_through_should_return_true_for_instance_added_with_nested_builds(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `author = Author.new; post = author.posts.build; comment = post.comments.build; author.comments.include?(comment)`
    let graph = Graph::create(XtAAuthor::new()).has_many(
        XtAAuthor::posts,
        Graph::create(XtAPost::new()).has_many(XtAPost::comments, XtAComment::new()),
    );
    let drafts = crate::common::drafts_of(
        &graph.through_targets(XtAAuthor::comments),
        &XtAComment::query().build(XtAComment::new()),
        &tx,
    )
    .await;
    loco_orm_conformance::oracle::check_member("L1099", &drafts);
}

// ---- `organization.posts.build` through a has_one author ----------------------------------------------------------

#[model(table_name = "organizations")]
#[has_one(author: XtOrgAuthor, foreign_key = organization_id, primary_key = name)]
#[has_many(posts: XtAPost, through = author, source = posts)]
pub struct XtOrg {
    pub id: Id<XtOrg>,
    pub name: Option<String>,
}

#[model(table_name = "authors")]
#[has_many(posts: XtAPost, foreign_key = author_id)]
pub struct XtOrgAuthor {
    pub id: Id<XtOrgAuthor>,
    pub name: String,
    pub organization_id: Option<String>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_for_has_many_through_association()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let nsa = XtOrg::filter(XtOrg::name.eq("No Such Agency"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let author = nsa
        .related(XtOrg::author)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let direct = author.assoc(XtOrgAuthor::posts).build(XtAPost::new());
    let through = nsa
        .assoc(XtOrg::posts)
        .build_through(XtAPost::new())
        .on(&tx)
        .await
        .unwrap();
    let built = through.get(XtAPost::author_id);
    let same = direct.get(XtAPost::author_id) == built;
    check("L1467", &same.then_some(built));
}

/// `Post` with `has_many :books, through: :author` and `has_many :subscriptions, through: :books` (a through of a through).
#[model(table_name = "posts")]
#[belongs_to(author: XtAuthor)]
#[has_many(books: XtBook, through = author, source = books)]
#[has_many(subscriptions: XtSubscription, through = books, source = subscriptions)]
pub struct XtNestedPost {
    pub id: Id<XtNestedPost>,
    pub author_id: Option<Id<XtAuthor>>,
    pub title: String,
    pub body: String,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_nested_has_many_through_association_with_unpersisted_parent_instance(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `post = ..new`: one post, not stored, that is given one author and then the other.
    let mut post = XtNestedPost::new();
    for (author, name, first, key) in [
        (
            2_i64,
            "essays on nested has many through associations 1",
            0_u64,
            "L1628",
        ),
        (
            3,
            "essays on nested has many through associations 2",
            1,
            "L1635",
        ),
    ] {
        let author = XtAuthor::find(author).on(&tx).await.unwrap();
        // `post.author = author`.
        post = post.set(XtNestedPost::author_id, Some(author.id));
        let book = XtBook::new()
            .set(XtBook::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let book = author
            .assoc(XtAuthor::books)
            .push(&book)
            .on(&tx)
            .await
            .unwrap();
        let subscription = XtSubscription::query()
            .order(XtSubscription::id)
            .offset(first)
            .limit(1)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        book.assoc(XtBook::subscriptions)
            .push(&subscription)
            .on(&tx)
            .await
            .unwrap();
        let read = post
            .clone()
            .related(XtNestedPost::subscriptions)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check(key, &read);
    }
}

// ---- one new member reached from two owners (`club.simple_members.build`, `program.members << member`) ---------------

#[model(table_name = "clubs")]
#[has_many(program_offerings: XtOffering, foreign_key = club_id)]
#[has_many(programs: XtProgram, through = program_offerings, source = program)]
#[has_many(simple_memberships: XtMembership, foreign_key = club_id)]
#[has_many(simple_members: XtMember, through = simple_memberships, source = simple_member)]
pub struct XtClub {
    pub id: Id<XtClub>,
    pub name: Option<String>,
}

#[model(table_name = "members")]
pub struct XtMember {
    pub id: Id<XtMember>,
    pub name: Option<String>,
}

#[model(table_name = "memberships")]
#[belongs_to(club: XtClub)]
#[belongs_to(simple_member: XtMember, foreign_key = member_id)]
pub struct XtMembership {
    pub id: Id<XtMembership>,
    pub club_id: Option<Id<XtClub>>,
    pub member_id: Option<Id<XtMember>>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

#[model(table_name = "program_offerings")]
#[belongs_to(club: XtClub)]
#[belongs_to(program: XtProgram)]
pub struct XtOffering {
    pub id: Id<XtOffering>,
    pub club_id: Option<Id<XtClub>>,
    pub program_id: Option<Id<XtProgram>>,
}

#[model(table_name = "programs")]
#[has_many(enrollments: XtEnrollment, foreign_key = program_id)]
#[has_many(members: XtMember, through = enrollments, source = member)]
pub struct XtProgram {
    pub id: Id<XtProgram>,
    pub name: Option<String>,
}

#[model(table_name = "enrollments")]
#[belongs_to(program: XtProgram)]
#[belongs_to(member: XtMember)]
pub struct XtEnrollment {
    pub id: Id<XtEnrollment>,
    pub program_id: Option<Id<XtProgram>>,
    pub member_id: Option<Id<XtMember>>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_from_same_parent_to_same_child_creates_join_models(
) {
    use loco_orm::Shared;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The one new member goes into the club's simple members and into the program's members; the program goes into the club's programs.
    let member = Shared::new(XtMember::new().set(XtMember::name, "Jane Doe"));
    let club = Graph::create(XtClub::new().set(XtClub::name, "Awesome Rails Club"))
        .through(
            XtClub::programs,
            Graph::create(XtProgram::new().set(XtProgram::name, "Learn Ruby on Rails"))
                .through(XtProgram::members, member.clone()),
        )
        .through(XtClub::simple_members, member)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let program = club
        .related(XtClub::programs)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1589",
        &program
            .related(XtProgram::enrollments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1590",
        &club
            .related(XtClub::simple_memberships)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[model(table_name = "ratings")]
#[belongs_to(comment: XtAComment)]
pub struct XtRating {
    pub id: Id<XtRating>,
    pub comment_id: Option<Id<XtAComment>>,
    pub value: Option<i32>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_merge_join_association_with_has_many_through_association_proxy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = XtAAuthor::find(2).on(&tx).await.unwrap();
    // `author.comments.ratings`: the ratings of the comments the author reaches through posts.
    let ratings = XtRating::query()
        .joins(XtRating::comment)
        .merge_joined(mary.related(XtAAuthor::comments));
    loco_orm_conformance::oracle::check_relation_sql(
        "L958",
        &loco_orm_conformance::sql::Sql::of(&ratings, tx.dialect()),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_is_affected_by_unscoping()
{
    use loco_orm_conformance::ar::assoc::h4::{HFirstAuthor, HFirstPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HFirstAuthor::find(1).on(&tx).await.unwrap();
    // `FirstPost.unscoped { author.comments_on_first_posts }` reads every comment of the author's posts, as `author.comments` does.
    let mut comments = david
        .related(HFirstAuthor::comments_on_first_posts)
        .unscope_default_of::<HFirstPost>()
        .all()
        .on(&tx)
        .await
        .unwrap();
    comments.sort_by_key(|c| c.id);
    check("L1537", &comments);
}

// ---- `Author.joins({ comments_for_first_author: :post }, "inner join posts posts_alias on ..").eager_load(:categories)` ----

loco_orm::alias!(
    /// Rails' `posts_comments_2`: the second read of `posts` under `comments_for_first_author`.
    pub PostsComments2 = loco_orm_conformance::ar::assoc::t3::Post as "posts_comments_2"
);

#[model(table_name = "authors")]
#[has_many(posts: loco_orm_conformance::ar::assoc::t3::Post, foreign_key = author_id)]
#[has_many(comments_for_first_author: loco_orm_conformance::ar::assoc::t3::Comment, through = posts, source = comments,
    scope = |q| q.joins(loco_orm_conformance::ar::assoc::t3::Comment::post).filter(loco_orm_conformance::ar::assoc::t3::Post::author_id.eq(Id::<loco_orm_conformance::ar::assoc::t3::Author>::new(1))))]
#[has_many(categorizations: loco_orm_conformance::ar::ht::HtCategorization, foreign_key = author_id)]
#[has_many(categories: loco_orm_conformance::ar::ht::HtCategory, through = categorizations, source = category)]
pub struct XtJAuthor {
    pub id: Id<XtJAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
loco_orm_conformance::ser_model!(XtJAuthor);

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_should_accept_string_and_hash_join(
) {
    use loco_orm_conformance::ar::assoc::t3;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = XtJAuthor::query()
        .joins(XtJAuthor::comments_for_first_author)
        .join_alias::<PostsComments2, _, _>(t3::Comment::post)
        .joins_sql("inner join posts posts_alias on authors.id = posts_alias.author_id")
        .eager_load(XtJAuthor::categories)
        .take()
        .on(&tx)
        .await
        .unwrap();
    check("L1518", &found.as_deref());
}

// ---- `Book has_many :subscribers, through: :subscriptions` over a subscriber keyed by `nick` (the test's anonymous classes) ----

#[model(table_name = "subscribers")]
pub struct XtSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(name = "id")]
    pub ident: Option<i32>,
    #[column(default)]
    pub books_count: i32,
    #[column(default)]
    pub update_count: i32,
}

#[model(table_name = "subscriptions")]
#[belongs_to(subscriber: XtSubscriber, foreign_key = subscriber_id)]
pub struct XtSub2 {
    pub id: Id<XtSub2>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<i32>,
}

#[model(table_name = "books")]
#[has_many(subscriptions: XtSub2, foreign_key = book_id)]
#[has_many(subscribers: XtSubscriber, through = subscriptions, source = subscriber)]
pub struct XtSBook {
    pub id: Id<XtSBook>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_singleton_has_many_through() {
    use loco_orm_conformance::ar::assoc::t1::hmt::Book;
    use loco_orm_conformance::oracle::{check_pair_equal, unchecked};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `anonbook = book.first; namebook = Book.find(anonbook.id)`: the same row through two classes.
    let anonbook = XtSBook::query()
        .order(XtSBook::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let namebook = Book::find(anonbook.id.get().to_owned())
        .on(&tx)
        .await
        .unwrap();
    let count = anonbook
        .related(XtSBook::subscribers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L159", &count);
    let subscribers = anonbook
        .related(XtSBook::subscribers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    for _ in &subscribers {
        unchecked(
            "L161",
            &["assert_instance_of"],
            "the relation is typed: its rows are values of the target model and hold no class to ask for",
        );
    }
    let mut anonymous: Vec<String> = subscribers.iter().map(|s| s.nick.clone()).collect();
    anonymous.sort();
    let mut named: Vec<String> = namebook
        .related(Book::subscribers)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|s| s.nick.clone())
        .collect();
    named.sort();
    check("L163#0", &named);
    check_pair_equal("L163#0", &named, &anonymous);
}

// ---- composite keys: a stale target, and a build through a singular link ----------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_stale_target() {
    use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement};
    use loco_orm_conformance::ar::kq::KqBookWithOrderAgreements as Book;
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 2)
        .set(Book::shop_id, Some(1))
        .set(Book::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    CrOrderAgreement::new()
        .set(CrOrderAgreement::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `book.order_agreements.load; book.order = Cpk::Order.new`: the through key changed under the loaded target.
    let mut agreements = book.assoc(Book::order_agreements).collection();
    agreements.load().on(&tx).await.unwrap();
    let mut reassigned = book.clone();
    reassigned.shop_id = None;
    reassigned.order_id = None;
    check_held(
        "L1719",
        &["assert_predicate"],
        agreements.stale_target(&reassigned),
    );
}

#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
#[has_one(book: loco_orm_conformance::ar::cr::CrBook, foreign_key = (shop_id, order_id))]
#[has_many(chapters: loco_orm_conformance::ar::cr::CrChapter, through = book, source = chapters)]
pub struct XtSingularOrder {
    pub shop_id: i32,
    #[column(default)]
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_association_build_through_singular()
{
    use loco_orm_conformance::ar::cr::{CrBook, CrChapter};
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = XtSingularOrder::new()
        .set(XtSingularOrder::shop_id, 1)
        .set(XtSingularOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = order
        .assoc(XtSingularOrder::book)
        .create(
            CrBook::new()
                .set(CrBook::author_id, Id::new(3))
                .set(CrBook::id, 4),
        )
        .on(&tx)
        .await
        .unwrap();
    // `chapter = order.chapters.build; chapter.book == book`
    let chapter = order
        .assoc(XtSingularOrder::chapters)
        .build_through(CrChapter::new())
        .on(&tx)
        .await
        .unwrap();
    let found = chapter
        .related(CrChapter::book)
        .first()
        .on(&tx)
        .await
        .unwrap();
    if found.as_ref() != Some(&book) {
        panic!("the chapter's book is {found:?}, not {book:?}");
    }
    check("L1727", &found);
}

/// `Person.new.posts` has no key to look for: every read is empty and sends nothing.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_associations_on_new_records_use_null_relations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Readers and posts exist: an unfiltered read would find them.
    let stored = Person::find(1).on(&tx).await.unwrap();
    let stored = stored.related(Person::posts).count().on(&tx).await.unwrap();
    if stored == 0 {
        panic!("the fixtures give a stored person no post");
    }
    let posts = || Person::new().related(Person::posts);
    let ((all, omg, bodies, sum, count), sql) = Box::pin(capture(async {
        (
            posts().all().on(&tx).await.unwrap(),
            posts()
                .filter(Post::body.eq("omg"))
                .all()
                .on(&tx)
                .await
                .unwrap(),
            posts().select(Post::body).all().on(&tx).await.unwrap(),
            posts().sum(Post::tags_count).on(&tx).await.unwrap(),
            posts().count().on(&tx).await.unwrap(),
        )
    }))
    .await;
    check("L1375/1:assert", &all.is_empty());
    check("L1375/3:assert", &omg.is_empty());
    check("L1375/4:assert_equal", &bodies);
    check("L1375/6:assert_equal", &sum);
    check("L1375/8:assert_equal", &count);
    check("L1375", &sql.statements.len());
}

// ---- two sections on one new seminar and one new session -------------------------------------------------------------

#[model(table_name = "seminars")]
#[has_many(sections: XtSection, foreign_key = seminar_id)]
pub struct XtSeminar {
    pub id: Id<XtSeminar>,
    pub name: Option<String>,
}

#[model(table_name = "sessions")]
#[has_many(sections: XtSection, foreign_key = session_id)]
pub struct XtSession {
    pub id: Id<XtSession>,
    pub name: Option<String>,
}

#[model(table_name = "sections")]
#[belongs_to(seminar: XtSeminar)]
#[belongs_to(session: XtSession)]
pub struct XtSection {
    pub id: Id<XtSection>,
    pub short_name: Option<String>,
    pub session_id: Option<Id<XtSession>>,
    pub seminar_id: Option<Id<XtSeminar>>,
}
loco_orm_conformance::ser_model!(XtSection);

/// Both sections point at the same unsaved seminar (`Shared`), which is written once.
#[tokio::test]
async fn associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records(
) {
    use loco_orm::Shared;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cs180 = Shared::new(XtSeminar::new().set(XtSeminar::name, "CS180"));
    let section = |short_name: &str| {
        Graph::create(XtSection::new().set(XtSection::short_name, short_name))
            .belongs_to(XtSection::seminar, cs180.clone())
    };
    let fall = Graph::create(XtSession::new().set(XtSession::name, "Fall"))
        .has_many(XtSession::sections, section("A"))
        .has_many(XtSession::sections, section("B"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let fall = fall.reload().on(&tx).await.unwrap();
    let sections = fall
        .related(XtSession::sections)
        .order(XtSection::id)
        .all()
        .on(&tx)
        .await;
    check("L1666", &sections);
    let seminars = XtSeminar::query().count().on(&tx).await.unwrap();
    if seminars != 1 {
        panic!("{seminars} seminars were written");
    }
}

/// `Post.new.people.create(first_name: ..)`: the owner has no key yet, so nothing is written.
#[tokio::test]
async fn associations__has_many_through_associations__test_create_on_new_record() {
    use loco_orm_conformance::ar::ht::{HtPerson, HtPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create` and `create!` are one call here.
    for (raised, sentence, name) in [("L765", "L766", "mew"), ("L768", "L769", "snow")] {
        let created = HtPost::new()
            .related(HtPost::people)
            .create(HtPerson::new().set(HtPerson::first_name, name))
            .on(&tx)
            .await;
        check_err(raised, &created);
        // Rails' sentence, and then the model and the association.
        let message = created.unwrap_err().to_string();
        check_held(
            sentence,
            &["assert_equal"],
            message.starts_with("You cannot call create unless the parent is saved"),
        );
    }
}
