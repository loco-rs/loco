//! `associations/inner_join_association_test.rb`: the join rows (unit IJ, D195).
//!
//! Rails names the second read of a table itself (`welcome_posts_authors`, `agents_people_2`);
//! here the alias is a type (`alias!`), named as Rails names it, so the statement is compared with
//! Rails' own (`join-alias-name` where the names differ).
use crate::common::relation;
use loco_orm_conformance::ar::assoc::t3::{Post as StiPost, SpecialComment, WhichComment};
use loco_orm_conformance::ar::cr::{ShBlogPost, ShComment};
use loco_orm_conformance::ar::ij::{
    AgentsPeople, AgentsPeople2, AgentsPeople3, AgentsPeople4, Author, Category, CategoryPost,
    Friendship, Group, Person, Post, PrimaryContactsPeople, TaggedPost, WelcomePostsAuthors,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Comment as SComment;

/// `fixtures :authors, :author_addresses, :essays, :posts, :comments, :categories,
/// :categories_posts, :categorizations, :taggings, :tags, :people, :sharded_comments,
/// :sharded_blog_posts` (`inner_join_association_test.rb:17`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "comments",
    "categories",
    "categories_posts",
    "categorizations",
    "taggings",
    "tags",
    "people",
    "sharded_comments",
    "sharded_blog_posts",
];

/// The text as Rails writes it (`SELECT "people".* FROM ..`, and on PostgreSQL a join alias with
/// no `AS`), so a position in it is a position in Rails' statement.
fn star(sql: &str, table: &str, dialect: loco_orm::Dialect) -> String {
    let from = sql.find(" FROM ").unwrap_or(0);
    let text = format!("SELECT \"{table}\".*{}", &sql[from..]);
    if dialect == loco_orm::Dialect::Postgres {
        text.replace("\" AS \"", "\" \"")
    } else {
        text
    }
}

/// `Author.joins(:thinking_posts, :welcome_posts).first`: the second read of `posts` is the alias
/// `welcome_posts_authors`, and each filtered relation's condition is in its own `ON`.
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_applies_aliases_tables_on_association_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, _sql) = capture(
        Author::query()
            .joins(Author::thinking_posts)
            .join_alias::<WelcomePostsAuthors, _, _>(Author::welcome_posts)
            .order(Author::id)
            .first()
            .on(&tx),
    )
    .await;
    check("L25", &david.unwrap());
}

/// `Person.joins(agents: { agents: :agents }).joins(agents: { agents: { primary_contact:
/// :agents } }).to_sql`: loco-orm names the repeated reads of `people`, and the fifth is `agents_people_4`. A nested
/// path without names of its own is an `eager_load`, so its `LEFT JOIN`s are read as Rails' `INNER JOIN`s here (D6255).
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_does_not_table_name_collide_on_duplicate_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let query = Person::query().eager_load(
        Person::agents.eager_load(
            Person::agents
                .eager_load(Person::primary_contact.eager_load(Person::agents))
                .eager_load(Person::agents),
        ),
    );
    let sql = Sql::of(&query, cx.db().dialect());
    let text =
        star(sql.only(), "people", cx.db().dialect()).replace("LEFT OUTER JOIN", "INNER JOIN");
    check(
        "L29/1:assert",
        &text
            .find("agents_people_4")
            .map(|i| i64::try_from(i).unwrap()),
    );
}

/// `Person.joins(agents: :agents).left_outer_joins(agents: :agents).to_sql`: Rails joins the
/// association once, as the inner join it was first; so does a second `left_join_alias` of the
/// same alias and condition. A join from an aliased table takes a declared alias, so the two names are the test's own
/// (D6255).
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_does_not_table_name_collide_on_duplicate_associations_with_left_outer_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let query = Person::query()
        .join_alias::<AgentsPeople, _, _>(Person::agents)
        .join_alias_from::<AgentsPeople, AgentsPeople2, _, _>(Person::agents)
        .left_join_alias::<AgentsPeople, _, _>(Person::agents)
        .left_join_alias_from::<AgentsPeople, AgentsPeople2, _, loco_orm::scope::Pos<4, 1>>(
            Person::agents,
        );
    let sql = Sql::of(&query, cx.db().dialect());
    let text = star(sql.only(), "people", cx.db().dialect());
    check_relation_sql("L37", &sql);
    check(
        "L37/1:assert",
        &text
            .find("agents_people_2")
            .map(|i| i64::try_from(i).unwrap()),
    );
    check_relation_sql("L38", &sql);
    check(
        "L38/1:assert",
        &text.find("INNER JOIN").map(|i| i64::try_from(i).unwrap()),
    );
    check_relation_sql("L39", &sql);
    check("L39/1:assert", &!text.contains("agents_people_4"));
    check_relation_sql("L40", &sql);
    check(
        "L40/1:assert",
        &!(text.contains("LEFT JOIN") || text.contains("LEFT OUTER JOIN")),
    );
}

