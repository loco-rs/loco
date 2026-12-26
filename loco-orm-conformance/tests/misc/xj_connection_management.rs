//! `connection_management_test.rb` (D2950). Rails' `ConnectionManagement` middleware is `executor.wrap { app.call(env) }` with the
//! pool hooks installed; here it is [`Db::with_executor`]: after the app (success, error or panic) the task's leased connection
//! goes back unless the task has a joinable transaction open, and `load_async` queries started inside are cancelled. A nested
//! wrap only runs its block. Rack's response-body proxy has no counterpart, because none is needed: the app's value comes out of
//! `with_executor` as it is, so `body.each` and `to_path` are the body's own.
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_err, check_held};
use loco_orm_conformance::prelude::*;
use serde_json::json;

#[derive(Debug)]
enum App {
    NotImplemented,
    Runtime,
}

/// A table the schema does not have (`SELECT * FROM does_not_exists`).
#[model(table_name = "does_not_exists")]
pub struct Missing {
    pub id: Id<Missing>,
}

/// A pool with room for a transaction beside the task's lease (Rails runs both on the one leased connection).
async fn roomy(cx: &Cx) -> Db {
    let url = match cx.dialect() {
        loco_orm_conformance::oracle::Dialect::Sqlite => {
            let path =
                std::env::temp_dir().join(format!("loco_orm_exec_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            format!("sqlite://{}?mode=rwc", path.display())
        }
        loco_orm_conformance::oracle::Dialect::Postgres => {
            std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
        }
    };
    Db::connect_with(loco_orm::ConnectOptions::new(url).max_connections(4))
        .await
        .unwrap()
}

/// `setup`: `assert ActiveRecord::Base.lease_connection` and `active_connections?(:all)`.
async fn leased(cx: &Cx) -> loco_orm::connection_pool::PoolHandle {
    leased_on(cx.db()).await
}

async fn leased_on(db: &Db) -> loco_orm::connection_pool::PoolHandle {
    let pool = db.connection_pool();
    check_held("L29", &["assert"], pool.lease_connection().await.is_ok());
    check_held("L30", &["assert"], pool.active_connection());
    pool
}

#[tokio::test]
async fn connection_management__test_app_delegation() {
    let cx = Cx::new(&[]).await;
    let _pool = leased(&cx).await;
    let mut calls = Vec::new();
    cx.db()
        .with_executor(async || {
            calls.push(json!({}));
            Ok::<_, App>(())
        })
        .await
        .unwrap();
    // `assert_equal [@env], @app.calls`.
    check("L37", &calls);
}

#[tokio::test]
async fn connection_management__test_connections_are_cleared_after_body_close() {
    let cx = Cx::new(&[]).await;
    let pool = leased(&cx).await;
    cx.db()
        .with_executor(async || Ok::<_, App>(()))
        .await
        .unwrap();
    check_held("L50", &["refute"], !pool.active_connection());
}

#[tokio::test]
async fn connection_management__test_connections_are_cleared_even_if_inside_a_non_joinable_transaction(
) {
    let cx = Cx::new(&[]).await;
    let pool = leased(&cx).await;
    pool.pin_connection(false).await.unwrap();
    let db = cx.db().clone();
    tokio::spawn(async move {
        let pool = db.connection_pool();
        check_held("L56", &["assert"], pool.lease_connection().await.is_ok());
        check_held("L57", &["assert"], pool.active_connection());
        db.with_executor(async || Ok::<_, App>(())).await.unwrap();
        check_held("L60", &["refute"], !pool.active_connection());
    })
    .await
    .unwrap();
    pool.unpin_connection().await.unwrap();
}

#[tokio::test]
async fn connection_management__test_active_connections_are_not_cleared_on_body_close_during_transaction(
) {
    let cx = Cx::new(&[]).await;
    let db = roomy(&cx).await;
    let pool = leased_on(&db).await;
    db.transaction(async |_tx| {
        db.with_executor(async || Ok::<_, App>(())).await.unwrap();
        check_held("L70", &["assert"], pool.active_connection());
        Ok::<_, loco_orm::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn connection_management__test_connections_closed_if_exception() {
    let cx = Cx::new(&[]).await;
    let pool = leased(&cx).await;
    let result: Result<(), App> = cx
        .db()
        .with_executor(async || Err(App::NotImplemented))
        .await;
    check_held(
        "L77",
        &["assert_raises"],
        matches!(result, Err(App::NotImplemented)),
    );
    check_held("L78", &["refute"], !pool.active_connection());
}

#[tokio::test]
async fn connection_management__test_connections_not_closed_if_exception_inside_transaction() {
    let cx = Cx::new(&[]).await;
    let db = roomy(&cx).await;
    let pool = leased_on(&db).await;
    db.transaction(async |_tx| {
        let result: Result<(), loco_orm::Error> = db
            .with_executor(async || Err(loco_orm::Error::Configuration("RuntimeError".to_owned())))
            .await;
        check_err("L85", &result);
        check_held("L86", &["assert"], pool.active_connection());
        Ok::<_, loco_orm::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn connection_management__test_cancel_asynchronous_queries_if_an_exception_is_raised() {
    let cx = Cx::new(&[]).await;
    let _pool = leased(&cx).await;
    let db = cx.db().clone();
    let mut future = None;
    let result: Result<(), App> = db
        .with_executor(async || {
            // `select_all("SELECT * FROM does_not_exists", async: true)`, then the app raises.
            future = Some(Missing::query().load_async().on(&db).await.unwrap());
            Err(App::NotImplemented)
        })
        .await;
    check_held(
        "L105",
        &["assert_raises"],
        matches!(result, Err(App::NotImplemented)),
    );
    let rows = future
        .expect("the query was started")
        .get()
        .await
        .map(|_| ());
    check_err("L107", &rows);
    let _ = raw::execute("SELECT 1").run().on(&db).await;
}

#[tokio::test]
async fn connection_management__test_doesn_t_clear_active_connections_when_running_in_a_test_case()
{
    let cx = Cx::new(&[]).await;
    let pool = leased(&cx).await;
    // `executor.wrap { @management.call(@env); assert active }`: the inner wrap only runs its block.
    cx.db()
        .with_executor(async || {
            cx.db()
                .with_executor(async || Ok::<_, App>(()))
                .await
                .unwrap();
            check_held("L115", &["assert"], pool.active_connection());
            Ok::<_, App>(())
        })
        .await
        .unwrap();
}

/// The app's response is `[200, {}, body]`, and the body comes back through the wrap.
async fn wrapped<B>(cx: &Cx, body: B) -> B {
    let (status, _headers, body) = cx
        .db()
        .with_executor(async || Ok::<_, App>((200, json!({}), body)))
        .await
        .unwrap();
    if status != 200 {
        panic!("the status came back as {status}");
    }
    body
}

#[tokio::test]
async fn connection_management__test_body_responds_to_each() {
    let cx = Cx::new(&[]).await;
    let _pool = leased(&cx).await;
    let mut bits = Vec::new();
    for bit in wrapped(&cx, vec!["hi mom".to_owned()]).await {
        bits.push(bit);
    }
    check("L44", &bits);
}

/// `Class.new(String) { def to_path; "/path"; end }`.
struct FileBody(String);

impl FileBody {
    fn to_path(&self) -> &str {
        &self.0
    }
}

#[tokio::test]
async fn connection_management__test_proxy_is_polite_to_its_body_and_responds_to_it() {
    let cx = Cx::new(&[]).await;
    let _pool = leased(&cx).await;
    let body = wrapped(&cx, FileBody("/path".to_owned())).await;
    // `assert_respond_to response_body, :to_path`: the call below compiles.
    check_held("L123", &["assert_respond_to"], !body.to_path().is_empty());
    check("L124", &body.to_path());
}

#[tokio::test]
async fn connection_management__test_doesn_t_mutate_the_original_response() {
    let cx = Cx::new(&[]).await;
    let _pool = leased(&cx).await;
    let original = std::sync::Arc::new((200, json!({}), "hi".to_owned()));
    let app = std::sync::Arc::clone(&original);
    cx.db()
        .with_executor(async || Ok::<_, App>(app))
        .await
        .unwrap();
    check("L131", &original.2);
}
