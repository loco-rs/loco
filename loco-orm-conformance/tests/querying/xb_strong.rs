//! The `*_with_strong_parameters` rows (unit XB, D2144). Rails refuses an unpermitted
//! `ProtectedParams` and takes a permitted one; loco-orm's conditions are typed, so the refusal
//! is a compile-fail row (`tests/ui/forbidden_attributes_protection__*`, D2142) and these ports
//! check what the permitted (typed) condition answers.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::Author;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__where__test_where_with_strong_parameters() {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `Author.where(params.permit!).first` with `name: author.name`. The refusal of parameters that are not permitted,
    // which the test is about, cannot happen here: see the reason below.
    let first = Author::query()
        .filter(Author::name.eq("David"))
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L505", &first);
    unchecked(
        "L504",
        &["assert_raises"],
        "a condition names a column and a value; no call takes a hash of request parameters",
    );
}

#[tokio::test]
async fn calculations__test_having_with_strong_parameters() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    unchecked(
        "L1508",
        &["assert_raises"],
        "`having` takes a typed condition: unpermitted parameters are no value it accepts",
    );
    // `Account.group(:id).having(params.permit!)` with `credit_limit: "50"`
    let limits: Vec<Option<i32>> = Account::query()
        .group(Account::id)
        .having(Account::credit_limit.eq(50))
        .select(Account::credit_limit)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1513", &limits.first().copied().flatten());
    check("L1514", &limits.get(1).copied().flatten());
    check("L1515", &limits.get(2).copied().flatten());
}

#[model(table_name = "subscribers")]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(Subscriber);

#[tokio::test]
async fn finder__test_exists_with_strong_parameters() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Subscriber.exists?(ProtectedParams.new(nick: "foo").permit!)`
    check(
        "L258",
        &Subscriber::query()
            .filter(Subscriber::nick.eq("foo"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    Subscriber::new()
        .set(Subscriber::nick, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L262",
        &Subscriber::query()
            .filter(Subscriber::nick.eq("foo"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    unchecked(
        "L264",
        &["assert_raises"],
        "`exists?` takes a typed condition: unpermitted parameters are no value it accepts",
    );
}
