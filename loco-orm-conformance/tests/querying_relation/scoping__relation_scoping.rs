//! `scoping/relation_scoping_test.rb` (unit Z1, D131).
//!
//! `relation.scoping { .. }` makes `relation` the current scope of the model for everything
//! called inside the block. loco-orm has no ambient scope (D61); `relation.scoping()` is a
//! [`Scoped`] value, `Model.all` inside the block is `scoped.all()`, `Model.unscoped` is
//! `scoped.unscoped()` and a nested `inner.scoping` is `scoped.scoping(inner)`. Leaving the block
//! restores the outer scope because the outer value is still in hand. String conditions
//! (`where("name = 'David'")`) are the typed `Developer::name.eq(..)`.
//!
//! Not ported (D131): the rows that read `Model.current_scope` or call a class method inside the
//! block (`current_scope_does_not_pollute_sibling_subclasses`, `scoping_is_correctly_restored`) are the
//! ambient state itself. A class method forwarded through a relation is a trait on `Query<M>` (D4105).
//! The string spellings (`order("id DESC")`, `joins("JOIN ..")`) are `raw_expr` / `joins_sql` (unit XC, D2223).
use loco_orm::sql::{abs, raw_expr};
use loco_orm::{raw, Clause, Scoped};
use loco_orm_conformance::ar::assoc::t3::{Comment, Post};
use loco_orm_conformance::ar::assoc::z1::{
    Category as ZCategory, Comment as ZComment, Post as ZPost,
};
use loco_orm_conformance::ar::sc::{CommentRelation, PostsComments};
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::check_pair_equal;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "developers",
    "projects",
    "comments",
    "posts",
    "developers_projects",
];

/// A `Developer` as Rails records it: `last_name` is the column the generated skeleton calls
/// `first_name`.
struct Dev<'a>(&'a Developer);

impl Ser for Dev<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self.0);
        if let Some(attrs) = v["attributes"].as_object_mut()
            && let Some(name) = attrs.remove("first_name")
        {
            attrs.insert("last_name".into(), name);
        }
        v
    }
}

/// A relation of developers as the oracle records it (`assert_equal` of a relation).
struct Rel<'a>(&'a [Developer]);

impl Ser for Rel<'_> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": "Developer",
            "records": self.0.iter().map(|d| Dev(d).ser()).collect::<Vec<_>>(),
        })
    }
}

/// `Developer.order(id desc).reverse_order` (the Arel attribute, the `attr => :desc` hash and the
/// string spelling are one typed `desc()`; each row below checks its own recorded assertion).
async fn reversed(key: &str, ordered: Query<Developer>, tx: &Transaction<'_>) {
    let rows = ordered.reverse_order().all().on(tx).await.unwrap();
    check(key, &Rel(&rows));
}

#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reversed("L46", Developer::query().order(Developer::id.desc()), &tx).await;
}

/// `order(Developer.arel_table[:id] => :desc)`: the hash spelling is the same `desc()`.
#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_arel_attribute_as_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reversed("L50", Developer::query().order(Developer::id.desc()), &tx).await;
}

/// `node = Developer.arel_table[:id] + 0` is an expression node over the key, ordered descending.
#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_arel_node_as_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let node = Developer::id.raw() + 0_i64;
    reversed("L55", Developer::query().order(node.desc()), &tx).await;
}

