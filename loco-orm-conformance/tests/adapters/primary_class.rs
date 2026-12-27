//! `primary_class_test.rb`: which class is the application's primary class (D3630, overruling D2134).
//! A class family is a `Base`; the registry knows which one is the primary class (`ActiveRecord::Base`,
//! `ApplicationRecord`, or the one named with `primary_abstract_class`), and a primary class that
//! connects shares `ActiveRecord::Base`'s pool.
use loco_orm::{Base, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_held, check_raised};
use loco_orm_conformance::prelude::*;

const PRIMARY_APP: Base = Base("PrimaryClassTest::PrimaryAppRecord");
const ANOTHER: Base = Base("PrimaryClassTest::AnotherAppRecord");

fn all_three(r: &Registry, base: Base, keys: [&str; 3]) {
    check_held(keys[0], &["assert_predicate"], r.primary_class(base));
    check_held(
        keys[1],
        &["assert_predicate"],
        r.application_record_class(base),
    );
    check_held(keys[2], &["assert_predicate"], r.abstract_class(base));
}

/// A second database of the suite's configuration, with a pool of its own.
async fn another_db(cx: &Cx) -> loco_orm::Db {
    let url = if cx.db().dialect() == loco_orm::Dialect::Postgres {
        std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
    } else {
        let path = std::env::temp_dir().join(format!("loco_orm_pc_{}.db", std::process::id()));
        format!("sqlite://{}?mode=rwc", path.display())
    };
    loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url))
        .await
        .unwrap()
}

#[tokio::test]
async fn primary_class__test_application_record_is_used_if_no_primary_class_is_set() {
    let _cx = Cx::new(&[]).await;
    let r = Registry::new();
    all_three(&r, Base::APPLICATION_RECORD, ["L26", "L27", "L28"]);
}

#[tokio::test]
async fn primary_class__test_primary_class_and_primary_abstract_class_behavior() {
    let _cx = Cx::new(&[]).await;
    let r = Registry::new().primary_abstract_class(PRIMARY_APP).unwrap();
    all_three(&r, PRIMARY_APP, ["L37", "L38", "L39"]);
    check_held("L41", &["refute_predicate"], !r.primary_class(ANOTHER));
    check_held(
        "L42",
        &["refute_predicate"],
        !r.application_record_class(ANOTHER),
    );
    check_held("L43", &["assert_predicate"], r.abstract_class(ANOTHER));
    check_held("L45", &["assert_predicate"], r.primary_class(Base::ROOT));
    check_held(
        "L46",
        &["refute_predicate"],
        !r.application_record_class(Base::ROOT),
    );
    check_held("L47", &["refute_predicate"], !r.abstract_class(Base::ROOT));
}

#[tokio::test]
async fn primary_class__test_primary_abstract_class_cannot_be_reset() {
    let _cx = Cx::new(&[]).await;
    let r = Registry::new().primary_abstract_class(PRIMARY_APP).unwrap();
    let refused = r.primary_abstract_class(ANOTHER).err();
    check_raised(
        "L55",
        "ArgumentError",
        refused.as_ref().map(loco_orm::Error::label),
    );
}

#[tokio::test]
async fn primary_class__test_primary_abstract_class_is_used_over_application_record_if_set() {
    let _cx = Cx::new(&[]).await;
    let r = Registry::new().primary_abstract_class(PRIMARY_APP).unwrap();
    all_three(&r, PRIMARY_APP, ["L66", "L67", "L68"]);
    check_held(
        "L70",
        &["refute_predicate"],
        !r.primary_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L71",
        &["refute_predicate"],
        !r.application_record_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L72",
        &["assert_predicate"],
        r.abstract_class(Base::APPLICATION_RECORD),
    );
    check_held("L74", &["assert_predicate"], r.primary_class(Base::ROOT));
    check_held(
        "L75",
        &["refute_predicate"],
        !r.application_record_class(Base::ROOT),
    );
    check_held("L76", &["refute_predicate"], !r.abstract_class(Base::ROOT));
}

#[tokio::test]
async fn primary_class__test_setting_primary_abstract_class_explicitly_wins_over_application_record_set_implicitly(
) {
    let _cx = Cx::new(&[]).await;
    let r = Registry::new();
    all_three(&r, Base::APPLICATION_RECORD, ["L85", "L86", "L87"]);
    let r = r.primary_abstract_class(PRIMARY_APP).unwrap();
    all_three(&r, PRIMARY_APP, ["L91", "L92", "L93"]);
    check_held(
        "L95",
        &["refute_predicate"],
        !r.primary_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L96",
        &["refute_predicate"],
        !r.application_record_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L97",
        &["assert_predicate"],
        r.abstract_class(Base::APPLICATION_RECORD),
    );
}

fn shares_pool(r: &Registry, base: Base) -> bool {
    let scope = Scope::new();
    match (r.route(Base::ROOT, &scope), r.route(base, &scope)) {
        (Ok(root), Ok(other)) => {
            root.pool_id() == other.pool_id() && r.connection_specification_name(base) == Base::ROOT
        }
        _ => false,
    }
}

#[tokio::test]
async fn primary_class__test_application_record_shares_a_connection_with_active_record_by_default()
{
    let cx = Cx::new(&[]).await;
    let other = another_db(&cx).await;
    let r = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, cx.db().clone())
        .connect(Base::APPLICATION_RECORD, ShardKey::DEFAULT, other);
    check_held(
        "L109",
        &["assert_predicate"],
        r.primary_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L110",
        &["assert_predicate"],
        r.application_record_class(Base::APPLICATION_RECORD),
    );
    check_held(
        "L111",
        &["assert_equal"],
        shares_pool(&r, Base::APPLICATION_RECORD),
    );
}

#[tokio::test]
async fn primary_class__test_application_record_shares_a_connection_with_the_primary_abstract_class_if_set(
) {
    let cx = Cx::new(&[]).await;
    let other = another_db(&cx).await;
    let r = Registry::new()
        .primary_abstract_class(PRIMARY_APP)
        .unwrap()
        .connect(Base::ROOT, ShardKey::DEFAULT, cx.db().clone())
        .connect(PRIMARY_APP, ShardKey::DEFAULT, other);
    check_held("L124", &["assert_predicate"], r.primary_class(PRIMARY_APP));
    check_held(
        "L125",
        &["assert_predicate"],
        r.application_record_class(PRIMARY_APP),
    );
    check_held("L126", &["assert_predicate"], r.abstract_class(PRIMARY_APP));
    check_held("L127", &["assert_equal"], shares_pool(&r, PRIMARY_APP));
}
