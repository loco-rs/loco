//! `relations_test.rb` rows left at na(R03) whose string is only how Rails spells a query the
//! typed builder writes directly (unit XP, D3502): a derived table read through `from_query`,
//! a raw `where` kept as `raw::condition`, `select("DISTINCT accounts.firm_id")` as a typed
//! distinct select.

use loco_orm::raw::condition;
use loco_orm::sql::count_of;
use loco_orm_conformance::ar::assoc::r3::{RAuthor, RComment, RPost, RTopic};
use loco_orm_conformance::models::{Account, Post};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::oracle::{known_gap, Dialect};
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
    let want = relation().all().on(&tx).await.unwrap();
    // `Topic.select("*").from(relation)`, `select("subquery.*")`, `from(relation, :a)`: the
    // model's columns read from the derived table, whatever it is called.
    for key in ["L175", "L176", "L177"] {
        let derived = RTopic::query()
            .from_query(relation())
            .all()
            .on(&tx)
            .await
            .unwrap();
        let key = format!("{key}#0");
        check_held(&key, &["assert_equal"], derived == want);
        check(&key, &derived);
    }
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
    let want = relation().all().on(&tx).await.unwrap();
    for key in ["L182", "L183", "L184"] {
        let derived = RComment::query()
            .from_query(relation())
            .all()
            .on(&tx)
            .await
            .unwrap();
        let key = format!("{key}#0");
        check_held(&key, &["assert_equal"], derived == want);
        check(&key, &derived);
    }
}

#[tokio::test]
async fn relations__test_loading_with_one_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let greetings = RComment::find(Id::new(1)).on(&tx).await.unwrap();
    let posts = RPost::query()
        .includes(RPost::comments)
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
        .includes(RPost::comments)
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
        .includes(RPost::last_comment)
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
    // `Post.where("1=1").written_by(auth)`: a separate relation, which must not leak into
    // `auth.posts`.
    let _ = RPost::filter(condition("1=1")).filter(RPost::author_id.eq(auth.id));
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
            .select(Account::firm_id)
            .distinct()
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
    if known_gap(Dialect::Sqlite, "select-count-rows")
        || known_gap(Dialect::Postgres, "select-count-rows")
    {
        return;
    }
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
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.all.merge!(where: { approved: false }).to_a == Topic.where(approved: false).to_a`:
    // the merged query is the typed `merge` of the filtered one.
    let merged = loco_orm_conformance::ar::assoc::t3::Topic::query()
        .merge(loco_orm_conformance::ar::assoc::t3::Topic::filter(
            loco_orm_conformance::ar::assoc::t3::Topic::approved.eq(false),
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L566", &merged);
}

#[tokio::test]
async fn relations__test_doesnt_add_having_values_if_options_are_blank() {
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    // `Post.having("")` and `Post.having([])`: a blank raw condition (no text, no values) adds
    // no `HAVING`.
    for key in ["L1867", "L1870"] {
        let sql = Post::query().having(condition("")).to_sql(dialect).unwrap();
        check_held(key, &["assert_empty"], !sql.contains("HAVING"));
    }
}
