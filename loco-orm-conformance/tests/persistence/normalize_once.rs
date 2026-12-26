//! `normalized_attribute_test.rb` `test_minimizes_number_of_times_normalization_is_applied` (unit XB,
//! D2142): a value is normalized once, when it is written; reading it back, and saving the value
//! that was just normalized, do not normalize it again.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `name.succ` for the digit strings the test uses.
#[allow(
    clippy::needless_pass_by_value,
    reason = "a normalizer has the fixed signature fn(String) -> Option<String>"
)]
fn succ(name: String) -> Option<String> {
    let n: u64 = name.parse().ok()?;
    Some((n + 1).to_string())
}

#[model(table_name = "aircraft")]
pub struct CountApplied {
    pub id: Id<CountApplied>,
    #[column(normalize = succ)]
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
}

#[tokio::test]
async fn normalized_attribute__test_minimizes_number_of_times_normalization_is_applied() {
    if known_gap(OracleDialect::Sqlite, "changeset-reads-unnormalized")
        || known_gap(OracleDialect::Postgres, "changeset-reads-unnormalized")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let aircraft = CountApplied::new()
        .set(CountApplied::name, "0")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L69", &aircraft.name);
    // `aircraft.name = "0"`: the assigned value reads back normalized, before any save.
    let assigned = aircraft.change().set(CountApplied::name, "0");
    check("L72", &assigned.attribute(CountApplied::name));
    // `aircraft.save`
    let aircraft = assigned.update().on(&tx).await.unwrap();
    // The recorder reads `aircraft.name` after the later `replace("0")` mutated that very string, so
    // the recorded value is "0"; the assertion itself (expected "1") held.
    loco_orm_conformance::oracle::check_held(
        "L74",
        &["assert_equal"],
        aircraft.name.as_deref() == Some("1"),
    );
    // `aircraft.name.replace("0")`: the loaded value changed in place, as a plain field write.
    let mut aircraft = aircraft;
    aircraft.name = Some("0".to_owned());
    check("L77", &aircraft.name);
    // `aircraft.save` writes the in-place change, normalized.
    let saved = aircraft
        .change()
        .set(CountApplied::name, "0")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L79", &saved.name);
}

/// `normalizes :json_options, with: -> options { options.transform_keys(&:downcase) }`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "a normalizer has the fixed signature fn(T) -> Option<T>"
)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "a normalizer returns Option<T>: None skips the write"
)]
fn downcase_keys(
    options: loco_orm::types::Json<serde_json::Value>,
) -> Option<loco_orm::types::Json<serde_json::Value>> {
    let serde_json::Value::Object(map) = options.0 else {
        return Some(options);
    };
    Some(loco_orm::types::Json(serde_json::Value::Object(
        map.into_iter()
            .map(|(k, v)| (k.to_lowercase(), v))
            .collect(),
    )))
}

#[model(table_name = "admin_users")]
pub struct NormalizedAdminUser {
    pub id: Id<NormalizedAdminUser>,
    #[column(normalize = downcase_keys)]
    pub json_options: Option<loco_orm::types::Json<serde_json::Value>>,
}

#[tokio::test]
async fn normalized_attribute__test_normalizes_json_attribute_changed_in_place_after_loading_from_database(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let created = NormalizedAdminUser::new()
        .set(
            NormalizedAdminUser::json_options,
            Some(loco_orm::types::Json(serde_json::json!({ "FOO": "bar" }))),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = NormalizedAdminUser::find(created.id).on(&tx).await.unwrap();
    // `admin_user.json_options["BAZ"] = "qux"`: the loaded document changed in place.
    let mut tracked = loco_orm::write::tracked::Tracked::new(found);
    if let Some(loco_orm::types::Json(serde_json::Value::Object(map))) =
        tracked.json_options.as_mut()
    {
        map.insert("BAZ".to_owned(), serde_json::json!("qux"));
    }
    // `admin_user.validate` normalizes what changed.
    tracked.normalize_changed_in_place();
    check("L60", &tracked.json_options.as_ref().map(|j| &j.0));
}
