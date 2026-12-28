//! `connection_handling_test.rb` (D2943): `with_connection`, `lease_connection` and `connection` on the task-scoped lease of a pool
//! (`Db::connection_pool()`). A task's lease is the pool's `active_connection?`; `lease_connection` makes it permanent; `with_connection`
//! gives a temporary one back, and `with_connection(prevent_permanent_checkout: true)` leaves the lease as sticky as it found it.
use loco_orm::connection_pool::{
    set_permanent_connection_checkout, LeasedConnection, PermanentCheckout,
};
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `assert_same` of two connection objects, which the trace holds as opaque: the same slot.
const fn same(a: &LeasedConnection, b: &LeasedConnection) -> bool {
    a.id() == b.id()
}

/// Puts `ActiveRecord.permanent_connection_checkout` back (Rails' `teardown`).
struct Checkout;

impl Drop for Checkout {
    fn drop(&mut self) {
        set_permanent_connection_checkout(PermanentCheckout::Allowed);
    }
}

#[tokio::test]
async fn connection_handling__test_with_connection_lease_the_connection_for_the_duration_of_the_block(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check("L21", &!pool.active_connection());
    pool.with_connection(async |_| {
        check_held("L24", &["assert_predicate"], pool.active_connection())
    })
    .await
    .unwrap();
    check("L27", &!pool.active_connection());
}

