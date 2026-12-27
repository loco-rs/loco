//! `relations_test.rb` rows left at na(R03) whose string is only how Rails spells a query the
//! typed builder writes directly (unit XP, D3502): a derived table read through `from_query`,
//! a raw `where` kept as `raw::condition`, `select("DISTINCT accounts.firm_id")` as a typed
//! distinct select.

use super::relations_xn::{NamedA, Subquery};
use loco_orm::raw::condition;
use loco_orm::sql::{count_of, raw_expr};
use loco_orm_conformance::ar::assoc::r3::{RAuthor, RComment, RPost, RTopic};
use loco_orm_conformance::models::{Account, Post};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :topics, :developers, :companies, :developers_projects,
/// :accounts, :categories, :categorizations, :categories_posts, :posts, :comments, :tags,
/// :taggings, :cars, :minivans` (`relations_test.rb:36`), the tables these rows read.
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "topics",
    "accounts",
    "companies",
    "posts",
    "comments",
];

/// The derived tables `subquery` and `a` of `Topic.from(relation)` and `from(relation, :a)`.
macro_rules! derived_topics {
    ($($name:ident = $table:literal),+) => {$(
        #[model(table_name = $table)]
        pub struct $name {
            pub id: Id<RTopic>,
            pub title: Option<String>,
            pub author_name: Option<String>,
            pub author_email_address: Option<String>,
            pub written_on: Option<NaiveDateTime>,
            pub bonus_time: Option<Time>,
            pub last_read: Option<Date>,
            pub content: Option<String>,
            pub important: Option<String>,
            pub binary_content: Option<Vec<u8>>,
            pub approved: Option<bool>,
            pub replies_count: Option<i32>,
            pub unique_replies_count: Option<i32>,
            pub parent_id: Option<i32>,
            pub parent_title: Option<String>,
            #[column(name = "type")]
            pub type_: Option<String>,
            #[column(name = "group")]
            pub group_: Option<String>,
            #[timestamp(none)]
            pub created_at: Option<NaiveDateTime>,
            #[timestamp(none)]
            pub updated_at: Option<NaiveDateTime>,
        }
        impl Ser for $name {
            fn ser(&self) -> serde_json::Value {
                let row = self.clone();
                RTopic {
                    id: row.id,
                    title: row.title,
                    author_name: row.author_name,
                    author_email_address: row.author_email_address,
                    written_on: row.written_on,
                    bonus_time: row.bonus_time,
                    last_read: row.last_read,
                    content: row.content,
                    important: row.important,
                    binary_content: row.binary_content,
                    approved: row.approved,
                    replies_count: row.replies_count,
                    unique_replies_count: row.unique_replies_count,
                    parent_id: row.parent_id,
                    parent_title: row.parent_title,
                    type_: row.type_,
                    group_: row.group_,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                }
                .ser()
            }
        }
    )+};
}
derived_topics!(SubqueryTopic = "subquery", NamedTopic = "a");

/// The statement count of a block, or an impossible count when its values are not Rails' (the
/// `relations_r2.rs` convention for `assert_queries_count`).
const fn counted(sql: &Sql, values_hold: bool) -> usize {
    if values_hold {
        sql.statements.len()
    } else {
        usize::MAX
    }
}

/// Why `assert_not_predicate relation, :loaded?` is not asked.
const NO_ROWS: &str =
    "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type";

#[tokio::test]
async fn relations__test_finding_with_subquery() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let relation = || RTopic::filter(RTopic::approved.eq(true));
    check("L175#0", &relation().all().on(&tx).await);
    let derived = RTopic::query().from_query(relation());
    check("L175#0", &derived.all().on(&tx).await);
    // `select("subquery.*").from(relation)` and `select("a.*").from(relation, :a)`: the derived table under a name.
    let inner = relation().to_sql_inline(tx.dialect()).unwrap();
    let subquery = SubqueryTopic::query().from_text(format!("({inner}) subquery"));
    check("L176#0", &subquery.all().on(&tx).await);
    let named = NamedTopic::query().from_text(format!("({inner}) a"));
    check("L177#0", &named.all().on(&tx).await);
}

#[tokio::test]
async fn relations__test_finding_with_subquery_with_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = RPost::query()
        .order(RPost::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let relation = || first.related(RPost::comments);
    check("L182#0", &relation().all().on(&tx).await);
    let derived = RComment::query().from_query(relation());
    check("L182#0", &derived.all().on(&tx).await);
    // `select("subquery.*").from(relation)` and `select("a.*").from(relation, :a)`: the derived table under a name.
    let inner = relation().to_sql_inline(tx.dialect()).unwrap();
    let subquery = Subquery::query().from_text(format!("({inner}) subquery"));
    check("L183#0", &subquery.all().on(&tx).await);
    let named = NamedA::query().from_text(format!("({inner}) a"));
    check("L184#0", &named.all().on(&tx).await);
}

