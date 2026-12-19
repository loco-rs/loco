//! `relations_test.rb`: rows once ruled n/a(R03) whose subject is raw text handed to `order` (unit XC, D2216).
//! `order(Arel.sql(..))` is `order(sql::raw_expr::<T>(text))`; `reverse_order` rewrites that text the way Rails'
//! `reverse_sql_order` does (a trailing `ASC` / `DESC` swapped, `DESC` appended, a function of several arguments or
//! `NULLS FIRST` / `LAST` is `IrreversibleOrderError`), where a sorted term (`.asc()`) only flips its direction.
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::hm::HmTopic;
use loco_orm_conformance::oracle::{check_err, check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn reversed(tx: &Transaction<'_>, text: &str) -> loco_orm::Result<Vec<HmTopic>> {
    HmTopic::query()
        .order(raw_expr::<String>(text))
        .reverse_order()
        .all()
        .on(tx)
        .await
}

#[tokio::test]
async fn relations__test_reverse_order_with_multiargument_function() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_err("L332", &reversed(&tx, "concat(author_name, title)").await);
    check_err(
        "L335",
        &reversed(&tx, "concat(lower(author_name), title)").await,
    );
    check_err(
        "L338",
        &reversed(&tx, "concat(author_name, lower(title))").await,
    );
    check_err(
        "L341",
        &reversed(&tx, "concat(lower(author_name), title, length(title)").await,
    );
}

#[tokio::test]
async fn relations__test_reverse_arel_assoc_order_with_multiargument_function() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let rows = HmTopic::query()
        .order(raw_expr::<String>("REPLACE(title, '', '')").asc())
        .reverse_order()
        .all()
        .on(&tx)
        .await;
    check_holds("L347", rows.is_ok());
}

#[tokio::test]
async fn relations__test_reverse_order_with_nulls_first_or_last() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_err("L353", &reversed(&tx, "title NULLS FIRST").await);
    check_err("L356", &reversed(&tx, "title  NULLS  FIRST").await);
    check_err("L359", &reversed(&tx, "title nulls last").await);
    check_err(
        "L362",
        &reversed(&tx, "title NULLS FIRST, author_name").await,
    );
    check_err(
        "L365",
        &reversed(&tx, "author_name, title nulls last").await,
    );
}
