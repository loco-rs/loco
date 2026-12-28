//! `relations_test.rb`: `first_or_create`, `first_or_create!` (unit R2, D171).
//!
//! `first_or_create` is `Query::first_or_create`, which returns the row and whether it was
//! created. Rails' `first_or_create` hands back an unsaved record when the validation fails and
//! `first_or_create!` raises; a typed `create` is the error in both, so `persisted?` is
//! `is_ok()`. `assert_kind_of` is left out by name (the type says it). A block that sets
//! attributes is the `new` argument; `enable_count` / `total_count` (an `after_create` counter
//! on `Bird`) is not part of the typed model, so the block rows are ported without it.

use loco_orm_conformance::ar::assoc::y1::YBird;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// Why `assert_kind_of Bird, bird` is not asked.
const A_BIRD: &str = "a row of a `YBird` query is a `YBird` by its type";

/// Why `assert_kind_of Array, birds` is not asked.
const A_VEC: &str = "`first_or_create_many` answers a `Vec` by its type";

fn green() -> Query<YBird> {
    YBird::query().filter(YBird::color.eq("green"))
}

#[tokio::test]
async fn relations__test_first_or_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parrot = green()
        .first_or_create(YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await;
    unchecked("L1388", &["assert_kind_of"], A_BIRD);
    check("L1389", &parrot.is_ok());
    let (parrot, _) = parrot.unwrap();
    check("L1390", &parrot.name);
    check("L1391", &parrot.color);
    let same = green()
        .first_or_create(YBird::new().set(YBird::name, "parakeet"))
        .on(&tx)
        .await;
    unchecked("L1394", &["assert_kind_of"], A_BIRD);
    check("L1395", &same.is_ok());
    check("L1396", &same.map(|(b, _)| b).ok());
    let canary = YBird::query()
        .filter(YBird::color.is_distinct_from("green"))
        .first_or_create(YBird::new().set(YBird::name, "canary"))
        .on(&tx)
        .await
        .unwrap()
        .0;
    check("L1399", &canary.name);
    check("L1400", &canary.color);
}

#[tokio::test]
async fn relations__test_first_or_create_with_no_parameters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The name is required: Rails answers the unsaved bird, loco-orm the validation error.
    let parrot = green().first_or_create(YBird::new()).on(&tx).await;
    unchecked(
        "L1405",
        &["assert_kind_of"],
        "a row that is not stored is an error, not a record",
    );
    let refused = matches!(parrot, Err(loco_orm::Error::Validation(_)));
    let stored = YBird::query().count().on(&tx).await.unwrap();
    check("L1406#0", &(refused && stored == 0));
    // The unsaved bird itself, with the scope's color, is what `build` gives.
    let unsaved = loco_orm::OrNew::New(green().build(YBird::new()));
    check("L1406#0", &unsaved.new_record());
    check("L1407", &unsaved.get(YBird::color));
}