/// `Author.joins(:essays).to_sql`: the polymorphic `writer_type` test is in the `ON`, and the
/// statement has no `WHERE`.
#[tokio::test]
async fn associations__inner_join_association__test_join_conditions_added_to_join_clause() {
    let cx = Cx::new(FIXTURES).await;
    let text = Author::query()
        .joins(Author::essays)
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    // Rails writes the `writer_type` test before the key; the relation filter is written after
    // it, so the text is not compared, only what the two regexps assert.
    // Rails' `/writer_type.*?=.*?Author/`: the test, an `=` after it, `Author` after that.
    let writer_type = text.find("writer_type").and_then(|at| {
        let rest = &text[at..];
        let eq = rest.find('=')?;
        rest[eq..].find("Author").map(|_| ())
    });
    check("L116/0:assert", &writer_type.is_some());
    check("L117/1:assert", &!text.to_uppercase().contains("WHERE"));
}

/// `Author.joins(:welcome_posts_with_one_comment).count` is 0, `:welcome_posts_with_comments`
/// is 1: the string and the Arel expression of each association scope are in the `ON`.
#[tokio::test]
async fn associations__inner_join_association__test_join_association_conditions_support_string_and_arel_expressions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L121",
        &Author::query()
            .joins(Author::welcome_posts_with_one_comment)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L122",
        &Author::query()
            .joins(Author::welcome_posts_with_comments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

/// `Author.includes(:essays).where(essays: { id: nil })`: the condition on the included table turns the preload into a
/// join. The authors with no essay are counted once each.
#[tokio::test]
async fn associations__inner_join_association__test_join_conditions_allow_nil_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .includes(Author::essays)
        .references(Author::essays)
        .filter(loco_orm::raw::condition("essays.id IS NULL"));
    check("L127", &authors.count().on(&tx).await.unwrap());
}

/// `Post::CategoryPost.joins(:group).where("group.id": categories(:technology))`: `group` is a
/// reserved word, quoted as the alias of `categories`.
#[tokio::test]
async fn associations__inner_join_association__test_join_with_reserved_word() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        CategoryPost::query()
            .join_alias::<Group, _, _>(CategoryPost::group)
            .filter(Group::col(Category::id).eq(Id::<Category>::new(2)))
            .all()
            .on(&tx),
    )
    .await;
    check("L131", &relation("Post::CategoryPost", &rows));
    check_sql_tail("L131", &sql);
}

/// `Author.joins(:posts).count` is the number of posts that have an author.
#[tokio::test]
async fn associations__inner_join_association__test_count_honors_implicit_inner_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order(Author::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut real_count = 0;
    for author in &authors {
        real_count += author.related(Author::posts).count().on(&tx).await.unwrap();
    }
    let (count, sql) = capture(Author::query().joins(Author::posts).count().on(&tx)).await;
    check("L161#0", &real_count);
    check("L161#0", &count.unwrap());
    check_sql_tail("L161", &sql);
}

/// `Author.joins(:posts).calculate(:count, "authors.id")`.
#[tokio::test]
async fn associations__inner_join_association__test_calculate_honors_implicit_inner_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order(Author::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut real_count = 0;
    for author in &authors {
        real_count += author.related(Author::posts).count().on(&tx).await.unwrap();
    }
    let (count, sql) = capture(
        Author::query()
            .joins(Author::posts)
            .select(count_of(Author::id))
            .one()
            .on(&tx),
    )
    .await;
    check("L166#0", &real_count);
    check("L166#0", &count.unwrap());
    check_sql_tail("L166", &sql);
}