#[tokio::test]
async fn connection_handling__test_lease_connection_makes_the_lease_permanent_even_inside_with_connection(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check("L32", &!pool.active_connection());
    let mut conn = None;
    pool.with_connection(async |c| {
        conn = Some(c.clone());
        check_held("L37", &["assert_predicate"], pool.active_connection());
        for _ in 0..2 {
            let again = pool.lease_connection().await.unwrap();
            check_held("L39", &["assert_same"], same(c, &again));
        }
    })
    .await
    .unwrap();
    check_held("L43", &["assert_predicate"], pool.active_connection());
    check_held(
        "L44",
        &["assert_same"],
        same(&conn.unwrap(), &pool.lease_connection().await.unwrap()),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_lease_connection_makes_the_lease_permanent_even_inside_with_connection_prevent_permanent_checkout_true(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    pool.release_connection();
    pool.with_connection_preventing_permanent(async |c| {
        check_held(
            "L51",
            &["assert_same"],
            same(c, &pool.lease_connection().await.unwrap()),
        );
    })
    .await
    .unwrap();
    check("L54", &!pool.active_connection());
}

#[tokio::test]
async fn connection_handling__test_with_connection_prevent_permanent_checkout_true_won_t_clear_sticky_lease_set_before_by_lease_connection(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check("L59", &!pool.active_connection());
    let leased = pool
        .with_connection(async |c| {
            let leased = pool.lease_connection().await.unwrap();
            check_held("L64", &["assert_same"], same(c, &leased));
            pool.with_connection_preventing_permanent(async |inner| {
                check_held("L67", &["assert_same"], same(&leased, inner));
            })
            .await
            .unwrap();
            check_held("L70", &["assert_predicate"], pool.active_connection());
            check_held(
                "L71",
                &["assert_same"],
                same(&leased, &pool.lease_connection().await.unwrap()),
            );
            leased
        })
        .await
        .unwrap();
    check_held("L74", &["assert_predicate"], pool.active_connection());
    check_held(
        "L75",
        &["assert_same"],
        same(&leased, &pool.lease_connection().await.unwrap()),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_with_connection_use_the_already_leased_connection_if_available()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    let leased = pool.lease_connection().await.unwrap();
    check_held("L82", &["assert_predicate"], pool.active_connection());
    pool.with_connection(async |c| {
        check_held("L85", &["assert_same"], same(&leased, c));
        check_held(
            "L86",
            &["assert_same"],
            same(&pool.lease_connection().await.unwrap(), c),
        );
    })
    .await
    .unwrap();
    check_held("L89", &["assert_predicate"], pool.active_connection());
    check_held(
        "L90",
        &["assert_same"],
        same(&pool.lease_connection().await.unwrap(), &leased),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_with_connection_is_reentrant() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let pool = cx.db().connection_pool();
    let leased = pool.lease_connection().await.unwrap();
    check_held("L95", &["assert_predicate"], pool.active_connection());
    pool.with_connection(async |c| {
        check_held("L98", &["assert_same"], same(&leased, c));
        check_held(
            "L99",
            &["assert_same"],
            same(&pool.lease_connection().await.unwrap(), c),
        );
        pool.with_connection(async |c2| {
            check_held("L102", &["assert_same"], same(&leased, c2));
            check_held(
                "L103",
                &["assert_same"],
                same(&pool.lease_connection().await.unwrap(), c2),
            );
        })
        .await
        .unwrap();
    })
    .await
    .unwrap();
    check_held("L107", &["assert_predicate"], pool.active_connection());
    check_held(
        "L108",
        &["assert_same"],
        same(&pool.lease_connection().await.unwrap(), &leased),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_connection_is_a_soft_deprecated_alias_to_lease_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let _restore = Checkout;
    set_permanent_connection_checkout(PermanentCheckout::Allowed);
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check("L115", &!pool.active_connection());
    let mut conn = None;
    pool.with_connection(async |c| {
        conn = Some(c.clone());
        check_held("L120", &["assert_predicate"], pool.active_connection());
        for _ in 0..2 {
            check_held(
                "L122",
                &["assert_same"],
                same(c, &pool.connection(false).await.unwrap().0),
            );
        }
    })
    .await
    .unwrap();
    check_held("L126", &["assert_predicate"], pool.active_connection());
    check_held(
        "L127",
        &["assert_same"],
        same(&conn.unwrap(), &pool.connection(false).await.unwrap().0),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_connection_emits_a_deprecation_warning_if_activerecord_permanent_connection_checkout_deprecated(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let _restore = Checkout;
    set_permanent_connection_checkout(PermanentCheckout::Deprecated);
    let pool = cx.db().connection_pool();
    let deprecated = async || pool.connection(false).await.unwrap().1;
    pool.release_connection();
    check("L137", &deprecated().await);
    check("L141", &!deprecated().await);
    pool.release_connection();
    check("L147", &deprecated().await);
    pool.release_connection();
    pool.with_connection(async |_| check("L154", &deprecated().await))
        .await
        .unwrap();
}

#[tokio::test]
async fn connection_handling__test_connection_raises_an_error_if_activerecord_permanent_connection_checkout_disallowed(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let _restore = Checkout;
    set_permanent_connection_checkout(PermanentCheckout::Disallowed);
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check_err("L165", &pool.connection(false).await.map(|_| ()));
    pool.with_connection(async |_| {
        check_err("L170", &pool.connection(false).await.map(|_| ()));
    })
    .await
    .unwrap();
    pool.lease_connection().await.unwrap();
    check_held(
        "L177",
        &["assert_nothing_raised"],
        pool.connection(false).await.is_ok(),
    );
    pool.release_connection();
}

#[tokio::test]
async fn connection_handling__test_connection_doesn_t_make_the_lease_permanent_if_inside_with_connection_prevent_permanent_checkout_true(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let _restore = Checkout;
    set_permanent_connection_checkout(PermanentCheckout::Disallowed);
    let pool = cx.db().connection_pool();
    pool.release_connection();
    pool.with_connection_preventing_permanent(async |c| {
        check_held(
            "L188",
            &["assert_same"],
            same(c, &pool.connection(true).await.unwrap().0),
        );
    })
    .await
    .unwrap();
    check("L191", &!pool.active_connection());
}

#[tokio::test]
async fn connection_handling__test_common_apis_don_t_permanently_hold_a_connection_when_permanent_checkout_is_deprecated_or_disallowed(
) {
    if rails_skipped() {
        return;
    }
    use loco_orm_conformance::schema::p::Post;
    let cx = Cx::new(&["posts"]).await;
    let _restore = Checkout;
    set_permanent_connection_checkout(PermanentCheckout::Deprecated);
    let pool = cx.db().connection_pool();
    pool.release_connection();
    check("L197", &!pool.active_connection());
    Post::new()
        .set(Post::title, "foo".to_owned())
        .set(Post::body, "bar".to_owned())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L200", &!pool.active_connection());
    Post::query().first().on(cx.db()).await.unwrap();
    check("L203", &!pool.active_connection());
    Post::query().count().on(cx.db()).await.unwrap();
    check("L206", &!pool.active_connection());
}

// ---- adapter_leasing_test.rb (D2943): a slot's `in_use?`, `expire` and `close` ----

/// An adapter object, equal to the first lease's when it is the same slot.
struct Adapter(bool);

impl Ser for Adapter {
    fn ser(&self) -> serde_json::Value {
        if self.0 {
            serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::AbstractAdapter" })
        } else {
            serde_json::Value::Null
        }
    }
}

/// `adapter.in_use?`: true while a task holds the slot, `nil` otherwise.
fn in_use(pool: &loco_orm::connection_pool::PoolHandle, id: u64) -> Option<bool> {
    pool.connections()
        .into_iter()
        .find(|c| c.id == id)
        .is_some_and(|c| c.in_use)
        .then_some(true)
}

#[tokio::test]
async fn connection_adapters__adapter_leasing__test_in_use() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let pool = cx.db().connection_pool();
    // The adapter before `lease`: a slot nobody holds.
    check(
        "L22",
        &pool.connections().iter().any(|c| c.in_use).then_some(true),
    );
    let leased = pool.checkout().await.unwrap();
    check_held(
        "L24",
        &["assert_predicate"],
        in_use(&pool, leased.id()).is_some(),
    );
}

#[tokio::test]
async fn connection_adapters__adapter_leasing__test_expire_mutates_in_use() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let pool = cx.db().connection_pool();
    let leased = pool.checkout().await.unwrap();
    let id = leased.id();
    check_held("L36", &["assert_predicate"], in_use(&pool, id).is_some());
    pool.checkin(leased);
    check("L38", &in_use(&pool, id));
}

#[tokio::test]
async fn connection_adapters__adapter_leasing__test_close() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let pool = cx.db().connection_pool();
    let first = pool.lease_connection().await.unwrap();
    check_held(
        "L49",
        &["assert_equal"],
        first.id() == pool.lease_connection().await.unwrap().id(),
    );
    check_held("L50", &["assert_predicate"], first.in_use());
    // `@adapter.close` puts the adapter back in the pool.
    first.close();
    check("L54", &!first.in_use());
    check_held(
        "L56",
        &["assert_equal"],
        pool.lease_connection().await.unwrap().id() == first.id(),
    );
    pool.release_connection();
}

// ---- unconnected_test.rb (D2943): a base with no connection, and a connection that was removed ----

/// `class TestRecord < ActiveRecord::Base`.
#[model(table_name = "test_records")]
struct TestRecord {
    id: Id<TestRecord>,
}

/// `ActiveRecord::Base.remove_connection` of the base `TestRecord` was connected through.
fn removed(cx: &Cx) -> loco_orm::Registry {
    let shard = loco_orm::ShardKey::DEFAULT;
    let base = <TestRecord as loco_orm::Model>::DATABASE;
    let reg = loco_orm::Registry::new().connect(base, shard, cx.db().clone());
    TestRecord::routed(&reg, &loco_orm::Scope::new()).unwrap();
    reg.remove_connection_pool(base, shard)
}

/// `TestRecord.find(1)` on the database the model is routed to.
async fn find_test_record(reg: &loco_orm::Registry) -> loco_orm::Result<()> {
    let db = TestRecord::routed(reg, &loco_orm::Scope::new())?;
    TestRecord::find(1).on(&db).await.map(|_| ())
}

/// `TestRecord.new.save`.
async fn save_test_record(reg: &loco_orm::Registry) -> loco_orm::Result<()> {
    let db = TestRecord::routed(reg, &loco_orm::Scope::new())?;
    TestRecord::new().create().on(&db).await.map(|_| ())
}

#[tokio::test]
async fn unconnected__test_connection_no_longer_established() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = removed(&cx);
    check_err("L26", &find_test_record(&reg).await);
    check_err("L30", &save_test_record(&reg).await);
}

#[tokio::test]
async fn unconnected__test_error_message_when_connection_not_established() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let error = find_test_record(&removed(&cx)).await;
    check_err("L36", &error);
    check("L40", &error.unwrap_err().to_string());
}

#[tokio::test]
async fn unconnected__test_underlying_adapter_no_longer_active() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let base = loco_orm::Base("ActiveRecord::Base");
    let shard = loco_orm::ShardKey::DEFAULT;
    let handler = loco_orm::Registry::new().connect(base, shard, cx.db().clone());
    let pool = handler.retrieve_connection_pool(base, shard).unwrap();
    let pool = pool.connection_pool();
    let underlying = pool.lease_connection().await.unwrap();
    // `remove_connection` disconnects the pool it takes out of the handler. Here the two are apart: `disconnect_all` and
    // `remove_connection_pool`, and a connection in use is given back first.
    pool.release_connection();
    handler.disconnect_all().await;
    let handler = handler.remove_connection_pool(base, shard);
    let removed = handler.retrieve_connection_pool(base, shard).is_none();
    let active = !removed || underlying.info().is_some_and(|i| i.connected);
    // `refute adapter.active?`: Rails records `false` on PostgreSQL and `nil` on SQLite.
    if cx.db().dialect() == loco_orm::Dialect::Postgres {
        check("L44", &active);
    } else {
        check("L44", &active.then_some(true));
    }
}
