//! `finder_test.rb`: unit Q4 (D169) — `exists?`, `include?` and `member?` rows.

use loco_orm_conformance::ar::assoc::t3::{Reply, Topic as ReplyTopic};
use loco_orm_conformance::models::{Comment, Company, Customer, Developer, Entrant, Topic};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const TOPICS: &[&str] = &["topics"];
const CUSTOMERS: &[&str] = &["customers"];

#[tokio::test]
async fn finder__test_exists_returns_true_with_one_record_and_no_args() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check("L285", &Topic::query().exists(&tx).await);
}

#[tokio::test]
async fn finder__test_exists_with_empty_table_and_no_args_given() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    Topic::query().all_rows().delete_all(&tx).await.unwrap();
    check("L433", &Topic::query().exists(&tx).await);
}

#[tokio::test]
async fn finder__test_exists_does_not_select_columns_without_alias() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_found, sql) = capture(Topic::query().exists(&tx)).await;
    check_sql("L279", &sql);
}

#[tokio::test]
async fn finder__test_exists_with_order_and_distinct() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L364",
        &Topic::query()
            .order_by(Topic::id.asc())
            .distinct()
            .exists(&tx)
            .await,
    );
}

#[tokio::test]
async fn finder__test_exists_with_nil_arg() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L335",
        &Topic::query().filter(Topic::id.is_null()).exists(&tx).await,
    );
    let (found, sql) = capture(Topic::query().exists(&tx)).await;
    check("L336", &found);
    check_sql("L336", &sql);
    // `Topic.first.replies.exists?(nil)` and `.exists?`.
    let first = ReplyTopic::query().first(&tx).await.unwrap().unwrap();
    let replies = || first.related(ReplyTopic::replies);
    check(
        "L338",
        &replies().filter(Reply::id.is_null()).exists(&tx).await,
    );
    check("L339", &replies().exists(&tx).await);
}

async fn customer_ids(q: Query<Customer>, tx: &Transaction<'_>) -> Vec<i64> {
    q.all(tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| *c.id.get())
        .collect()
}

#[tokio::test]
async fn finder__test_exists_with_order() {
    // `order(Arel.sql("invalid sql here"))` is dropped by `exists?`; a typed order is dropped too.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Topic::query().order_by(Topic::id.desc()).exists(&tx)).await;
    check("L369", &found);
    // The statement has no `ORDER BY`: `exists?` drops the order.
    check_sql("L369", &sql);
}

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_with_limit() {
    // `limit(2).include?(record)`: membership in the limited page.
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let page = || Customer::query().order_by(Customer::id.desc()).limit(2);
    check("L514", &page().contains(Id::<Customer>::new(1), &tx).await);
    check("L515", &page().contains(Id::<Customer>::new(3), &tx).await);
    check("L516", &page().contains(Id::<Customer>::new(4), &tx).await);
}

#[tokio::test]
async fn finder__test_member_on_unloaded_relation_with_limit() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let page = || Customer::query().order_by(Customer::id.desc()).limit(2);
    check("L594", &page().contains(Id::<Customer>::new(1), &tx).await);
    check("L595", &page().contains(Id::<Customer>::new(3), &tx).await);
    check("L596", &page().contains(Id::<Customer>::new(4), &tx).await);
}

fn title(t: &Topic) -> Option<String> {
    t.title.clone()
}

fn ids_of(ids: &[i64]) -> Vec<Id<Topic>> {
    ids.iter().map(|i| Id::new(*i)).collect()
}

#[tokio::test]
async fn finder__test_find_with_ids_returning_ordered() {
    // `find([4, 2, 5])` and `find(4, 2, 5)`; the string-key forms (L94, L99) are not a typed form.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    for base in [84, 89] {
        let rows = Topic::query()
            .find_many(ids_of(&[4, 2, 5]), &tx)
            .await
            .unwrap();
        for (i, r) in rows.iter().enumerate() {
            check(&format!("L{}", base + i), &title(r));
        }
    }
}

