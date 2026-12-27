//! `relation/and_test.rb` (unit HY, D242): `Query::and`. The two rows that pass a hash or an
//! incompatible relation are `compile-fail` / `na` (a hash is not a `Query`).

use loco_orm_conformance::ar::rq::RqAuthor;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses` (`and_test.rb:8`).
const FIXTURES: &[&str] = &["authors", "author_addresses"];

/// The relation the oracle records: `{"__relation": class, "records": [..]}`.
fn relation<T: loco_orm_conformance::ser::Ser>(
    class: &str,
    rows: &loco_orm::Result<Vec<T>>,
) -> serde_json::Value {
    use loco_orm_conformance::ser::Ser;
    serde_json::json!({ "__relation": class, "records": rows.ser() })
}

#[tokio::test]
async fn relation__and__test_and() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `david, mary, bob = authors(:david, :mary, :bob)`.
    let david_and_mary =
        RqAuthor::filter(RqAuthor::id.in_list([Id::new(1), Id::new(2)])).order(RqAuthor::id);
    let mary_and_bob =
        RqAuthor::filter(RqAuthor::id.in_list([Id::new(2), Id::new(3)])).order(RqAuthor::id);
    check(
        "L16",
        &relation(
            "Author",
            &david_and_mary.and(mary_and_bob).all().on(&tx).await,
        ),
    );
}
