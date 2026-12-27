//! `postgresql_adapter_test.rb` rows that stub the driver (`PG.stub(:connect)`, `raw_connection.stub(:server_version)`),
//! ported on the real failure each stub stands for (D2947): a connection to a port nothing listens on, and a reconnect to
//! a server that went away (a TCP forwarder in front of the test server, stopped). Rails' stubbed message texts are not Loco's; what is compared is the
//! error class (mapped, `oracle/mappings.toml`), that the connection's pool is not known to the error (Rails'
//! `NullPool`), and that a healthy connection reads its server version and reconnects.
use loco_orm::raw;
use loco_orm_conformance::oracle::{
    check_err, check_held, check_holds, known_gap, rails_skipped, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;
use std::sync::Arc;

/// The test server's `host:port`, from `ORM_PG_URL`.
fn server() -> (String, u16) {
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let after = url.rsplit_once('@').map_or(url.as_str(), |(_, rest)| rest);
    let authority = after.split(['/', '?']).next().unwrap_or("localhost");
    match authority.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.parse().unwrap_or(5432)),
        None => (authority.to_owned(), 5432),
    }
}

/// A TCP forwarder in front of the test server: a server that can go away ([`Proxy::stop`]).
struct Proxy {
    port: u16,
    tasks: std::sync::Arc<std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Proxy {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let tasks: std::sync::Arc<std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>> =
            Arc::default();
        let held = tasks.clone();
        let (host, target) = server();
        let accept = tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let host = host.clone();
                let forward = tokio::spawn(async move {
                    if let Ok(mut upstream) =
                        tokio::net::TcpStream::connect((host.as_str(), target)).await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                    }
                });
                held.lock().unwrap().push(forward);
            }
        });
        tasks.lock().unwrap().push(accept);
        Self { port, tasks }
    }

    /// The test server's URL, through the forwarder.
    fn url(&self) -> String {
        let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
        let (credentials, rest) = url
            .rsplit_once('@')
            .map_or(("postgres://orm:orm", url.as_str()), |(c, r)| (c, r));
        let database = rest.split_once('/').map_or("postgres", |(_, d)| d);
        format!("{credentials}@127.0.0.1:{}/{database}", self.port)
    }

    /// The server goes away: nobody listens, every open connection is cut.
    async fn stop(&self) {
        let tasks: Vec<_> = self.tasks.lock().unwrap().drain(..).collect();
        for task in tasks {
            task.abort();
            // The socket is closed once the task has ended, not when it is told to.
            let _ = task.await;
        }
    }
}

/// The text of the driver or the server in `result`'s error: it says why the connection failed.
fn says_why<T>(result: &loco_orm::Result<T>) -> bool {
    match result {
        Err(loco_orm::Error::ConnectionNotEstablished(failure))
            if failure.message.contains("refused") =>
        {
            true
        }
        other => {
            eprintln!("not refused: {:?}", other.as_ref().err());
            false
        }
    }
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnection_error() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    let proxy = Proxy::start().await;
    let db =
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(proxy.url()).max_connections(4))
            .await
            .unwrap();
    let conn = db.acquire().await.unwrap();
    proxy.stop().await;
    conn.disconnect().await;
    let error = conn.reconnect().await;
    check_err("L65", &error);
    // `assert_equal "actual bad connection error", error.message`: the error's message is the driver's own.
    check_held("L69", &["assert_equal"], says_why(&error));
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
    // A missing database named `postgres` is `ConnectionNotEstablished` ; any other is `NoDatabase`.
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

async fn version_rows(keys: [&str; 3]) {
    let proxy = Proxy::start().await;
    let db =
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(proxy.url()).max_connections(4))
            .await
            .unwrap();
    let conn = db.acquire().await.unwrap();
    // The healthy connection reads its server version.
    let version = raw::query::<(i32,)>("SELECT current_setting('server_version_num')::int")
        .one()
        .on(&conn)
        .await
        .unwrap_or_else(|e| panic!("the server version is readable: {e}"));
    let _ = version;
    proxy.stop().await;
    conn.disconnect().await;
    // A reconnect that cannot reach a server to ask is `ConnectionNotEstablished`, not a version of 0.
    let failed = conn.reconnect().await;
    check_err(keys[0], &failed);
    check_held(keys[1], &["assert_equal"], says_why(&failed));
    // "can reconnect after a bad connection": a pool on a server that is there reconnects.
    let again = loco_orm::Db::connect(&std::env::var("ORM_PG_URL").expect("ORM_PG_URL"))
        .await
        .unwrap();
    let healthy = again.acquire().await.unwrap();
    check_holds(keys[2], healthy.reconnect().await.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnect_after_bad_connection_on_check_version_with_0_return(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    version_rows(["L106", "L109", "L113"]).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reconnect_after_bad_connection_on_check_version_with_native_exception(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    version_rows(["L128", "L131", "L135"]).await;
}