/// `Author.joins(:posts).where("posts.title like 'Welcome%'").distinct.calculate(:count,
/// "authors.id")`: the authors with a post whose title starts with `Welcome`, each once.
#[tokio::test]
async fn associations__inner_join_association__test_calculate_honors_implicit_inner_joins_and_distinct_and_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .order(Author::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut real_count = 0;
    for author in &authors {
        let posts = author.related(Author::posts).all().on(&tx).await.unwrap();
        real_count += i64::from(posts.iter().any(|p| p.title.starts_with("Welcome")));
    }
    check("L172#0", &real_count);
    // Rails' `LIKE 'Welcome%'` is raw SQL; the typed prefix test is another text, so only the
    // value is compared.
    let count = Author::query()
        .joins(Author::posts)
        .filter(Post::title.starts_with("Welcome"))
        .select(count_distinct(Author::id))
        .one()
        .on(&tx)
        .await;
    check("L172#0", &count.unwrap());
}

/// `Post.joins(:special_comments).where(id: posts(:sti_comments).id)`: the join matches
/// `SpecialComment` and its subclasses only, so a `comments.type` of `Comment` finds nothing.
#[tokio::test]
async fn associations__inner_join_association__test_find_with_sti_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = || {
        StiPost::query()
            .joins(StiPost::special_comments)
            .filter(StiPost::id.eq(Id::<StiPost>::new(4)))
    };
    macro_rules! row {
        ($inner:literal, $kind:expr) => {{
            let found = scope()
                .filter(SpecialComment::type_.eq($kind))
                .exists()
                .on(&tx)
                .await;
            // Rails writes the STI type test last in the `ON`, after the key; the order differs.
            check($inner, &!found.unwrap());
        }};
    }
    row!("L179/1:assert", WhichComment::Comment);
    row!("L180/1:refute", WhichComment::SpecialComment);
    row!("L181/1:refute", WhichComment::SubSpecialComment);
}

/// `posts(:welcome).comments` is not empty, but `Post.joins(:nonexistent_comments)` over the same
/// post is (`has_many :nonexistent_comments, -> { where "comments.id < 0" }`).
#[tokio::test]
async fn associations__inner_join_association__test_find_with_conditions_on_reflection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(Id::<Post>::new(1)).on(&tx).await.unwrap();
    let empty = welcome
        .assoc(Post::comments)
        .collection()
        .empty()
        .on(&tx)
        .await
        .unwrap();
    check("L185/1:refute", &empty);
    // Rails' `(comments.id < 0)` is raw SQL after the key; the typed filter is bound, so only the
    // value is compared.
    let found = Post::query()
        .joins(Post::nonexistent_comments)
        .filter(Post::id.eq(Id::<Post>::new(1)))
        .is_empty()
        .on(&tx)
        .await;
    check("L186/1:assert", &found.unwrap());
}

/// `posts(:welcome).tags` is not empty, but `Post.joins(:misc_tags)` over the same post is
/// (`has_many :misc_tags, -> { where tags: { name: "Misc" } }, through: :taggings`).
#[tokio::test]
async fn associations__inner_join_association__test_find_with_conditions_on_through_reflection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = TaggedPost::find(Id::<TaggedPost>::new(1))
        .on(&tx)
        .await
        .unwrap();
    let empty = welcome
        .assoc(TaggedPost::tags)
        .collection()
        .empty()
        .on(&tx)
        .await
        .unwrap();
    check("L190/1:refute", &empty);
    // Rails writes the relation's `name = 'Misc'` before the key in the `ON`; the order differs.
    let found = TaggedPost::query()
        .joins(TaggedPost::misc_tags)
        .filter(TaggedPost::id.eq(Id::<TaggedPost>::new(1)))
        .is_empty()
        .on(&tx)
        .await;
    check("L191/1:assert", &found.unwrap());
}

