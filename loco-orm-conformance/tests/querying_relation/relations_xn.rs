//! `relations_test.rb` rows taken over in the sprint (unit XN, D1970).
use loco_orm::sql::{avg, count_of, raw_expr};
use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
use loco_orm_conformance::ar::ms::{MsComment, MsGroupedComment};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

/// The derived tables `subquery` and `a` of `Comment.from(relation)` and `from(relation, :a)`, with
/// the columns of a comment.
macro_rules! derived_comments {
    ($($name:ident = $table:literal),+) => {$(
        #[model(table_name = $table)]
        pub struct $name {
            pub id: Id<RComment>,
            pub post_id: Option<Id<RPost>>,
            pub body: String,
            #[column(name = "type")]
            pub type_: Option<String>,
            pub label: Option<i32>,
            pub tags_count: Option<i32>,
            pub children_count: Option<i32>,
            pub parent_id: Option<Id<RComment>>,
            pub author_type: Option<String>,
            pub author_id: Option<i64>,
            pub resource_id: Option<String>,
            pub resource_type: Option<String>,
            pub origin_id: Option<i32>,
            pub origin_type: Option<String>,
            pub developer_id: Option<i32>,
            #[timestamp(none)]
            pub updated_at: Option<NaiveDateTime>,
            pub deleted_at: Option<NaiveDateTime>,
            pub comments: Option<i32>,
            pub company: Option<i32>,
        }
        impl Ser for $name {
            /// `enum :label, [:default, :child]`: Rails records the name, the column holds the index.
            fn ser(&self) -> serde_json::Value {
                let mut v = loco_orm_conformance::ser::record(self);
                if let Some(label) = self.label {
                    let name = if label == 0 { "default" } else { "child" };
                    v["attributes"]["label"] = serde_json::json!(name);
                }
                v
            }
        }
    )+};
}
derived_comments!(Subquery = "subquery", NamedA = "a");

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
    check("L252#0", &values);
    // `relation.map(&:post_count).sort`, the other side.
    let counted = counts!().all().on(&tx).await.unwrap();
    let mut counted: Vec<f64> = counted
        .iter()
        .map(|(count, _)| f64::from(i32::try_from(*count).unwrap()))
        .collect();
    counted.sort_by(f64::total_cmp);
    check("L252#0", &counted);
}

#[tokio::test]
async fn relations__test_reorder_deduplication() {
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
    // `Topic.from(Topic.where(approved: true))`: a subquery in `FROM` under Rails' name for it, `subquery`; the outer select names `topics`, which the
    // subquery does not provide.
    let inner = Topic::filter(Topic::approved.eq(true))
        .to_sql(tx.dialect())
        .unwrap();
    let read = Topic::query()
        .from_text(format!("({inner}) subquery"))
        .all()
        .on(&tx)
        .await
        .map(|_| ());
    loco_orm_conformance::oracle::check_err("L189", &read);
}

#[tokio::test]
async fn relations__test_includes_with_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.select("legacy_comments_count AS ranking").order("ranking").includes(:comments).where(comments: { id: 1 })`
    // The include is read through a join because of the condition on its table (D6100: as text).
    let query = RPost::query()
        .includes(RPost::comments)
        .references(RPost::comments)
        .filter(loco_orm::raw::condition("comments.id = ?").bind(1_i64))
        .select(raw_expr::<i32>("legacy_comments_count AS ranking"))
        .order(raw_expr::<i32>("ranking"));
    check("L707", &query.select_values());
    check("L708", &query.all().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn relations__test_finding_with_subquery_with_eager_loading_in_from() {
    use loco_orm_conformance::ar::assoc::r3::RComment;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `relation = Comment.includes(:post).where("posts.type": "Post").order(:id)`, and the same rows
    // read back through `from(relation)`.
    // The include is read through a join because of the condition on its table (D6100: as text).
    let included = || {
        RComment::query()
            .includes(RComment::post)
            .references(RComment::post)
            .filter(loco_orm::raw::condition("posts.type = ?").bind("Post".to_owned()))
            .order(RComment::id)
    };
    let rows = included().all().on(&tx).await.unwrap();
    let rows: Vec<RComment> = rows.iter().map(|c| (**c).clone()).collect();
    check("L257#0", &rows);
    let whole = RComment::query().from_query(included());
    check("L257#0", &whole.all().on(&tx).await.unwrap());
    // `select("subquery.*")` and `select("a.*").from(relation, :a)`: the derived table under a name.
    let inner = included()
        .select(raw_expr::<String>("comments.*"))
        .to_sql_inline(tx.dialect())
        .unwrap();
    let subquery = Subquery::query().from_text(format!("({inner}) subquery"));
    check("L258", &subquery.all().on(&tx).await.unwrap());
    let named = NamedA::query().from_text(format!("({inner}) a"));
    check("L259", &named.all().on(&tx).await.unwrap());
}
