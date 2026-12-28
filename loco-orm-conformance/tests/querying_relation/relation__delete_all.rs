//! `relation/delete_all_test.rb` (unit RQ, D196): `delete_all` over a relation that groups, joins
//! or limits (`DELETE .. WHERE key IN (SELECT key ..)`), and over a composite key.

use loco_orm::raw;
use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement};
use loco_orm_conformance::ar::rq::*;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::oracle::{check_err, check_match, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "comments",
    "posts",
    "pets",
    "toys",
    "cpk_orders",
    "cpk_order_agreements",
];

/// Why `loaded?` is not asked.
const NO_ROWS: &str =
    "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type";

fn n(v: impl TryInto<i64>) -> i64 {
    v.try_into().ok().unwrap()
}

/// `Author.where(name: "David")`.
fn davids() -> Query<RqAuthor, RqAuthor, ()> {
    RqAuthor::filter(RqAuthor::name.eq("David"))
}

/// `Author.count`.
async fn authors(tx: &Transaction<'_>) -> loco_orm::Result<i64> {
    RqAuthor::query().count().on(tx).await
}

/// The ids of every author, in id order.
async fn author_ids(tx: &Transaction<'_>) -> Vec<i64> {
    let rows = RqAuthor::query()
        .order(RqAuthor::id.asc())
        .all()
        .on(tx)
        .await
        .unwrap();
    rows.iter().map(|a| *a.id.get()).collect()
}

/// The ids of every pet, in id order.
async fn pet_ids(tx: &Transaction<'_>) -> Vec<i64> {
    let rows = RqPet::query()
        .order(RqPet::pet_id.asc())
        .all()
        .on(tx)
        .await
        .unwrap();
    rows.iter().map(|p| *p.pet_id.get()).collect()
}

/// The ids of every post, in id order.
async fn post_ids(tx: &Transaction<'_>) -> Vec<i64> {
    let rows = RqPost::query()
        .order(RqPost::id.asc())
        .all()
        .on(tx)
        .await
        .unwrap();
    rows.iter().map(|p| *p.id.get()).collect()
}

/// `Post.count`.
async fn posts(tx: &Transaction<'_>) -> loco_orm::Result<i64> {
    RqPost::query().count().on(tx).await
}

/// `Post.most_commented(n)`: `joins(:comments).group("posts.id").having("count(comments.id) >= ?", n)`.
fn most_commented(
    count: i64,
) -> loco_orm::Grouped<(RqPost, RqComment), RqPost, loco_orm::Id<RqPost>> {
    RqPost::query()
        .joins(RqPost::comments)
        .group(RqPost::id)
        .having(count_of(RqComment::id).ge(count))
}

#[tokio::test]
async fn relation__delete_all__test_destroy_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The loaded relation is a `Loaded` handle; `destroy_all` runs on the query, and the handle is read again after it
    // (Rails' relation resets itself and `to_a` reads again).
    let mut loaded = davids().order(RqAuthor::id).load().on(&tx).await.unwrap();
    check("L20", loaded.records());
    check("L21", &loaded.loaded());
    let before = authors(&tx).await.unwrap();
    let destroyed = davids().destroy_all().on(&tx).await.unwrap();
    let after = authors(&tx).await.unwrap();
    check("L23/0:assert_equal", &destroyed);
    // `assert_predicate destroyed.first, :frozen?` (L26) is not asked: a destroyed row is a plain value.
    check("L23", &(after - before));
    loaded.reload().on(&tx).await.unwrap();
    check("L29", loaded.records());
    check("L30", &loaded.loaded());
}

