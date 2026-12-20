//! Validation options (D2200): numericality checks come in Rails' order (the comparisons, then `odd` / `even`,
//! then `in`) whatever order they are written in, `in_range = a..=b` is one `:in` error ("must be in 1..5"), and
//! `when = f` / `unless = f` gate a field's rules like `if:` / `unless:`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;

fn refunding(d: &Draft<'_, Item>) -> bool {
    d.get(Item::status).as_deref() == Some("refund")
}

#[model(table_name = "xc_vo_items")]
pub struct Item {
    pub id: Id<Item>,
    #[validate(numericality(odd, greater_than = 0, allow_nil))]
    pub pages: Option<i32>,
    #[validate(numericality(in_range = 1..=5, allow_nil))]
    pub rating: Option<i32>,
    pub status: String,
    #[validate(presence, when = refunding)]
    pub reason: Option<String>,
    #[validate(presence, unless = refunding)]
    pub memo: Option<String>,
}

fn codes(r: Result<(), Error>) -> Vec<(String, String)> {
    match r {
        Ok(()) => vec![],
        Err(Error::Validation(e)) => e
            .details()
            .map(|(a, k, _)| (a.to_owned(), k.code().to_owned()))
            .collect(),
        Err(other) => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn options_follow_rails() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let one = |status: &str, pages, rating, reason: Option<&str>, memo: Option<&str>| {
        Item::new()
            .set(Item::pages, pages)
            .set(Item::rating, rating)
            .set(Item::status, status)
            .set(Item::reason, reason.map(str::to_owned))
            .set(Item::memo, memo.map(str::to_owned))
    };
    // 0 is not odd and not greater than 0: the comparison first, as Rails, though `odd` is written first
    assert_eq!(
        codes(
            one("ok", Some(0), None, None, Some("m"))
                .validate_with()
                .on(&db)
                .await
        ),
        [
            ("pages".to_owned(), "greater_than".to_owned()),
            ("pages".to_owned(), "odd".to_owned())
        ]
    );
    assert_eq!(
        codes(
            one("ok", None, Some(6), None, Some("m"))
                .validate_with()
                .on(&db)
                .await
        ),
        [("rating".to_owned(), "in".to_owned())]
    );
    let err = one("ok", None, Some(0), None, Some("m"))
        .validate_with()
        .on(&db)
        .await
        .unwrap_err();
    let Error::Validation(e) = err else { panic!() };
    assert_eq!(e.full_messages(), ["Rating must be in 1..5"]);
    // `when`: reason is required for a refund; `unless`: memo is required for anything else
    assert_eq!(
        codes(
            one("refund", None, None, None, None)
                .validate_with()
                .on(&db)
                .await
        ),
        [("reason".to_owned(), "blank".to_owned())]
    );
    assert_eq!(
        codes(
            one("ok", None, None, None, None)
                .validate_with()
                .on(&db)
                .await
        ),
        [("memo".to_owned(), "blank".to_owned())]
    );
}