#[tokio::test]
async fn finder__test_find_with_ids_and_order_clause() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let by_author = Topic::query()
        .order_by(Topic::author_name.asc())
        .find_many(ids_of(&[5, 3, 1]), &tx)
        .await
        .unwrap();
    for (i, r) in by_author.iter().enumerate() {
        check(&format!("L{}", 107 + i), &title(r));
    }
    let by_id = Topic::query()
        .order_by(Topic::id.asc())
        .find_many(ids_of(&[5, 3, 1]), &tx)
        .await
        .unwrap();
    for (i, r) in by_id.iter().enumerate() {
        check(&format!("L{}", 112 + i), &title(r));
    }
}

#[tokio::test]
async fn finder__test_find_with_ids_with_limit_and_order_clause() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .limit(2)
        .order_by(Topic::id.asc())
        .find_many(ids_of(&[5, 3, 1]), &tx)
        .await
        .unwrap();
    check("L120", &rows.len());
    check("L121", &title(&rows[0]));
    check("L122", &title(&rows[1]));
}

#[tokio::test]
async fn finder__test_find_with_ids_and_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .limit(3)
        .find_many(ids_of(&[3, 2, 5, 1, 4]), &tx)
        .await
        .unwrap();
    check("L127", &rows.len());
    for (i, r) in rows.iter().enumerate() {
        check(&format!("L{}", 128 + i), &title(r));
    }
}

#[tokio::test]
async fn finder__test_find_with_ids_where_and_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let rows = Topic::filter(Topic::approved.eq(true))
        .limit(3)
        .find_many(ids_of(&[3, 2, 5, 1, 4]), &tx)
        .await
        .unwrap();
    check("L137", &rows.len());
    for (i, r) in rows.iter().enumerate() {
        check(&format!("L{}", 138 + i), &title(r));
    }
}

#[tokio::test]
async fn finder__test_find_with_ids_and_offset() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .offset(2)
        .find_many(ids_of(&[3, 2, 5, 1, 4]), &tx)
        .await
        .unwrap();
    check("L145", &rows.len());
    for (i, r) in rows.iter().enumerate() {
        check(&format!("L{}", 146 + i), &title(r));
    }
}

#[tokio::test]
async fn finder__test_find_by_array_of_one_id() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let rows = Topic::query().find_many(ids_of(&[1]), &tx).await.unwrap();
    // `assert_kind_of(Array, ..)` is the `Vec` return type.
    check("L634", &serde_json::json!({ "__class": "Array" }));
    check("L635", &rows.len());
}

#[tokio::test]
async fn finder__test_find_by_ids() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (two, sql) = capture(Topic::query().find_many(ids_of(&[1, 2]), &tx)).await;
    let two = two.unwrap();
    check("L639", &two.len());
    check_sql("L639", &sql);
    let one = Topic::query().find_many(ids_of(&[2]), &tx).await.unwrap();
    check("L640", &one.first().and_then(title));
}

#[tokio::test]
async fn finder__test_find_an_empty_array() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let result = Topic::query().find_many(Vec::<Id<Topic>>::new(), &tx).await;
    check("L734", &result);
}

#[tokio::test]
async fn finder__test_find_by_ids_missing_one() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let result = Topic::query().find_many(ids_of(&[1, 2, 45]), &tx).await;
    check_err("L743", &result);
}

#[tokio::test]
async fn finder__test_find_by_empty_ids() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let result = loco_orm_conformance::models::Post::query()
        .find_many(Vec::<Id<loco_orm_conformance::models::Post>>::new(), &tx)
        .await;
    check("L1806", &result);
}

#[tokio::test]
async fn finder__test_find_by_ids_with_limit_and_offset() {
    let cx = Cx::new(&["entrants", "developers"]).await;
    let tx = cx.tx().await;
    let ent = |ids: &[i64]| {
        ids.iter()
            .map(|i| Id::<Entrant>::new(*i))
            .collect::<Vec<_>>()
    };
    let two = Entrant::query()
        .limit(2)
        .find_many(ent(&[1, 3, 2]), &tx)
        .await
        .unwrap();
    check("L644", &two.len());
    let rest = Entrant::query()
        .limit(3)
        .offset(2)
        .find_many(ent(&[1, 3, 2]), &tx)
        .await
        .unwrap();
    check("L646", &rest.len());
    check("L647", &rest.first().map(|e| e.name.clone()));
    let mut all: Vec<Id<Developer>> = Developer::query().ids(&tx).await.unwrap();
    all.sort_by_key(|id| *id.get());
    let last = Developer::query()
        .limit(3)
        .offset(9)
        .find_many(all, &tx)
        .await
        .unwrap();
    check("L654", &last.len());
    check("L655", &last.first().and_then(|d| d.name.clone()));
    check("L656", &last.get(1).and_then(|d| d.name.clone()));
}

