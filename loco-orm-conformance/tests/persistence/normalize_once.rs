//! `normalized_attribute_test.rb` `test_minimizes_number_of_times_normalization_is_applied` (unit XB,
//! D2142): a value is normalized once, when it is written; reading it back, and saving the value
//! that was just normalized, do not normalize it again.
#![allow(non_snake_case)]

use loco_orm_conformance::prelude::*;

/// `name.succ` for the digit strings the test uses.
fn succ(name: String) -> Option<String> {
    let n: u64 = name.parse().ok()?;
    Some((n + 1).to_string())
}

#[model(table = "aircraft")]
pub struct CountApplied {
    pub id: Id<CountApplied>,
    #[column(normalize = succ)]
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
}

#[tokio::test]
async fn normalized_attribute__test_minimizes_number_of_times_normalization_is_applied() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let aircraft = CountApplied::new().name("0").create(&tx).await.unwrap();
    check("L69", &aircraft.name);
    // `aircraft.name = "0"`, then `save`: the written value is normalized once.
    let aircraft = aircraft.change().name("0").update(&tx).await.unwrap();
    check("L72", &aircraft.name);
    // The recorder reads `aircraft.name` after the later `replace("0")` mutated that very string, so
    // the recorded value is "0"; the assertion itself (expected "1") held.
    loco_orm_conformance::oracle::check_held("L74", &["assert_equal"], aircraft.name.as_deref() == Some("1"));
    // `aircraft.name.replace("0")`: the loaded value changed in place, as a plain field write.
    let mut aircraft = aircraft;
    aircraft.name = Some("0".to_owned());
    check("L77", &aircraft.name);
    // `aircraft.save` writes the in-place change, normalized.
    let saved = aircraft
        .change()
        .name("0")
        .update(&tx)
        .await
        .unwrap();
    check("L79", &saved.name);
}
