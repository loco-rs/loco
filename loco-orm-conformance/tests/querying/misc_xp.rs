//! R03 rows of `null_relation_test.rb`, `base_test.rb` and `relation/field_ordered_values_test.rb`
//! (unit XP, D3507): a raw `where` with a list is `raw::condition(..).bind_list(..)`;
//! `in_order_of("authors.name", ..)` over a join is the typed joined column.

use loco_orm::raw::condition;
use loco_orm_conformance::ar::rq::RqAuthor;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;
use serde_json::{Map, Value};

/// `where_values_hash` of a developer query as the Hash Rails prints (`salary` is the only
/// column these rows pin); a pinned column it cannot name shows as `__other`.
fn where_values(q: &Query<Developer>) -> Value {
    let hash = q.where_values_hash();
    let mut out = Map::new();
    if let Some(salary) = hash.get(Developer::salary) {
        out.insert("salary".into(), salary.ser());
    }
    if hash.len() > out.len() {
        out.insert("__other".into(), Value::Null);
    }
    Value::Object(out)
}

#[tokio::test]
async fn null_relation__test_null_relation_metadata_methods() {
    let cx = Cx::new(&["developers"]).await;
    let none = Developer::query().none();
    let sql = none.to_sql_inline(cx.db().dialect()).unwrap();
    check_match("L73", &sql, &regex::escape(" WHERE (1=0)"));
    check("L74", &where_values(&none));
}

#[tokio::test]
async fn null_relation__test_null_relation_where_values_hash() {
    let _cx = Cx::new(&["developers"]).await;
    let q = Developer::query()
        .none()
        .filter(Developer::salary.eq(100_000));
    check("L78", &where_values(&q));
}

#[tokio::test]
async fn base__test_quoting_arrays() {
    use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(fixtures::topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    let ids = topic.related(Topic::replies).ids().on(&tx).await.unwrap();
    // `Reply.all.merge!(where: ["id IN (?)", ids])`
    let found = Reply::query()
        .merge(Reply::filter(condition("id IN (?)").bind_list(ids)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let replies = topic.related(Topic::replies).size().on(&tx).await.unwrap();
    check("L1256", &found.len());
    check("L1256#0", &replies);
    let none = Reply::query()
        .merge(Reply::filter(
            condition("id IN (?)").bind_list(Vec::<i64>::new()),
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1259", &none.len());
}

/// `Book` (`book.rb`): `belongs_to :author`.
#[model(table_name = "books")]
#[belongs_to(author: RqAuthor, foreign_key = author_id)]
pub struct XpBook {
    pub id: Id<XpBook>,
    pub author_id: Option<Id<RqAuthor>>,
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_associations() {
    let cx = Cx::new(&["authors", "books"]).await;
    let tx = cx.tx().await;
    RqAuthor::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    XpBook::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    for name in ["John", "Bob", "Anna"] {
        let author = RqAuthor::new()
            .set(RqAuthor::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        XpBook::new()
            .set(XpBook::author_id, Some(author.id))
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let order = ["Bob", "Anna", "John"].map(str::to_owned);
    // `Book.joins(:author).in_order_of("authors.name", order)` and `(:"authors.name", order)`:
    // one typed column for both spellings.
    for key in ["L107", "L110"] {
        let books = XpBook::query()
            .joins(XpBook::author)
            .in_order_of(RqAuthor::name, order.clone())
            .all()
            .on(&tx)
            .await
            .unwrap();
        let mut names = Vec::new();
        for book in &books {
            let author = book.related(XpBook::author).first().on(&tx).await.unwrap();
            names.push(author.map(|a| a.name).unwrap_or_default());
        }
        check(key, &names);
    }
}