#[tokio::test]
async fn finder__test_find_with_order_and_offset_past_the_ids_returns_empty() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let ids = Developer::query()
        .order_by(Developer::id.asc())
        .limit(3)
        .ids(&tx)
        .await
        .unwrap();
    check("L661", &ids.len());
    let unordered = Developer::query()
        .offset(9999)
        .find_many(ids.clone(), &tx)
        .await;
    check("L664", &unordered);
    let ordered = Developer::query()
        .order_by(Developer::id.asc())
        .offset(9999)
        .find_many(ids.clone(), &tx)
        .await;
    check("L667", &ordered);
    let equal = Developer::query()
        .order_by(Developer::id.asc())
        .offset(3)
        .find_many(ids, &tx)
        .await;
    check("L670", &equal);
}

#[tokio::test]
async fn finder__test_take_and_first_and_last_with_integer_should_use_sql_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, take) = capture(Topic::query().limit(3).all(&tx)).await;
    check_sql("L1075", &take);
    let (_, first) = capture(Topic::query().first_n(2, &tx)).await;
    check_sql("L1076", &first);
    let (_, last) = capture(Topic::query().last_n(5, &tx)).await;
    check_sql("L1077", &last);
}

#[tokio::test]
async fn finder__test_take_and_first_and_last_with_integer_should_return_an_array() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let array = serde_json::json!({ "__class": "Array" });
    let (take, sql) = capture(Topic::query().limit(5).all(&tx)).await;
    check("L1349", &take.map(|_| array.clone()));
    check_sql("L1349", &sql);
    let (first, sql) = capture(Topic::query().first_n(5, &tx)).await;
    check("L1350", &first.map(|_| array.clone()));
    check_sql("L1350", &sql);
    let (last, sql) = capture(Topic::query().last_n(5, &tx)).await;
    check("L1351", &last.map(|_| array.clone()));
    check_sql("L1351", &sql);
}

#[tokio::test]
async fn finder__test_nth_to_last_with_order_uses_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Topic::query().nth_last(1, &tx)).await;
    check_sql("L1045", &sql);
    let (_, sql) = capture(
        Topic::query()
            .order_by(Topic::updated_at.asc())
            .nth_last(1, &tx),
    )
    .await;
    check_sql("L1049", &sql);
}

#[tokio::test]
async fn finder__test_last_with_integer_and_order_should_use_sql_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Topic::query().order_by(Topic::title.asc()).last_n(5, &tx)).await;
    check("L1086", &sql.statements.len());
    check_sql("L1086", &sql);
}

#[tokio::test]
async fn finder__test_last_with_integer_and_reorder_should_use_sql_limit() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Topic::query().reorder(Topic::title.asc()).last_n(5, &tx)).await;
    check("L1092", &sql.statements.len());
    check_sql("L1092", &sql);
}