#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_multiple_arel_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reversed(
        "L59",
        Developer::query()
            .order(Developer::id.desc())
            .order(Developer::name.desc()),
        &tx,
    )
    .await;
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope: Scoped<Developer> = Developer::filter(Developer::name.eq("David")).scoping();
    let found = scope.all().find(1_i64).on(&tx).await;
    check("L72", &found.ok().as_ref().map(Dev));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::filter(Developer::salary.eq(100_000)).scoping();
    let first = scope
        .all()
        .order(Developer::name)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L79", &first.as_ref().map(Dev));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query().order(Developer::salary).scoping();
    let last = scope.all().last().on(&tx).await.unwrap();
    check("L87", &last.as_ref().map(Dev));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_last_preserves_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query().order(Developer::salary).scoping();
    check(
        "L96",
        &scope.all().last().on(&tx).await.unwrap().as_ref().map(Dev),
    );
    check(
        "L97",
        &scope.all().first().on(&tx).await.unwrap().as_ref().map(Dev),
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_combines_and_sanitizes_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::filter(Developer::salary.eq(9_000)).scoping();
    let found = scope
        .all()
        .filter(Developer::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L103", &found.as_ref().map(Dev));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::filter(Developer::name.eq("David")).scoping();
    let all = scope.all().all().on(&tx).await.unwrap();
    check(
        "L123",
        &serde_json::json!({
            "__relation": "Developer",
            "records": all.iter().map(|d| Dev(d).ser()).collect::<Vec<_>>(),
        }),
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_select() {
    // `Developer.select("id, name").scoping { Developer.where("name = 'David'").first }`. `first` of a narrowed query
    // is refused, as it has no whole record to answer: the row is read as a partial one, with the scope's columns.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query()
        .narrow_select((Developer::id, Developer::name))
        .scoping();
    let david = scope.all().filter(raw::condition("name = 'David'"));
    let list = david.select_values();
    let developer = david
        .select_partial((Developer::id, Developer::name))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L130", &developer.get(Developer::name).unwrap());
    check(
        "L131",
        &(developer.has(Developer::salary) || list != ["id", "name"]),
    );
}

/// The first row of `select`, and the select list it was read with.
async fn first_of<T: Send + 'static>(
    select: loco_orm::query::Select<Developer, T>,
    tx: &Transaction<'_>,
) -> (T, String) {
    let (row, sql) = loco_orm_conformance::sql::capture(select.first().on(tx)).await;
    let list = sql.statements[0].split(" FROM ").next().unwrap().to_owned();
    (row.unwrap().unwrap(), list)
}

#[tokio::test]
async fn scoping__relation_scoping__test_scope_select_concatenates() {
    // `Developer.select("id, name").scoping { Developer.select("salary").where(..).first }`: the
    // select list of the scope, then the query's own. `select` answers the salary and not a record to ask
    // `has_attribute?`, so the statement says which columns the row was read with.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query()
        .narrow_select((Developer::id, Developer::name))
        .scoping();
    let (salary, read) = first_of(
        scope
            .all()
            .filter(Developer::name.eq("David"))
            .select(Developer::salary),
        &tx,
    )
    .await;
    check("L138", &salary);
    check("L139", &read.contains(r#""developers"."id""#));
    check("L140", &read.contains(r#""name""#));
    check("L141", &read.contains(r#""salary""#));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoped_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::filter(Developer::name.eq("David")).scoping();
    check("L147", &scope.all().count().on(&tx).await.unwrap());
    let scope = Developer::filter(Developer::salary.eq(100_000)).scoping();
    check("L151", &scope.all().count().on(&tx).await.unwrap());
    let like = scope
        .all()
        .filter(Developer::name.like("fixture_1%"))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L152", &like);
}

#[tokio::test]
async fn scoping__relation_scoping__test_ensure_that_method_scoping_is_correctly_restored() {
    // The block raises after it read through the scope; a query made afterwards from the model does not carry the
    // condition.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = raw::condition("name = 'Jamis'");
    let block = async |scope: Scoped<Developer>| -> loco_orm::Result<()> {
        scope.all().first().on(&tx).await?;
        Err(loco_orm::Error::Configuration("an exception".to_owned()))
    };
    let raised = block(Developer::filter(jamis).scoping()).await;
    let sql = Developer::query().to_sql(cx.db().dialect()).unwrap();
    check("L270", &(raised.is_ok() || sql.contains("name = 'Jamis'")));
}

#[tokio::test]
async fn scoping__relation_scoping__test_merge_inner_scope_has_priority() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let outer = Developer::query().limit(5).scoping();
    let inner = outer.scoping(Developer::query().limit(10));
    check("L464", &inner.all().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn scoping__relation_scoping__test_replace_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let outer = Developer::filter(Developer::name.eq("David")).scoping();
    // `Developer.unscoped { Developer.where(name: "Jamis").first[:name] }`
    let jamis = outer
        .unscoped()
        .filter(Developer::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L472", &jamis.and_then(|d| d.name));
    let david = outer.all().first().on(&tx).await.unwrap();
    check("L475", &david.and_then(|d| d.name));
}

/// Only the two assertions that run are ported: the `Developer.unscoped.where(..) do` blocks in
/// the Rails test are handed to `where`, which ignores them, so what is inside never executes.
#[tokio::test]
async fn scoping__relation_scoping__test_three_level_nested_exclusive_scoped_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::filter(Developer::name.eq("Jamis")).scoping();
    let first = scope.all().first().on(&tx).await.unwrap();
    check("L481", &first.and_then(|d| d.name));
    // The inner exclusive scopes were never entered; the outer scope is still the same value.
    let again = scope.all().first().on(&tx).await.unwrap();
    check("L495", &again.and_then(|d| d.name));
}

#[tokio::test]
async fn scoping__relation_scoping__test_nested_scoped_create() {
    use loco_orm_conformance::ar::assoc::f1::Comment;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let outer = Comment::query()
        .create_with(Comment::new().set(Comment::post_id, Id::new(1)))
        .scoping();
    let inner = outer
        .scoping(Comment::query().create_with(Comment::new().set(Comment::post_id, Id::new(2))));
    let comment = inner
        .all()
        .create(Comment::new().set(
            Comment::body,
            "Hey guys, nested scopes are broken. Please fix!".to_owned(),
        ))
        .on(&tx)
        .await
        .unwrap();
    check("L506", &comment.post_id.get());
}

#[tokio::test]
async fn scoping__relation_scoping__test_nested_exclusive_scope_for_create() {
    use loco_orm_conformance::ar::assoc::f1::Comment;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let outer = Comment::query()
        .create_with(Comment::new().set(
            Comment::body,
            "Hey guys, nested scopes are broken. Please fix!".to_owned(),
        ))
        .scoping();
    // `Comment.unscoped.create_with(post_id: 1).scoping { .. }`
    let exclusive = outer
        .unscoped()
        .create_with(Comment::new().set(Comment::post_id, Id::new(1)))
        .scoping();
    // `Comment.new.body.blank?`
    let body = exclusive.all().build(Comment::new()).get(Comment::body);
    check("L512", &body.is_none_or(|body| body.is_empty()));
    let comment = exclusive
        .all()
        .create(Comment::new().set(Comment::body, "Hey guys".to_owned()))
        .on(&tx)
        .await
        .unwrap();
    check("L517", &comment.post_id.get());
    check("L518", &comment.body);
}

/// Rails' `@welcome.comments` ignores `Comment.where("1=0").scoping` (the association has its own
/// scope), and so does `related`: nothing reads an ambient scope. The count, and the class method
/// `what_are_you` asked of the relation.
async fn welcome_comments(scope: &Scoped<ZComment>, tx: &Transaction<'_>) -> (i64, &'static str) {
    let welcome = ZPost::find(Id::new(1)).on(tx).await.unwrap();
    let inside = || scope.apply(welcome.related(ZPost::comments));
    let count = inside().count().on(tx).await.unwrap();
    (count, inside().what_are_you())
}

#[tokio::test]
async fn scoping__relation_scoping__test_nested_scope_finder() {
    use loco_orm_conformance::ar::assoc::z1::Comment;
    let cx = Cx::new(&["comments", "posts", "people", "references"]).await;
    let tx = cx.tx().await;
    let scope = Comment::filter(raw::condition("1=0")).scoping();
    let (count, what) = welcome_comments(&scope, &tx).await;
    check("L541", &count);
    check("L542", &what);
    let scope = Comment::filter(raw::condition("1=1")).scoping();
    let (count, what) = welcome_comments(&scope, &tx).await;
    check("L546", &count);
    check("L547", &what);
}

#[tokio::test]
async fn scoping__relation_scoping__test_none_scoping() {
    use loco_orm_conformance::ar::assoc::z1::Comment;
    let cx = Cx::new(&["comments", "posts", "people", "references"]).await;
    let tx = cx.tx().await;
    let scope = Comment::query().none().scoping();
    let (count, what) = welcome_comments(&scope, &tx).await;
    check("L553", &count);
    check("L554", &what);
    let scope = Comment::filter(raw::condition("1=1")).scoping();
    let (count, what) = welcome_comments(&scope, &tx).await;
    check("L558", &count);
    check("L559", &what);
}

async fn welcome_categories(
    scope: &Scoped<ZCategory>,
    tx: &Transaction<'_>,
) -> (i64, &'static str) {
    let welcome = ZPost::find(Id::new(1)).on(tx).await.unwrap();
    let inside = || scope.apply(welcome.related(ZPost::categories));
    let count = inside().count().on(tx).await.unwrap();
    (count, inside().what_are_you())
}

#[tokio::test]
async fn scoping__relation_scoping__test_nested_scope_finder_2() {
    let cx = Cx::new(&["posts", "categories", "categories_posts"]).await;
    let tx = cx.tx().await;
    let scope = ZCategory::filter(raw::condition("1=0")).scoping();
    let (count, what) = welcome_categories(&scope, &tx).await;
    check("L609", &count);
    check("L610", &what);
    let scope = ZCategory::filter(raw::condition("1=1")).scoping();
    let (count, what) = welcome_categories(&scope, &tx).await;
    check("L614", &count);
    check("L615", &what);
}

#[tokio::test]
async fn scoping__relation_scoping__test_none_scoping_2() {
    let cx = Cx::new(&["posts", "categories", "categories_posts"]).await;
    let tx = cx.tx().await;
    let scope = ZCategory::query().none().scoping();
    let (count, what) = welcome_categories(&scope, &tx).await;
    check("L621", &count);
    check("L622", &what);
    let scope = ZCategory::filter(raw::condition("1=1")).scoping();
    let (count, what) = welcome_categories(&scope, &tx).await;
    check("L626", &count);
    check("L627", &what);
}

// ---- rows that wait for a capability (GAPS-PP) ------------------------------------------

/// `Developer.annotate("scoped").scoping { assert_queries_match(/\* scoped \*/) { .. first } }`.
#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_with_annotation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query().annotate("scoped").scoping();
    let (developer, sql) = capture(
        scope
            .all()
            .filter(Developer::name.eq("David"))
            .first()
            .on(&tx),
    )
    .await;
    check_match("L159", &sql.statements.join("\n"), r"/\* scoped \*/");
    check("L162", &developer.unwrap().unwrap().name);
}

/// `Developer.annotate("scoped").unscoped { .. }`: the block reads the model without the
/// outer relation, so no statement carries its note.
#[tokio::test]
async fn scoping__relation_scoping__test_find_with_annotation_unscoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = Developer::query().annotate("scoped").scoping();
    let (developer, sql) = capture(
        scope
            .unscoped()
            .filter(Developer::name.eq("David"))
            .first()
            .on(&tx),
    )
    .await;
    check("L173", &!sql.statements.is_empty());
    check(
        "L174",
        &!sql
            .statements
            .iter()
            .any(|statement| statement.contains("/* scoped */")),
    );
    check("L176", &developer.unwrap().unwrap().name);
}

/// `Developer.annotate("unscope").where(..).unscope(:annotate).first`.
#[tokio::test]
async fn scoping__relation_scoping__test_find_with_annotation_unscope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (developer, sql) = capture(
        Developer::query()
            .annotate("unscope")
            .filter(Developer::name.eq("David"))
            .unscope(Clause::Annotate)
            .first()
            .on(&tx),
    )
    .await;
    check("L188", &!sql.statements.is_empty());
    check(
        "L189",
        &!sql
            .statements
            .iter()
            .any(|statement| statement.contains("/* unscope */")),
    );
    check("L191", &developer.unwrap().unwrap().name);
}

/// `Post.joins(comments: :post)`: the posts table is joined a second time, as
/// `posts_comments`. `Post.first(10)` inside `scoping` reads through the scope value.
macro_rules! circular {
    ($key:literal, $joined:expr, $tx:expr) => {{
        let joined = $joined;
        let scope = joined.clone().scoping();
        let inside = scope.all().order(Post::id.asc()).limit(10).all().on($tx);
        let rows = inside.await.unwrap();
        check($key, &rows);
        let direct = joined.order(Post::id.asc()).limit(10).all().on($tx);
        check_pair_equal(concat!($key, "#0"), &rows, &direct.await.unwrap());
    }};
}

#[tokio::test]
async fn scoping__relation_scoping__test_circular_joins_with_scoping_does_not_crash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let joined = Post::query()
        .joins(Post::comments)
        .join_alias::<PostsComments, _, _>(Comment::post);
    circular!("L352", joined, &tx);
}

#[tokio::test]
async fn scoping__relation_scoping__test_circular_left_joins_with_scoping_does_not_crash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let joined = Post::query()
        .left_joins(Post::comments)
        .left_join_alias::<PostsComments, _, _>(Comment::post);
    circular!("L359", joined, &tx);
}

// ---- class methods forwarded through a relation ------------------------------------------------

/// `def self.what_are_you`, which each model answers for itself.
trait WhatAreYou {
    fn what_are_you() -> &'static str;
}

impl WhatAreYou for ZComment {
    fn what_are_you() -> &'static str {
        "a comment..."
    }
}

impl WhatAreYou for ZCategory {
    fn what_are_you() -> &'static str {
        "a category..."
    }
}

/// The class method asked of a relation: the model of the relation answers.
trait Forwarded {
    fn what_are_you(self) -> &'static str;
}

impl<M: Model + WhatAreYou> Forwarded for Query<M> {
    fn what_are_you(self) -> &'static str {
        M::what_are_you()
    }
}

