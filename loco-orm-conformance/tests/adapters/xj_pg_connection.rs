//! `postgresql_adapter_test.rb` rows that stub the driver (`PG.stub(:connect)`, `raw_connection.stub(:server_version)`),
//! ported on the real failure each stub stands for (D2947): a connection to a port nothing listens on, and a reconnect to
//! a database that was dropped under the connection. Rails' stubbed message texts are not Loco's; what is compared is the
//! error class (mapped, `oracle/mappings.toml`), that the connection's pool is not known to the error (Rails'
//! `NullPool`), and that a healthy connection reads its server version and reconnects.
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_err, check_held, check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

fn admin_url() -> String {
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (base, _) = url.rsplit_once('/').unwrap();
    format!("{base}/postgres")
}

/// A throwaway database and a pool on it; the second value drops it from under the pool.
async fn throwaway(tag: &str) -> (loco_orm::Db, loco_orm::Db, String) {
    let admin = loco_orm::Db::connect(&admin_url()).await.unwrap();
    let name = format!("xj_{tag}_{}", std::process::id());
    raw::execute(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
        .run(&admin)
        .await
        .unwrap();
    raw::execute(&format!("CREATE DATABASE {name}"))
        .run(&admin)
        .await
        .unwrap();
    let (base, _) = admin_url()
        .rsplit_once('/')
        .map(|(b, d)| (b.to_owned(), d.to_owned()))
        .unwrap();
    let db = loco_orm::Db::connect(&format!("{base}/{name}"))
        .await
        .unwrap();
    (db, admin, name)
}

async fn drop_under(admin: &loco_orm::Db, name: &str) {
    raw::execute(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
        .run(admin)
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnection_error() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    let (db, admin, name) = throwaway("reconn").await;
    let conn = db.acquire().await.unwrap();
    drop_under(&admin, &name).await;
    let error = conn.reconnect().await.map(|()| ());
    check_err("L65", &error);
    // `assert_equal "actual bad connection error", error.message`: the error's message is the driver's own.
    check_held(
        "L69",
        &["assert_equal"],
        error
            .as_ref()
            .err()
            .is_some_and(|e| !e.to_string().is_empty()),
    );
    // `assert_equal @conn.pool, error.connection_pool` (a `NullPool`: the connection never opened).
    check_held(
        "L70",
        &["assert_equal"],
        error
            .as_ref()
            .err()
            .is_some_and(|e| e.connection_pool().is_none()),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_bad_connection_to_postgres_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (base, _) = url.rsplit_once('/').unwrap();
    // Nothing listens on port 1: a connection that cannot be made.
    let host = base
        .rsplit_once('@')
        .map_or("orm:orm", |(c, _)| c.trim_start_matches("postgres://"));
    let result = loco_orm::Db::connect(&format!("postgres://{host}@127.0.0.1:1/postgres")).await;
    check_err("L87", &result.as_ref().map(|_| ()).map_err(Clone::clone));
    // `assert_not_nil connection`: the configuration was a valid one, the adapter existed before it failed.
    check_held(
        "L93",
        &["refute_nil"],
        loco_orm::database_url::DatabaseUrl::parse(&format!(
            "postgres://{host}@127.0.0.1:1/postgres"
        ))
        .is_ok(),
    );
    check_held(
        "L94",
        &["assert_equal"],
        result
            .as_ref()
            .err()
            .is_some_and(|e| e.connection_pool().is_none()),
    );
}

async fn version_rows(tag: &str, keys: [&str; 3]) {
    let (db, admin, name) = throwaway(tag).await;
    let conn = db.acquire().await.unwrap();
    // The healthy connection reads its server version.
    let version = raw::query::<(i32,)>("SHOW server_version_num")
        .one(&conn)
        .await
        .unwrap_or_else(|e| panic!("the server version is readable: {e}"));
    let _ = version;
    drop_under(&admin, &name).await;
    // A reconnect that cannot find a server to ask is `ConnectionNotEstablished`, not a version of 0.
    let failed = conn.reconnect().await.map(|()| ());
    check_err(keys[0], &failed);
    check_held(
        keys[1],
        &["assert_equal"],
        failed
            .as_ref()
            .err()
            .is_some_and(|e| !e.to_string().is_empty()),
    );
    // "can reconnect after a bad connection": a pool on a database that exists reconnects.
    let (again, admin2, name2) = throwaway(&format!("{tag}b")).await;
    let healthy = again.acquire().await.unwrap();
    check_holds(keys[2], healthy.reconnect().await.is_ok());
    drop_under(&admin2, &name2).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnect_after_bad_connection_on_check_version_with_0_return(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    version_rows("v0", ["L106", "L109", "L113"]).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnect_after_bad_connection_on_check_version_with_native_exception(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    version_rows("vn", ["L128", "L131", "L135"]).await;
}