#[tokio::test]
async fn relations__test_first_or_create_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let several = green()
        .first_or_create_many([
            YBird::new().set(YBird::name, "parrot"),
            YBird::new().set(YBird::name, "parakeet"),
        ])
        .on(&tx)
        .await
        .unwrap();
    unchecked("L1429", &["assert_kind_of"], A_VEC);
    for bird in &several {
        check("L1430", &(*bird.id.get() > 0));
    }
    let same = green()
        .first_or_create_many([
            YBird::new().set(YBird::name, "hummingbird"),
            YBird::new().set(YBird::name, "macaw"),
        ])
        .on(&tx)
        .await
        .unwrap();
    // `assert_kind_of Bird, same_parrot`: one bird, not the two of the list.
    check_held("L1433", &["assert_kind_of"], same.len() == 1);
    check("L1434", &same.first().cloned());
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_valid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parrot = green()
        .first_or_create(YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await;
    unchecked("L1439", &["assert_kind_of"], A_BIRD);
    check("L1440", &parrot.is_ok());
    let (parrot, _) = parrot.unwrap();
    check("L1441", &parrot.name);
    check("L1442", &parrot.color);
    let same = green()
        .first_or_create(YBird::new().set(YBird::name, "parakeet"))
        .on(&tx)
        .await;
    unchecked("L1445", &["assert_kind_of"], A_BIRD);
    check("L1446", &same.is_ok());
    check("L1447", &same.map(|(b, _)| b).ok());
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_invalid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let r = green()
        .first_or_create(YBird::new().set(YBird::pirate_id, 1))
        .on(&tx)
        .await;
    check_err("L1451", &r);
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_no_parameters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let r = green().first_or_create(YBird::new()).on(&tx).await;
    check_err("L1455", &r);
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_invalid_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `first_or_create! { |bird| bird.pirate_id = 1 }`: the block runs only when a row is built.
    let r = green()
        .first_or_create_with(|| YBird::new().set(YBird::pirate_id, 1))
        .on(&tx)
        .await;
    check_err("L1476", &r);
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_valid_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let several = green()
        .first_or_create_many([
            YBird::new().set(YBird::name, "parrot"),
            YBird::new().set(YBird::name, "parakeet"),
        ])
        .on(&tx)
        .await
        .unwrap();
    unchecked("L1483", &["assert_kind_of"], A_VEC);
    for bird in &several {
        check("L1484", &(*bird.id.get() > 0));
    }
    let same = green()
        .first_or_create_many([
            YBird::new().set(YBird::name, "hummingbird"),
            YBird::new().set(YBird::name, "macaw"),
        ])
        .on(&tx)
        .await
        .unwrap();
    check_held("L1487", &["assert_kind_of"], same.len() == 1);
    check("L1488", &same.first().cloned());
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_invalid_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The second element has no name: the call raises.
    let r = green()
        .first_or_create_many([
            YBird::new().set(YBird::name, "parrot"),
            YBird::new().set(YBird::pirate_id, 1),
        ])
        .on(&tx)
        .await;
    check_err("L1492", &r);
}

#[tokio::test]
async fn relations__test_find_or_create_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = YBird::query().find_by(YBird::name.eq("bob")).on(&tx).await;
    check("L1535", &none.unwrap());
    let bird = YBird::query()
        .find_or_create_by(YBird::name.eq("bob"), YBird::new())
        .on(&tx)
        .await;
    check("L1538", &bird.is_ok());
    let again = YBird::query()
        .find_or_create_by(YBird::name.eq("bob"), YBird::new())
        .on(&tx)
        .await;
    check("L1540", &again.map(|(b, _)| b).ok());
}

#[tokio::test]
async fn relations__test_find_or_create_by_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = YBird::query().find_by(YBird::name.eq("bob")).on(&tx).await;
    check("L1575", &none.unwrap());
    // The block sets `color`: it is the `new` argument.
    let bird = YBird::query()
        .find_or_create_by(
            YBird::name.eq("bob"),
            YBird::new().set(YBird::color, "blue"),
        )
        .on(&tx)
        .await;
    check("L1580", &bird.is_ok());
    let (bird, _) = bird.unwrap();
    check("L1581", &bird.name);
    check("L1582", &bird.color);
    let again = YBird::query()
        .find_or_create_by(
            YBird::name.eq("bob") & YBird::color.eq("blue"),
            YBird::new(),
        )
        .on(&tx)
        .await;
    check("L1584", &again.map(|(b, _)| b).ok());
}

#[tokio::test]
async fn relations__test_create_or_find_by_should_not_raise_due_to_validation_errors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let r = YBird::query()
        .create_or_find_by(YBird::color.eq("green"), YBird::new())
        .on(&tx)
        .await;
    check("L1657", &matches!(r, Err(loco_orm::Error::Validation(_))));
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_bang_should_raise_due_to_validation_errors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let r = YBird::query()
        .create_or_find_by(YBird::color.eq("green"), YBird::new())
        .on(&tx)
        .await;
    check_err("L1692", &r);
}