fn sorted_ids<M>(mut ids: Vec<Id<M>>) -> Vec<Id<M>> {
    ids.sort_by_key(|i| *i.get());
    ids
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_range() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let ids = Topic::filter(Topic::id.between(Id::new(1), Id::new(2)))
        .ids(&tx)
        .await
        .map(sorted_ids);
    check("L1430", &ids);
    let missing = Topic::filter(Topic::id.between(Id::new(2), Id::new(3)))
        .find(1, &tx)
        .await;
    check_err("L1431", &missing);
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_end_exclusive_range() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let closed = Topic::filter(Topic::id.between(Id::new(1), Id::new(3)))
        .ids(&tx)
        .await
        .map(sorted_ids);
    check("L1435", &closed);
    let half = Topic::filter(Topic::id.ge(Id::new(1)))
        .filter(Topic::id.lt(Id::new(3)))
        .ids(&tx)
        .await;
    check("L1436", &half.map(sorted_ids));
    let missing = Topic::filter(Topic::id.ge(Id::new(2)))
        .filter(Topic::id.lt(Id::new(3)))
        .find(3, &tx)
        .await;
    check_err("L1437", &missing);
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_multiple_ranges() {
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    let a = Comment::filter(Comment::id.between(Id::new(1), Id::new(3)))
        .filter(Comment::post_id.between(1, 2))
        .ids(&tx)
        .await;
    check("L1441", &a.map(sorted_ids));
    let b = Comment::filter(Comment::id.between(Id::new(1), Id::new(1)))
        .filter(Comment::post_id.between(1, 10))
        .ids(&tx)
        .await;
    check("L1442", &b.map(sorted_ids));
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_array_of_integers_and_ranges() {
    // `id: [1..2, 3, 5, 6..8, 9]` is an OR of ranges and an IN list.
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    let ids = Comment::filter(Cond::any_of([
        Comment::id.between(Id::new(1), Id::new(2)),
        Comment::id.in_list([3, 5, 9].map(Id::new)),
        Comment::id.between(Id::new(6), Id::new(8)),
    ]))
    .ids(&tx)
    .await;
    check("L1446", &ids.map(sorted_ids));
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_array_of_ranges() {
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    let ids = Comment::filter(Cond::any_of([
        Comment::id.between(Id::new(1), Id::new(2)),
        Comment::id.between(Id::new(6), Id::new(8)),
    ]))
    .ids(&tx)
    .await;
    check("L1450", &ids.map(sorted_ids));
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_open_ended_range() {
    // `-Float::INFINITY..3` has no lower bound.
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    let ids = Comment::filter(Comment::id.le(Id::new(3))).ids(&tx).await;
    check("L1454", &ids.map(sorted_ids));
}

#[tokio::test]
async fn finder__test_find_on_multiple_hash_conditions() {
    // The recorded row is a whole `Topic` (serialized `content`, see GAPS-PP `serialized-attribute`).
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let q = |title: &str, approved: bool| {
        Topic::filter(Topic::author_name.eq("David"))
            .filter(Topic::title.eq(title))
            .filter(Topic::replies_count.eq(1))
            .filter(Topic::approved.eq(approved))
    };
    let found = q("The First Topic", false).find(1, &tx).await;
    check("L1463", &found.map(|t| t.id));
    check_err("L1464", &q("The First Topic", true).find(1, &tx).await);
    check_err("L1465", &q("HHC", false).find(1, &tx).await);
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions() {
    // The recorded row is a whole `Topic` (serialized `content`, see GAPS-PP `serialized-attribute`).
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let found = Topic::filter(Topic::approved.eq(false)).find(1, &tx).await;
    check("L1380", &found.map(|t| t.id));
    check_err(
        "L1381",
        &Topic::filter(Topic::approved.eq(true)).find(1, &tx).await,
    );
}

#[tokio::test]
async fn finder__test_find_with_nil_inside_set_passed_for_attribute() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let rows = Company::filter(Company::client_of.is_null())
        .filter(Company::client_of.in_list([0i64; 0]))
        .order_by(Company::client_of.desc())
        .all(&tx)
        .await
        .map(|v| {
            v.into_iter()
                .filter_map(|c| c.client_of)
                .collect::<Vec<_>>()
        });
    check("L1874", &rows);
}

async fn included(david: bool, key: &str) {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let record = Id::<Customer>::new(if david { 1 } else { 4 });
    // The window holds the fixture read (`customers(:david)`) and then the probe.
    let (found, sql) = capture(async {
        Customer::find(record, &tx).await?;
        Customer::query()
            .filter(Customer::name.eq("David"))
            .contains(record, &tx)
            .await
    })
    .await;
    found.unwrap();
    check_sql(key, &sql);
}

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_with_match() {
    included(true, "L483").await;
}

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_without_match() {
    included(false, "L489").await;
}

#[tokio::test]
async fn finder__test_member_on_unloaded_relation_with_match() {
    included(true, "L563").await;
}

#[tokio::test]
async fn finder__test_member_on_unloaded_relation_without_match() {
    included(false, "L569").await;
}

#[tokio::test]
async fn finder__test_find_one_message_on_primary_key() {
    // `RecordNotFound` carries `id`, `primary_key` and `message` in Rails; `Error::NotFound`
    // names the model only, so the class and the model are what is checked.
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let missing = loco_orm_conformance::models::Car::find(Id::new(0), &tx).await;
    check_err("L1906", &missing);
    let model = match &missing {
        Err(Error::NotFound { model, .. }) => *model,
        _ => "",
    };
    check("L1911", &model);
}