#[tokio::test]
async fn scoping__relation_scoping__test_forwarding_of_static_methods() {
    let cx = Cx::new(&["comments", "posts", "people", "references"]).await;
    let tx = cx.tx().await;
    check("L530", &ZComment::what_are_you());
    check(
        "L531",
        &welcome_comments(&ZComment::query().scoping(), &tx).await.1,
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_forwarding_of_static_methods_2() {
    let cx = Cx::new(&["posts", "categories", "categories_posts"]).await;
    let tx = cx.tx().await;
    check("L603", &ZCategory::what_are_you());
    check(
        "L604",
        &welcome_categories(&ZCategory::query().scoping(), &tx)
            .await
            .1,
    );
}

#[tokio::test]
async fn scoping__relation_scoping__test_forwarding_to_scoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = ZPost::find(Id::new(1)).on(&tx).await.unwrap();
    let every = ZComment::search_by_type("Comment");
    check("L535", &every.size().on(&tx).await.unwrap());
    let own = welcome.related(ZPost::comments).search_by_type("Comment");
    check("L536", &own.size().on(&tx).await.unwrap());
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use super::{Forwarded, WhatAreYou};
    use loco_orm_conformance::ar::assoc::t3::{Comment, SpecialComment};
    use loco_orm_conformance::prelude::*;

    impl WhatAreYou for Comment {
        fn what_are_you() -> &'static str {
            "a comment..."
        }
    }

    impl WhatAreYou for SpecialComment {
        fn what_are_you() -> &'static str {
            "a special comment..."
        }
    }

    /// Each relation is answered by its own class, the subtype by the subtype's.
    #[tokio::test]
    async fn scoping__relation_scoping__test_scoping_respects_current_class() {
        let _cx = Cx::new(super::FIXTURES).await;
        let scope = Comment::unscoped().scoping();
        check("L326", &scope.all().what_are_you());
        check("L327", &SpecialComment::query().what_are_you());
    }

    /// `Comment.unscoped { .. }` is a query that is not scoped; a subtype's `type IN (..)` stays
    /// on it (D116), so `SpecialComment.find(1)` of a plain comment is `RecordNotFound`.
    #[tokio::test]
    async fn scoping__relation_scoping__test_scoping_respects_sti_constraint() {
        let cx = Cx::new(&[
            "authors",
            "author_addresses",
            "developers",
            "projects",
            "comments",
            "posts",
            "developers_projects",
        ])
        .await;
        let tx = cx.tx().await;
        check("L333", &Comment::unscoped().find(1).on(&tx).await);
        check_err("L334", &SpecialComment::unscoped().find(1).on(&tx).await);
    }
}

