//! Querymethods steps Q01..Q18 (D1931): `or` with joins, `rewhere`, `reorder`, `reselect`, `unscope`, `only` /
//! `except`, `extending`, `excluding` / `without`, `in_order_of`, `invert_where`, `merge`, `and`, `none`, and the
//! refusal of an `or` between relations that differ in more than their conditions.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::Clause;
use serde_json::{json, Value};

use crate::schema::{Author, Book};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Q01" => q01, "Q02" => q02, "Q03" => q03, "Q04" => q04, "Q05" => q05, "Q06" => q06,
    "Q07" => q07, "Q08" => q08, "Q09" => q09, "Q10" => q10, "Q11" => q11, "Q12" => q12,
    "Q13" => q13, "Q14" => q14, "Q15" => q15, "Q16" => q16, "Q17" => q17, "Q18" => q18,
}

async fn ids<S, I>(q: Query<Book, S>, db: &Db) -> Vec<i64>
where
    Book: loco_orm::scope::Within<S, I>,
{
    q.order_by(Book::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

/// The ids in the order the query itself gives them (no order added).
async fn raw_ids<S, I>(q: Query<Book, S>, db: &Db) -> Vec<i64>
where
    Book: loco_orm::scope::Within<S, I>,
{
    q.ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

fn bid(n: i64) -> Id<Book> {
    Id::from(n)
}

fn aid(n: i64) -> Id<Author> {
    Id::from(n)
}

/// Q01 `or` between two relations with the same join.
async fn q01(db: &Db) -> Value {
    let a = || Book::query().join(Book::author);
    json!(
        ids(
            a().filter(Author::name.eq("Ann"))
                .or(a().filter(Book::status.eq("draft"))),
            db
        )
        .await
    )
}

/// Q02 `or` with a left join and an IS NULL.
async fn q02(db: &Db) -> Value {
    let a = || Book::query().left_join(Book::author);
    json!(
        ids(
            a().filter(Book::rating.is_null())
                .or(a().filter(Author::name.eq("bob"))),
            db
        )
        .await
    )
}

/// Q03 `rewhere` replaces the condition on the same column and keeps the others.
async fn q03(db: &Db) -> Value {
    json!({
        "same_column": ids(Book::filter(Book::status.eq("draft")).rewhere(Book::status.eq("published")), db).await,
        "other_column": ids(Book::filter(Book::status.eq("draft")).rewhere(Book::author_id.eq(aid(1))), db).await,
        "both_kept": ids(Book::filter(Book::status.eq("draft") & Book::author_id.eq(aid(1))).rewhere(Book::status.eq("archived")), db).await,
    })
}

/// Q04 `reorder` replaces the order.
async fn q04(db: &Db) -> Value {
    json!({
        "reordered": raw_ids(Book::query().order_by(Book::title).reorder(Book::id.desc()), db).await,
        "added": raw_ids(Book::query().order_by(Book::status).order_by(Book::id.desc()), db).await,
    })
}

/// Q05 `reselect` replaces the select list.
async fn q05(db: &Db) -> Value {
    let rows: Vec<(Id<Book>, Option<i32>)> = Book::filter(Book::author_id.eq(aid(2)))
        .order_by(Book::id)
        .reselect((Book::id, Book::rating))
        .all(db)
        .await
        .unwrap();
    let titles: Vec<String> = Book::filter(Book::author_id.eq(aid(2)))
        .order_by(Book::id)
        .select(Book::title)
        .all(db)
        .await
        .unwrap();
    json!({"reselect": rows.into_iter().map(|(i, r)| json!([i.into_inner(), r])).collect::<Vec<_>>(), "select": titles})
}

/// Q06 `unscope` of the whole where, of one column, of the order.
async fn q06(db: &Db) -> Value {
    let q = || {
        Book::filter(Book::status.eq("draft") & Book::author_id.eq(aid(1))).order_by(Book::title)
    };
    json!({
        "where": ids(q().unscope(Clause::Where), db).await,
        "column": ids(q().unscope(Book::status), db).await,
        "order": q().unscope(Clause::Order).ids(db).await.unwrap().len(),
        "limit": ids(Book::query().limit(2).unscope(Clause::Limit), db).await,
    })
}

/// Q07 `only` and `except`.
async fn q07(db: &Db) -> Value {
    let q = || {
        Book::filter(Book::status.eq("draft"))
            .order_by(Book::id.desc())
            .limit(2)
    };
    let mut except_order = raw_ids(q().unscope(Clause::Order), db).await;
    except_order.sort_unstable();
    json!({
        "only_where": ids(q().only([Clause::Where]), db).await,
        "only_order_limit": raw_ids(q().only([Clause::Order, Clause::Limit]), db).await,
        "except_order": except_order,
        "except_where_limit": ids(q().unscope((Clause::Where, Clause::Limit)), db).await,
    })
}

/// Q08 `extending`: a module of methods on the relation (here a trait).
trait Bookshelf {
    fn drafts(self) -> Self;
}
impl Bookshelf for Query<Book, Book> {
    fn drafts(self) -> Self {
        self.filter(Book::status.eq("draft"))
    }
}

async fn q08(db: &Db) -> Value {
    json!(ids(Book::filter(Book::author_id.eq(aid(1))).drafts(), db).await)
}

/// Q09 `excluding` / `without`.
async fn q09(db: &Db) -> Value {
    let one = Book::find(bid(1), db).await.unwrap();
    let two = Book::find(bid(2), db).await.unwrap();
    json!({
        "one": ids(Book::query().excluding([&one]), db).await,
        "two": ids(Book::query().excluding([&one, &two]), db).await,
        "narrowed": ids(Book::filter(Book::author_id.eq(aid(1))).excluding([&one]), db).await,
        "none": ids(Book::query().excluding(Vec::<&Book>::new()), db).await,
    })
}

/// Q10 `in_order_of` after a where, and with the order it adds to.
async fn q10(db: &Db) -> Value {
    json!({
        "filtered": raw_ids(Book::filter(Book::author_id.eq(aid(1))).in_order_of(Book::status, ["archived", "draft"]).order_by(Book::id), db).await,
        "after_order": raw_ids(Book::query().order_by(Book::author_id.desc()).in_order_of(Book::status, ["published", "archived"]).order_by(Book::id), db).await,
    })
}

/// Q11 `invert_where`.
async fn q11(db: &Db) -> Value {
    json!({
        "two": ids(Book::filter(Book::status.eq("draft") & Book::author_id.eq(aid(1))).invert_where(), db).await,
        "null": ids(Book::filter(Book::rating.is_null()).invert_where(), db).await,
        "twice": ids(Book::filter(Book::status.eq("draft")).invert_where().invert_where(), db).await,
    })
}

/// Q12 `invert_where` after `or`.
async fn q12(db: &Db) -> Value {
    json!(
        ids(
            Book::filter(Book::status.eq("draft"))
                .or(Book::filter(Book::author_id.eq(aid(3))))
                .invert_where(),
            db
        )
        .await
    )
}

/// Q13 `merge` replaces a condition on the same column.
async fn q13(db: &Db) -> Value {
    json!({
        "same": ids(Book::filter(Book::status.eq("draft")).merge(Book::filter(Book::status.eq("published"))), db).await,
        "other": ids(Book::filter(Book::status.eq("draft")).merge(Book::filter(Book::author_id.eq(aid(2)))), db).await,
    })
}

/// Q14 `and` of two relations.
async fn q14(db: &Db) -> Value {
    json!(
        ids(
            Book::filter(Book::status.eq("draft")).and(Book::filter(Book::author_id.eq(aid(1)))),
            db
        )
        .await
    )
}

/// Q15 `none` with `or`.
async fn q15(db: &Db) -> Value {
    json!({
        "none_or": ids(Book::query().none().or(Book::filter(Book::status.eq("draft"))), db).await,
        "or_none": ids(Book::filter(Book::status.eq("draft")).or(Book::query().none()), db).await,
        "none_count": Book::query().none().count(db).await.unwrap(),
    })
}

/// Q16 `where.not` after `rewhere`, and `unscope` of a column then `where` again.
async fn q16(db: &Db) -> Value {
    json!({
        "not_then_rewhere": ids(Book::filter(!Book::status.eq("draft")).rewhere(Book::status.eq("archived")), db).await,
        "unscope_then_where": ids(Book::filter(Book::status.eq("draft")).unscope(Book::status).filter(Book::author_id.eq(aid(3))), db).await,
    })
}

/// Q17 `reorder` then `reverse_order`, and `regroup`.
async fn q17(db: &Db) -> Value {
    let counts: Vec<(Id<Author>, i64)> = Book::query()
        .group_by(Book::status)
        .regroup(Book::author_id)
        .order_by(Book::author_id)
        .select((Book::author_id, loco_orm::sql::count()))
        .all(db)
        .await
        .unwrap();
    json!({
        "reversed": raw_ids(Book::query().order_by(Book::title).reorder(Book::position).reverse_order(), db).await,
        "regrouped": counts.into_iter().map(|(a, c)| [a.into_inner(), c]).collect::<Vec<_>>(),
    })
}

/// Q18 `or` between relations that differ in more than their conditions is refused.
async fn q18(db: &Db) -> Value {
    let refused = Book::query()
        .limit(1)
        .or(Book::filter(Book::status.eq("draft")))
        .ids(db)
        .await;
    json!(refused.is_err())
}