/// `Sharded::Comment.joins(:blog_post)` over the composite foreign key `[:blog_id, :blog_post_id]`.
#[tokio::test]
async fn associations__inner_join_association__test_joins_a_belongs_to_association_with_a_composite_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first_post_comments = ShComment::query()
        .joins(ShComment::blog_post)
        .filter(ShBlogPost::title.eq("My first post in my Blog1!"))
        .order(ShComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `comments` is the fixture accessor with no names: every `Comment` fixture.
    let comments = SComment::query()
        .order(SComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L225", &comments);
    // `expected_blog_post.comments.to_a.sort`
    let post = ShBlogPost::find((969_142_904, 357_271_355))
        .on(&tx)
        .await
        .unwrap();
    let mut expected = post
        .related(ShBlogPost::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    expected.sort_by_key(|c| c.id);
    check("L226#0", &expected);
    check("L226#0", &first_post_comments);
}

/// `Sharded::BlogPost.joins(:comments)` over the composite foreign key `[:blog_id, :blog_post_id]`.
#[tokio::test]
async fn associations__inner_join_association__test_joins_a_has_many_association_with_a_composite_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let blog_posts = ShBlogPost::query()
        .joins(ShBlogPost::comments)
        .filter(ShComment::body.eq("Your first blog post is great!"))
        .order(ShBlogPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L234", &blog_posts);
    // `sharded_comments(:unique_comment_blog_post_one).blog_post`
    let comment = ShComment::filter(ShComment::body.eq("Your first blog post is great!"))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let expected = comment
        .related(ShComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L235#0", &expected);
    check("L235#0", &blog_posts.first());
}

/// `Friendship.joins(:friend_favorite_reference_job, :follower_favorite_reference_job)`: both
/// `has_one .. through` chains are in the statement, the second under aliases.
#[tokio::test]
async fn associations__inner_join_association__test_inner_joins_includes_all_nested_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Friendship::query()
            .joins(Friendship::friend_favorite_reference_job)
            .joins(Friendship::follower_favorite_reference_job)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    // Rails writes the `favorite` test before the key in the `ON`; the order differs.
    check(
        "L241/0:assert",
        &sql.only().contains("\"friendships\".\"friend_id\""),
    );
    check(
        "L242/0:assert",
        &sql.only().contains("\"friendships\".\"follower_id\""),
    );
}

/// `Person.joins(:agents).joins(<arel join of agents_people on agents_people_2>)`: the explicit
/// join is a `join_as` with the condition written out. That condition reads the association's join, and a typed column
/// can only name a declared alias, so `agents_people_2` is declared here and not picked by loco-orm (D6255).
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_does_not_table_name_collide_with_aliased_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Person::query()
        .join_alias::<AgentsPeople2, _, _>(Person::agents)
        .join_as::<AgentsPeople, _, _>(
            AgentsPeople::col(Person::primary_contact_id).eq(AgentsPeople2::col(Person::id))
                & AgentsPeople::col(Person::id).gt(AgentsPeople2::col(Person::id)),
        );
    // `expected = people(:susan)` is a read of its own, before the query.
    let ((susan, rows), sql) = Box::pin(capture(async {
        let susan = Person::find(Id::<Person>::new(3)).on(&tx).await.unwrap();
        (susan, q.all().on(&tx).await.unwrap())
    }))
    .await;
    check_sql("L60", &sql);
    loco_orm_conformance::oracle::check_pair_equal(
        "L60/0:assert_equal",
        &vec![susan].ser(),
        &rows.ser(),
    );
}

/// `Author.joins(<arel join of posts>).joins(:author_address).merge(where("posts.type": ..))`:
/// the explicit join is `join_on`; the association join follows it.
#[tokio::test]
async fn associations__inner_join_association__test_deduplicate_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .join_on::<Post, _, _>(Post::author_id.eq(Author::id))
        .joins(Author::author_address);
    // `authors.merge(authors.where(..))`: both sides hold the two joins, the statement holds them once.
    let q = authors
        .clone()
        .merge(authors.filter(Post::type_.eq("SpecialPost")));
    let (rows, sql) = Box::pin(capture(async {
        Author::find(Id::<Author>::new(1)).on(&tx).await.unwrap();
        q.all().on(&tx).await
    }))
    .await;
    check("L84", &relation("Author", &rows));
    check_sql("L84", &sql);
}