// ---- unit DS (D217): `create_with` under `scoping`, `unscoped`, default scopes on associations ------

mod ds {
    use loco_orm_conformance::ar::assoc::d1::BySalary;
    use loco_orm_conformance::ar::assoc::f1::Comment;
    use loco_orm_conformance::ar::assoc::t3::{Post, VerySpecialComment};
    use loco_orm_conformance::ar::ds::{DsAuthor, DsPerson, FirstPost, SpecialPostDs};
    use loco_orm_conformance::prelude::*;

    /// `fixtures :authors, :author_addresses, :developers, :projects, :comments, :posts, :people,
    /// :references, :companies, :accounts` (`relation_scoping_test.rb:12`), the tables these rows
    /// read.
    const FIXTURES: &[&str] = &[
        "authors",
        "author_addresses",
        "developers",
        "projects",
        "comments",
        "posts",
        "people",
        "references",
    ];

    /// `DeveloperOrderedBySalary.where("salary = 9000").scoping { .. }`.
    fn scoped_dev() -> loco_orm::Scoped<BySalary> {
        BySalary::filter(BySalary::salary.eq(9_000)).scoping()
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_unscoped() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let scope = scoped_dev();
        let first = scope.all().first().on(&tx).await.unwrap();
        check("L109", &first.map(|d| d.id.into_inner()));
        // `unscoped` leaves both the scoped relation and the default scope.
        let first = scope.unscoped().first().on(&tx).await.unwrap();
        check("L110", &first.map(|d| d.id.into_inner()));
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_default_scoped() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = scoped_dev().all().first().on(&tx).await.unwrap();
        check("L116", &first.map(|d| d.id.into_inner()));
        // `default_scoped` is the model's own default scope, whatever the block scopes.
        let first = BySalary::query().first().on(&tx).await.unwrap();
        check("L117", &first.map(|d| d.id.into_inner()));
    }

