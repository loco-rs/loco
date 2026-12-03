//! `migration/index_test.rb`.
//!
//! Setup (`index_test.rb:15`): `testings` with `foo`, `bar`, `first_name`,
//! `last_name`, `key` and `administrator`. `connection.index_exists?` is a raw
//! catalog read. loco-orm's `remove_index` takes the index's definition (columns,
//! and the name when it was given one) rather than Rails' `column:` / `name:`.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null().limit(100);
            t.string("bar").null().limit(100);
            t.string("first_name").null();
            t.string("last_name").null().limit(100);
            t.string("key").null().limit(100);
            t.boolean("administrator").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__index__test_add_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L238",
        &m.catalog().index_exists("testings", &["last_name"]).await,
    );
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check(
        "L240",
        &m.catalog().index_exists("testings", &["last_name"]).await,
    );

    // The rest of the Rails test only has to run without raising. `length:` and
    // `order:` have no loco-orm counterpart and are left out.
    m.apply(|s| {
        s.add_index("testings", ["last_name", "first_name"]);
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", "key").unique();
        s.remove_index("testings", "key").unique();
        s.add_index("testings", "key").name("key_idx").unique();
        s.remove_index("testings", "key").name("key_idx").unique();
        s.add_index("testings", ["last_name", "first_name", "administrator"])
            .name("named_admin");
        s.remove_index("testings", ["last_name", "first_name", "administrator"])
            .name("named_admin");
    })
    .await
    .unwrap_or_else(|e| panic!("add/remove_index: {e}"));
}