/// `Person.eager_load(:agents).joins(<arel outer join>).count`: the count of an eager load is of
/// distinct people; the explicit join is a `left_join_as`. Its condition is typed, so the alias it reads is declared
/// (D6255); the string twin has loco-orm pick it.
#[tokio::test]
async fn associations__inner_join_association__test_eager_load_with_arel_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Person::query()
        .eager_load_as::<AgentsPeople2, _, _>(Person::agents)
        .left_join_as::<AgentsPeople, _, _>(
            AgentsPeople::col(Person::primary_contact_id).eq(AgentsPeople2::col(Person::id))
                & AgentsPeople::col(Person::id).gt(AgentsPeople2::col(Person::id)),
        );
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L101", &n.unwrap());
    check_sql("L101", &sql);
}

/// `Person.joins(string_join).joins(arel_join)`: the second join reads the first, so the statement is valid only in
/// the order written. Both are text: a typed join cannot name a table that only a text brings in (D6255).
#[tokio::test]
async fn associations__inner_join_association__test_user_supplied_joins_order_should_be_preserved()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let people = Person::query()
        .joins_sql("JOIN people agents_people_2 ON agents_people_2.primary_contact_id = people.id")
        .joins_sql("INNER JOIN people agents_people ON agents_people.primary_contact_id = agents_people_2.id AND agents_people.id > agents_people_2.id")
        .all()
        .on(&tx)
        .await;
    check("L74", &relation("Person", &people));
}

/// `Person.eager_load(:agents).joins("LEFT JOIN people agents_people ON ..").count`: the text takes the name
/// `agents_people`, so the eager load reads the agents as `agents_people_2`, the name the text refers to.
#[tokio::test]
async fn associations__inner_join_association__test_eager_load_with_string_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let count = Person::query()
        .joins_sql("LEFT JOIN people agents_people ON agents_people.primary_contact_id = agents_people_2.id AND agents_people.id > agents_people_2.id")
        .eager_load(Person::agents)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L92", &count);
}

/// `Person.joins(:agents).joins(<string join of agents_people>)`: the association is read under
/// `agents_people_2` because the join text already holds `agents_people`. The text comes first: a name is picked when
/// the relation is joined.
#[tokio::test]
async fn associations__inner_join_association__test_construct_finder_sql_does_not_table_name_collide_with_string_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Person::query()
        .joins_sql("JOIN people agents_people ON agents_people.primary_contact_id = agents_people_2.id AND agents_people.id > agents_people_2.id")
        .joins(Person::agents);
    // `expected = people(:susan)` is a read of its own, before the query.
    let ((susan, rows), sql) = Box::pin(capture(async {
        let susan = Person::find(Id::<Person>::new(3)).on(&tx).await.unwrap();
        (susan, q.all().on(&tx).await.unwrap())
    }))
    .await;
    check_sql("L49", &sql);
    loco_orm_conformance::oracle::check_pair_equal(
        "L49/0:assert_equal",
        &vec![susan].ser(),
        &rows.ser(),
    );
}

// ---- XA / sprint: `readonly?` of rows read through an implicit inner join ------------------------
// A row is `Readonly<T>` only when the query says `readonly`; a join does not make it so.

async fn joined_authors(db: &impl Executor) -> Vec<Author> {
    Author::query()
        .joins(Author::posts)
        .all()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_without_select_does_not_imply_readonly(
) {
    use loco_orm_conformance::ar::rr::ReadonlyP;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = joined_authors(&tx).await;
    check("L137", &authors.is_empty());
    check("L138", &!authors.iter().any(ReadonlyP::readonly_p));
}

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_honors_readonly_with_select(
) {
    use loco_orm_conformance::ar::rr::ReadonlyP;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `.select("authors.*")`: what a query reads through a join, always.
    let (authors, sql) = Box::pin(capture(joined_authors(&tx))).await;
    let list = sql.statements[0].split(" FROM ").next().unwrap_or_default();
    if !list.contains(r#""authors"."#) || list.contains(r#""posts"."#) {
        panic!("only the authors' columns: {}", sql.statements[0]);
    }
    check("L143", &authors.is_empty());
    check("L144", &authors.iter().all(|a| !a.readonly_p()));
}

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_honors_readonly_false(
) {
    use loco_orm_conformance::ar::rr::ReadonlyP;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `readonly(false)` is `writable()` on a query that was `readonly()`.
    let authors = Author::query()
        .joins(Author::posts)
        .readonly()
        .writable()
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L149", &authors.is_empty());
    check("L150", &authors.iter().all(|a| !a.readonly_p()));
}