    /// `VerySpecialComment.<scope>.scoping { VerySpecialComment.create body: "Wonderful world" }`:
    /// the row Rails then finds in `Post.find(1).comments` is read back as the relation's SQL, as
    /// an unloaded `assert_includes` records it (D112).
    async fn created(
        scope: Query<VerySpecialComment>,
        tx: &Transaction<'_>,
    ) -> (VerySpecialComment, Sql, bool) {
        let comment = scope
            .scoping()
            .all()
            .create(VerySpecialComment::new().set(VerySpecialComment::body, "Wonderful world"))
            .on(tx)
            .await
            .unwrap();
        let post = Post::find(Id::new(1)).on(tx).await.unwrap();
        let (rows, sql) = capture(post.related(Post::comments).all().on(tx)).await;
        let rows = rows.unwrap_or_else(|e| panic!("load failed: {e}"));
        // The same record, its class included: `type` is what the subclass wrote.
        let included = rows
            .iter()
            .any(|c| c.id.get() == comment.id.get() && c.type_ == Some(comment.type_));
        (comment, sql, included)
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_create_with_where() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comment, sql, included) = created(
            VerySpecialComment::filter(VerySpecialComment::post_id.eq(Id::new(1))),
            &tx,
        )
        .await;
        check("L220", &comment.post_id.get());
        check_relation_sql("L221", &sql);
        check("L221/1:assert", &included);
    }

    /// `new_comment.label` as the enum names it (`enum :label, [:default, :child]`).
    fn label_name(comment: &VerySpecialComment) -> Option<&'static str> {
        comment.label.and_then(|n| {
            loco_orm_conformance::int_enums::enum_name("comments", "label", i64::from(n))
        })
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_create_with_where_with_array() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comment, sql, included) = created(
            VerySpecialComment::filter(
                VerySpecialComment::label.in_list([0, 1])
                    & VerySpecialComment::post_id.eq(Id::new(1)),
            ),
            &tx,
        )
        .await;
        check("L229", &comment.post_id.get());
        check("L230", &label_name(&comment));
        check_relation_sql("L231", &sql);
        check("L231/1:assert", &included);
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_create_with_where_with_range() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comment, sql, included) = created(
            VerySpecialComment::filter(
                VerySpecialComment::label.in_range(0..=1)
                    & VerySpecialComment::post_id.eq(Id::new(1)),
            ),
            &tx,
        )
        .await;
        check("L239", &comment.post_id.get());
        check("L240", &label_name(&comment));
        check_relation_sql("L241", &sql);
        check("L241/1:assert", &included);
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_create_with_create_with() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comment, sql, included) = created(
            VerySpecialComment::query().create_with(
                VerySpecialComment::new().set(VerySpecialComment::post_id, Id::new(1)),
            ),
            &tx,
        )
        .await;
        check("L249", &comment.post_id.get());
        check_relation_sql("L250", &sql);
        check("L250/1:assert", &included);
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scoped_create_with_create_with_has_higher_priority() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (comment, sql, included) = created(
            VerySpecialComment::filter(VerySpecialComment::post_id.eq(Id::new(2))).create_with(
                VerySpecialComment::new().set(VerySpecialComment::post_id, Id::new(1)),
            ),
            &tx,
        )
        .await;
        check("L258", &comment.post_id.get());
        check_relation_sql("L259", &sql);
        check("L259/1:assert", &included);
    }

    /// A relation as the oracle records it: its class and the rows it loads.
    struct Rel<'a, M>(&'a str, &'a [M]);

    impl<M: Ser> Ser for Rel<'_, M> {
        fn ser(&self) -> serde_json::Value {
            serde_json::json!({
                "__relation": self.0,
                "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
            })
        }
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_should_maintain_default_scope_on_associations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `people(:michael).bad_references`: the association keeps `BadReference`'s default
        // scope (`favorite = false`).
        let michael = DsPerson::find(Id::new(1)).on(&tx).await.unwrap();
        let mut rows = michael
            .related(DsPerson::bad_references)
            .all()
            .on(&tx)
            .await
            .unwrap();
        rows.sort_by_key(|r| r.id);
        check("L565", &Rel("BadReference", &rows));
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_should_default_scope_on_associations_is_overridden_by_association_conditions(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `has_many :fixed_bad_references, -> { where favorite: true }`: the association's own
        // condition replaces the default scope's on `favorite`.
        let michael = DsPerson::find(Id::new(1)).on(&tx).await.unwrap();
        let mut rows = michael
            .related(DsPerson::fixed_bad_references)
            .all()
            .on(&tx)
            .await
            .unwrap();
        rows.sort_by_key(|r| r.id);
        check("L570", &Rel("BadReference", &rows));
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_should_maintain_default_scope_on_eager_loaded_associations(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let michael = DsPerson::filter(DsPerson::id.eq(Id::new(1)))
            .includes(DsPerson::bad_references)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        check("L576", &Rel("BadReference", michael.bad_references()));
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_unscoped_breaks_caching() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let mary = DsAuthor::filter(DsAuthor::name.eq("Mary"))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let first = mary
            .related(DsAuthor::first_post)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L23", &first);
        // `FirstPost.unscoped { author.reload.first_post }`: the association read without the target's default scope.
        let post = mary
            .related_unscoped(DsAuthor::first_post)
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L27", &post);
    }

    #[tokio::test]
    async fn scoping__relation_scoping__test_scope_breaks_caching_on_collections() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = DsAuthor::filter(DsAuthor::name.eq("David"))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let mut ids: Vec<i64> = david
            .related(DsAuthor::special_posts_with_default_scope)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.id.into_inner())
            .collect();
        ids.sort_unstable();
        check("L33", &ids);
        // `SpecialPostWithDefaultScope.unscoped { author.special_posts_with_default_scope }`.
        let mut posts: Vec<i64> = david
            .related(DsAuthor::posts)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.id.into_inner())
            .collect();
        posts.sort_unstable();
        check("L38#0", &posts);
        let mut all: Vec<i64> = david
            .related_unscoped(DsAuthor::special_posts_with_default_scope)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.id.into_inner())
            .collect();
        all.sort_unstable();
        check("L38#0", &all);
    }
}

