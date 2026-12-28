//! `fixtures_test.rb`: `ActiveRecord::FixtureSet.identify` and `composite_identify` (unit XN,
//! D3300). Symbols and strings are the same `&str` here, so `identifies_symbols` repeats the
//! string check.
use loco_orm::fixtures::{composite_identify, composite_identify_columns, identify, identify_uuid};
use loco_orm::model::Keyed;
use loco_orm_conformance::ar::cr::CrOrder as CpkOrder;
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn fixtures__test_identifies_strings() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L1336", &identify("foo"));
    check("L1337", &identify("FOO"));
}

#[tokio::test]
async fn fixtures__test_identifies_symbols() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L1341", &identify("foo"));
}

#[tokio::test]
async fn fixtures__test_identifies_consistently() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L1345", &identify("ruby"));
    check("L1346", &identify("sapphire_2"));
    check("L1348", &identify_uuid("daddy").to_string());
    check("L1349", &identify_uuid("sonny").to_string());
}

#[tokio::test]
async fn fixtures__test_composite_identify_resolves_to_same_values() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails returns a hash keyed by the names given; here the names are zipped on.
    let names = ["a", "b", "c"];
    let hash: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .zip(composite_identify("label", names.len()))
        .map(|(k, v)| ((*k).to_string(), serde_json::json!(v)))
        .collect();
    check("L1841", &serde_json::Value::Object(hash));
}

#[tokio::test]
async fn fixtures__test_composite_identify_returns_hash_with_key_names() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `composite_identify` answers the values in key order; the names are the model's.
    let key = CpkOrder::KEY_COLUMNS;
    let id = loco_orm::fixtures::composite_identify("order", key.len());
    let id: Vec<_> = key.iter().copied().zip(id).collect();
    check(
        "L1847",
        &id.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn fixtures__test_composite_identify_uses_same_hashing_algorithm_as_identify_for_first_attribute(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let ids = composite_identify("order", 2);
    check("L1854", &ids[0]);
    check("L1855", &ids[1]);
}

#[tokio::test]
async fn fixtures__test_composite_identify_hashes_one_label_to_same_values_irrespective_of_column_names(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let one = composite_identify_columns("order", &["first_attribute", "second_attribute"]);
    let two = composite_identify_columns("order", CpkOrder::KEY_COLUMNS);
    let (names, values): (Vec<_>, Vec<_>) = one.into_iter().unzip();
    let (two_names, two_values): (Vec<_>, Vec<_>) = two.into_iter().unzip();
    check("L1862", &two_values);
    oracle::check_held("L1862#0", &["assert_equal"], values == two_values);
    check("L1863", &two_names);
    oracle::check_held("L1863#0", &["refute_equal"], names != two_names);
}

#[tokio::test]
async fn fixtures__test_composite_identify_hashes_to_same_values_based_on_position_in_key() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let two = composite_identify("order", 2);
    let three = composite_identify("order", 3);
    check("L1871", &two[0]);
    check("L1872", &three[0]);
    check("L1873", &three[..2].to_vec());
}
