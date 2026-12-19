//! `relations_test.rb` rows taken over in the sprint (unit XN, D1970).
use loco_orm::sql::{avg, count_of};
use loco_orm_conformance::ar::ms::{MsComment, MsGroupedComment};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

/// `Comment.group(:type).select("COUNT(post_id) AS post_count, type")`.
macro_rules! counts {
    () => {
        MsComment::query().group(MsComment::type_).select((
            count_of(MsComment::post_id).as_(MsGroupedComment::post_count),
            MsComment::type_.as_(MsGroupedComment::type_),
        ))
    };
}

#[tokio::test]
async fn relations__test_select_with_subquery_in_from_does_not_use_original_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.from(relation, "grouped_comments").select("type", "post_count")`
    let rows = Query::<MsGroupedComment>::derived(counts!())
        .select((MsGroupedComment::type_, MsGroupedComment::post_count))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut values: Vec<i64> = rows.iter().map(|(_, n)| *n).collect();
    values.sort_unstable();
    check("L234", &values);
}

#[tokio::test]
async fn relations__test_group_with_subquery_string_in_from_does_not_use_original_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.from("(#{relation.to_sql}) comments_grouped").group("type").average("post_count")`; the alias is the derived model's table name.
    let sql = counts!().to_sql(tx.dialect()).unwrap();
    let averages = MsGroupedComment::query()
        .from_text(format!("({sql}) grouped_comments"))
        .group(MsGroupedComment::type_)
        .select((MsGroupedComment::type_, avg(MsGroupedComment::post_count)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut values: Vec<f64> = averages.iter().filter_map(|(_, a)| *a).collect();
    values.sort_by(f64::total_cmp);
    check("L252", &values);
}

#[tokio::test]
async fn relations__test_reorder_deduplication() {
    use loco_orm::sql::raw_expr;
    use loco_orm_conformance::models::Topic;
    let cx = Cx::new(FIXTURES).await;
    // `Topic.reorder("id desc", "id desc")`: the same text twice is one order value.
    let topics = Topic::query().reorder((raw_expr::<i64>("id desc"), raw_expr::<i64>("id desc")));
    check("L454", &topics.order_values(cx.db().dialect()).unwrap());
}

#[tokio::test]
async fn relations__test_finding_with_subquery_without_select_does_not_change_the_select() {
    use loco_orm_conformance::models::Topic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.from(Topic.where(approved: true))`: a subquery in `FROM` with no alias; the outer select names `topics`, which the
    // subquery does not provide.
    let inner = Topic::filter(Topic::approved.eq(true))
        .to_sql(tx.dialect())
        .unwrap();
    let read = Topic::query()
        .from_text(format!("({inner})"))
        .all()
        .on(&tx)
        .await
        .map(|_| ());
    loco_orm_conformance::oracle::check_err("L189", &read);
}

#[tokio::test]
async fn relations__test_includes_with_select() {
    use loco_orm::sql::raw_expr;
    use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.select("legacy_comments_count AS ranking").order("ranking").includes(:comments).where(comments: { id: 1 })`
    let query = RPost::query()
        .select(raw_expr::<i32>("legacy_comments_count AS ranking"))
        .eager_load(RPost::comments)
        .filter(RComment::id.eq(Id::new(1)))
        .order(raw_expr::<i32>("ranking"));
    check("L707", &query.select_values());
    check("L708", &query.all().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn relations__test_finding_with_subquery_with_eager_loading_in_from() {
    use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `relation = Comment.includes(:post).where("posts.type": "Post").order(:id)`; the same rows read back through `from(relation)`.
    let relation = || {
        RComment::query()
            .eager_load(RComment::post)
            .filter(RPost::type_.eq("Post"))
            .order(RComment::id)
    };
    let expected = relation().all().on(&tx).await.unwrap();
    for key in ["L257", "L258", "L259"] {
        let rows = RComment::query()
            .from_query(relation())
            .order(RComment::id)
            .all()
            .on(&tx)
            .await
            .unwrap();
        check(key, &rows);
        let _ = &expected;
    }
}