/// `Developer.order("id DESC").reverse_order`: the text reversed as Rails does (`id DESC` -> `id ASC`).
#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reversed(
        "L42",
        Developer::query().order(raw_expr::<i64>("id DESC")),
        &tx,
    )
    .await;
}

#[tokio::test]
async fn scoping__relation_scoping__test_reverse_order_with_arel_attributes_and_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    reversed(
        "L63",
        Developer::query()
            .order(raw_expr::<i64>("id DESC"))
            .order(Developer::name.desc()),
        &tx,
    )
    .await;
}

/// `Developer.order("name DESC").reverse_order.reverse_order` is the query it started as: the same statement.
#[tokio::test]
async fn scoping__relation_scoping__test_double_reverse_order_produces_original_order() {
    use loco_orm_conformance::oracle::check_relation_sql;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        OrderedDeveloper::query()
            .order(raw_expr::<String>("name DESC"))
            .reverse_order()
            .reverse_order()
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    check_relation_sql("L67", &sql);
}

/// `Developer.joins("JOIN developers_projects ON id = developer_id").scoping { Developer.where("developers_projects.project_id = 2").to_a }`.
#[tokio::test]
async fn scoping__relation_scoping__test_scoped_find_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope: Scoped<Developer> = Developer::query()
        .joins_sql("JOIN developers_projects ON id = developer_id")
        .scoping();
    let found = scope
        .all()
        .filter(loco_orm::raw::condition(
            "developers_projects.project_id = 2",
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let shown: Vec<Dev<'_>> = found.iter().map(Dev).collect();
    check("L209", &shown);
    check("L210", &shown);
    check("L211", &found.len());
    let first = found.first().map(|d| Dev(d).ser()["attributes"].clone());
    check("L212", &first);
}

// `Developer` as Rails reads it: `first_name` is an ignored column, so the statement does not select it.
#[model(table_name = "developers")]
pub struct OrderedDeveloper {
    pub id: Id<OrderedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_with_klass_method_works_in_the_scope_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `SpecialPostWithDefaultScope.Special::unscoped_all()`: a named scope that leaves the default scope.
    // Rails records the rows in key order; the order is stated, not left to the database.
    let rows = Special::unscoped_all()
        .order(Special::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L340", &RelOf("SpecialPostWithDefaultScope", &rows));
}

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_with_query_method_works_in_the_scope_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `SpecialPostWithDefaultScope.Special::authorless()`: a named scope that leaves the default scope.
    // Rails records the rows in key order; the order is stated, not left to the database.
    let rows = Special::authorless()
        .order(Special::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L345", &RelOf("SpecialPostWithDefaultScope", &rows));
}

use loco_orm_conformance::ar::assoc::l1::SpecialPostWithDefaultScope as Special;

/// A relation of any model as the oracle records it: its class and the rows it loads.
struct RelOf<'a, M>(&'a str, &'a [M]);

impl<M: Ser> Ser for RelOf<'_, M> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": self.0,
            "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
        })
    }
}