#[tokio::test]
async fn relation__delete_all__test_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = authors(&tx).await.unwrap();
    let ids_before = author_ids(&tx).await;
    let deleted = davids().delete_all().on(&tx).await;
    let after = authors(&tx).await.unwrap();
    check("L36/0:assert_equal", &deleted.map(n));
    check("L36", &(after - before));
    unchecked("L39", &["refute_predicate"], NO_ROWS);
    // The rows left are every author but David.
    let david = vec![fixtures::authors::DAVID];
    expect_survivors(&author_ids(&tx).await, &ids_before, &david);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_index_hint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.where(name: "David").from("#{Author.quoted_table_name} /*! USE INDEX (PRIMARY) */")`.
    let hinted = || davids().from_raw("\"authors\" /*! USE INDEX (PRIMARY) */");
    // `assert_difference("Author.count", -1) { davids.delete_all }`: a `DELETE` has no `FROM`
    // to hint, so the verbatim source is left out of it.
    let (done, sql) = Box::pin(capture(async {
        let before = RqAuthor::query().count().on(&tx).await?;
        let deleted = hinted().delete_all().on(&tx).await?;
        let after = RqAuthor::query().count().on(&tx).await?;
        Ok::<_, loco_orm::Error>((before, deleted, after))
    }))
    .await;
    let (before, deleted, after) = done.unwrap();
    expect_eq("deleted", &n(deleted), &1);
    check("L52", &(after - before));
    check_sql("L52", &sql);
    unchecked("L53", &["refute_predicate"], NO_ROWS);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut loaded = davids().order(RqAuthor::id).load().on(&tx).await.unwrap();
    check("L60", loaded.records());
    check("L61", &loaded.loaded());
    let before = authors(&tx).await.unwrap();
    let deleted = davids().delete_all().on(&tx).await;
    let after = authors(&tx).await.unwrap();
    expect_eq("deleted", &deleted.unwrap(), &1);
    check("L63", &(after - before));
    // `delete_all` runs on the query, not on the handle, so the handle is read again (Rails resets the relation and
    // `to_a` loads it).
    loaded.reload().on(&tx).await.unwrap();
    check("L65", loaded.records());
    check("L66", &loaded.loaded());
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_group_by_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let to_delete = RqPost::query()
        .joins(RqPost::comments)
        .group(RqPost::id)
        .having(count_of(RqComment::id).ge(2))
        .records()
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L72", &n(to_delete.len() as u64));
    let before = posts(&tx).await.unwrap();
    let ids_before = post_ids(&tx).await;
    let deleted = most_commented(2).delete_all().on(&tx).await;
    let after = posts(&tx).await.unwrap();
    expect_eq("deleted", &deleted.unwrap(), &(to_delete.len() as u64));
    check("L74", &(after - before));
    let gone: Vec<i64> = to_delete.iter().map(|post| *post.id.get()).collect();
    expect_survivors(&post_ids(&tx).await, &ids_before, &gone);
    // `deleted_post.reload` raises `RecordNotFound` for each of the three.
    for deleted_post in &to_delete {
        check_err("L79", &deleted_post.reload().on(&tx).await);
    }
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_group_by_and_having_without_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut created = Vec::new();
    for (title, count) in [("low", 0), ("mid", 3), ("high", 9)] {
        created.push(
            RqPost::new()
                .set(RqPost::title, title)
                .set(RqPost::body, "x")
                .set(RqPost::legacy_comments_count, count)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let relation = RqPost::filter(RqPost::id.in_list(created.iter().map(|p| p.id)))
        .group(RqPost::id)
        .having(max(RqPost::legacy_comments_count).ge(3));
    // Only the rows that survive the HAVING filter are deleted, not every row.
    check("L92", &relation.delete_all().on(&tx).await.map(n));
    for (line, post) in [
        ("L94", &created[0]),
        ("L95", &created[1]),
        ("L96", &created[2]),
    ] {
        check(
            line,
            &RqPost::filter(RqPost::id.eq(post.id))
                .exists()
                .on(&tx)
                .await,
        );
    }
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_joins_and_where_part_is_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Pet.joins(:toys).where(toys: { name: "Bone" })`.
    let pets = || {
        RqPet::query()
            .joins(RqPet::toys)
            .filter(RqToy::name.eq("Bone"))
    };
    check("L107", &pets().exists().on(&tx).await);
    let ids_before = pet_ids(&tx).await;
    let gone: Vec<i64> = pets()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.pet_id.get())
        .collect();
    let (done, sql) = Box::pin(capture(async {
        let count = pets().count().on(&tx).await?;
        let deleted = pets().delete_all().on(&tx).await?;
        Ok::<_, loco_orm::Error>((count, deleted))
    }))
    .await;
    let (count, deleted) = done.unwrap();
    check("L109#0", &count);
    check("L109#0", &n(deleted));
    // `assert_match %r/SELECT "pets"."pet_id"/, sqls.last`: the last statement is the `DELETE`
    // whose subquery selects the key.
    check_match(
        "L115",
        sql.statements.last().unwrap(),
        r#"SELECT "pets"\."pet_id""#,
    );
    // Only the pets with a "Bone" are gone.
    expect_survivors(&pet_ids(&tx).await, &ids_before, &gone);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_joins_and_where_part_is_not_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where("toys.name = ?", "Bone")`.
    let pets = || {
        RqPet::query()
            .joins(RqPet::toys)
            .filter(raw::condition("toys.name = ?").bind("Bone".to_owned()))
    };
    check("L122", &pets().exists().on(&tx).await);
    let ids_before = pet_ids(&tx).await;
    let gone: Vec<i64> = pets()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.pet_id.get())
        .collect();
    let count = pets().count().on(&tx).await;
    let deleted = pets().delete_all().on(&tx).await;
    check("L123#0", &count);
    check("L123#0", &deleted.map(n));
    expect_survivors(&pet_ids(&tx).await, &ids_before, &gone);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_left_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pets = || {
        RqPet::query()
            .left_joins(RqPet::toys)
            .filter(RqToy::name.eq("Bone"))
    };
    check("L129", &pets().exists().on(&tx).await);
    let ids_before = pet_ids(&tx).await;
    let gone: Vec<i64> = pets()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.pet_id.get())
        .collect();
    let count = pets().count().on(&tx).await;
    let deleted = pets().delete_all().on(&tx).await;
    check("L130#0", &count);
    check("L130#0", &deleted.map(n));
    expect_survivors(&pet_ids(&tx).await, &ids_before, &gone);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_includes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Pet.includes(:toys).where(toys: { name: "Bone" })` references the table, so the include is read through a
    // `LEFT OUTER JOIN`. A typed condition needs the table in the query's type (D6100): the same condition is text here.
    let pets = || {
        RqPet::query()
            .includes(RqPet::toys)
            .references(RqPet::toys)
            .filter(raw::condition("toys.name = ?").bind("Bone".to_owned()))
    };
    check("L136", &pets().exists().on(&tx).await);
    let ids_before = pet_ids(&tx).await;
    // The pets the relation selects (the eager load's join, read as a plain left join).
    let gone: Vec<i64> = RqPet::query()
        .left_joins(RqPet::toys)
        .filter(RqToy::name.eq("Bone"))
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.pet_id.get())
        .collect();
    let count = pets().count().on(&tx).await;
    let deleted = pets().delete_all().on(&tx).await;
    check("L137#0", &count);
    check("L137#0", &deleted.map(n));
    expect_survivors(&pet_ids(&tx).await, &ids_before, &gone);
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_order_and_limit_deletes_subset_only() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where(author: author).order(:id).limit(1)`.
    let limited = || {
        RqPost::filter(RqPost::author_id.eq(Id::new(fixtures::authors::DAVID)))
            .order(RqPost::id.asc())
            .limit(1)
    };
    check("L143", &limited().size().on(&tx).await.map(n));
    check("L144", &limited().limit(2).size().on(&tx).await.map(n));
    check("L145", &limited().delete_all().on(&tx).await.map(n));
    check_err(
        "L146",
        &RqPost::find(Id::new(fixtures::posts::WELCOME))
            .on(&tx)
            .await,
    );
    check(
        "L147",
        &RqPost::find(Id::new(fixtures::posts::THINKING))
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_order_and_limit_and_offset_deletes_subset_only()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limited = || {
        RqPost::filter(RqPost::author_id.eq(Id::new(fixtures::authors::DAVID)))
            .order(RqPost::id.asc())
            .limit(1)
            .offset(1)
    };
    check("L153", &limited().size().on(&tx).await.map(n));
    check("L154", &limited().limit(2).size().on(&tx).await.map(n));
    check("L155", &limited().delete_all().on(&tx).await.map(n));
    check_err(
        "L156",
        &RqPost::find(Id::new(fixtures::posts::THINKING))
            .on(&tx)
            .await,
    );
    check(
        "L157",
        &RqPost::find(Id::new(fixtures::posts::WELCOME))
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_composite_model_with_join_subquery() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let agreement = CrOrderAgreement::find(Id::new(
        fixtures::cpk_order_agreements::ORDER_AGREEMENT_THREE,
    ))
    .on(&tx)
    .await
    .unwrap();
    // `Cpk::Order.joins(:order_agreements).where(order_agreements: { signature: .. })`.
    let join_scope = CrOrder::query()
        .joins(CrOrder::order_agreements)
        .filter(CrOrderAgreement::signature.eq(agreement.signature.clone().unwrap()));
    let keys = || async {
        let rows = CrOrder::query()
            .order((CrOrder::shop_id.asc(), CrOrder::id.asc()))
            .all()
            .on(&tx)
            .await
            .unwrap();
        rows.iter().map(|o| (o.shop_id, o.id)).collect::<Vec<_>>()
    };
    let keys_before = keys().await;
    let gone: Vec<(i32, i64)> = join_scope
        .clone()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|o| (o.shop_id, o.id))
        .collect();
    check("L163", &join_scope.delete_all().on(&tx).await.map(n));
    // Every order the join selects (whole keys) is gone, the others stay.
    expect_survivors(&keys().await, &keys_before, &gone);
}

/// The common table `limited` of `Author.with(limited: Author.limit(2))`.
#[model(table_name = "limited", primary_key = none)]
pub struct Limited {
    pub id: Id<RqAuthor>,
}

#[tokio::test]
async fn relation__delete_all__test_delete_all_with_unpermitted_relation_raises_error() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_raises(ActiveRecordError) { Author.distinct.delete_all }`: nothing is deleted.
    let before = authors(&tx).await.unwrap();
    let distinct = RqAuthor::query().distinct().delete_all().on(&tx).await;
    check_err("L100", &distinct);
    // `Author.with(limited: Author.limit(2)).delete_all` ("delete_all doesn't support with").
    let limited = Query::<Limited>::cte(RqAuthor::query().limit(2).select(RqAuthor::id));
    let with = RqAuthor::query()
        .with_cte(&limited)
        .delete_all()
        .on(&tx)
        .await;
    check_err("L101", &with);
    expect_eq("nothing deleted", &authors(&tx).await.unwrap(), &before);
}