#[tokio::test]
async fn relations__test_loading_with_one_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let greetings = RComment::find(Id::new(1)).on(&tx).await.unwrap();
    let posts = RPost::query()
        .preload(RPost::comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| p.id == Id::new(1)).unwrap();
    check("L759", &i64::try_from(post.comments().len()).unwrap());
    check_held(
        "L760",
        &["assert_includes"],
        post.comments().iter().any(|c| c.id == greetings.id),
    );
    // `Post.where("posts.title = 'Welcome to the weblog'").preload(:comments).first`
    let post = RPost::filter(condition("posts.title = 'Welcome to the weblog'"))
        .preload(RPost::comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L763", &i64::try_from(post.comments().len()).unwrap());
    check_held(
        "L764",
        &["assert_includes"],
        post.comments().iter().any(|c| c.id == greetings.id),
    );
    let posts = RPost::query()
        .preload(RPost::last_comment)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| p.id == Id::new(1)).unwrap();
    let preloaded = post.last_comment().cloned();
    let direct = RPost::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap()
        .related(RPost::last_comment)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L768#0", &["assert_equal"], preloaded == direct);
    check("L768#0", &preloaded);
}

#[tokio::test]
async fn relations__test_to_sql_on_scoped_proxy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let auth = RAuthor::query()
        .order(RAuthor::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `scope :written_by, ->(author) { where(id: author.posts.pluck(:id)) }`, on `Post.where("1=1")`: the scope reads
    // `author.posts` while the condition is in force.
    let written_by = async |q: Query<RPost>, author: &RAuthor| {
        let posts = author.related(RAuthor::posts).ids().on(&tx).await.unwrap();
        q.filter(RPost::id.in_list(posts))
    };
    let _written = written_by(RPost::filter(condition("1=1")), &auth).await;
    let sql = auth
        .related(RAuthor::posts)
        .to_sql(cx.db().dialect())
        .unwrap();
    check("L782", &sql.contains("1=1"));
}

#[tokio::test]
async fn relations__test_size_with_eager_loading_and_manual_distinct_select_and_custom_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Account.select("DISTINCT accounts.firm_id").order("accounts.firm_id")`
    let accounts = || {
        Account::query()
            .select(raw_expr::<i64>("DISTINCT accounts.firm_id"))
            .order(Account::firm_id.asc())
    };
    let (n, sql) = capture(accounts().size().on(&tx)).await;
    check("L1104", &sql.statements.len());
    check("L1104/0:assert_equal", &n.unwrap());
    let (rows, sql) = capture(accounts().all().on(&tx)).await;
    check("L1105", &sql.statements.len());
    check("L1105/0:assert_equal", &rows.unwrap().len());
}

#[tokio::test]
async fn relations__test_count_explicit_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.update_all(comments_count: nil)` (`comments_count` is the alias of
    // `legacy_comments_count`).
    Post::query()
        .all_rows()
        .change()
        .set(Post::legacy_comments_count, None)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let posts = Post::query;
    // `posts.select("comments_count").where("id is not null").group("id").order("id").count.values.uniq`
    let grouped = posts()
        .narrow_select(Post::legacy_comments_count)
        .filter(Post::id.is_not_null())
        .group(Post::id)
        .order(Post::id)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let values: std::collections::BTreeSet<i64> = grouped.into_values().collect();
    check("L1112", &values.into_iter().collect::<Vec<_>>());
    check(
        "L1113",
        &posts()
            .filter(Post::id.is_not_null())
            .select(Post::legacy_comments_count)
            .count()
            .on(&tx)
            .await,
    );
    let explicit = posts().select(count_of(Post::id)).one().on(&tx).await;
    check("L1115", &explicit);
    let selected = posts().select(Post::legacy_comments_count);
    check("L1116", &selected.count().on(&tx).await);
    for key in ["L1117", "L1118"] {
        let explicit = posts().select(count_of(Post::legacy_comments_count));
        check(key, &explicit.one().on(&tx).await);
    }
}

#[tokio::test]
async fn relations__test_empty_complex_chained_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.select("comments_count").where("id is not null").group("author_id")
    //      .where("legacy_comments_count > 0")`
    // (`where` after `group` is still `WHERE`: the conditions come first here.)
    let posts = |extra: Option<&str>| {
        let q = Post::query()
            .filter(Post::id.is_not_null())
            .filter(Post::legacy_comments_count.gt(0));
        match extra {
            Some(title) => q.filter(Post::title.eq(title)),
            None => q,
        }
        .narrow_select(Post::legacy_comments_count)
        .group(Post::author_id)
    };
    let (empty, sql) = capture(posts(None).is_empty().on(&tx)).await;
    check("L1191", &counted(&sql, !empty.unwrap()));
    unchecked("L1192", &["refute_predicate"], NO_ROWS);
    let (empty, sql) = capture(posts(Some("")).is_empty().on(&tx)).await;
    check("L1195", &counted(&sql, empty.unwrap()));
    unchecked("L1196", &["refute_predicate"], NO_ROWS);
}

// ---- relations_test rows outside 1894-1981 (unit XP, D3514) ----

#[tokio::test]
async fn relations__test_find_on_hash_conditions() {
    use loco_orm_conformance::ar::assoc::t3::Topic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let filtered = || Topic::filter(Topic::approved.eq(false));
    let merged = Topic::query().merge(filtered()).all().on(&tx).await;
    check("L566#0", &merged);
    check("L566#0", &filtered().all().on(&tx).await);
}

#[tokio::test]
async fn relations__test_doesnt_add_having_values_if_options_are_blank() {
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    // `Post.having("")`: a raw condition with no text. `Post.having([])`: no condition at all.
    let text = Post::query().having(condition(""));
    let absent = Post::query().having(None::<Cond<Post>>);
    for (key, scope) in [("L1867", text), ("L1870", absent)] {
        let sql = scope.to_sql(dialect).unwrap();
        check_held(key, &["assert_empty"], !sql.contains("HAVING"));
    }
}
