//! A connection that cannot be opened says where it was going and what went wrong, and opens in
//! time on a busy runtime.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use loco_orm::error::{ConnectReason, TimeoutSource};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

fn options(url: &str) -> ConnectOptions {
    ConnectOptions::new(url)
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(400))
}

/// `url` with other credentials, address or database.
fn changed(url: &str, user: Option<&str>, address: Option<&str>, database: Option<&str>) -> String {
    let rest = url.split_once("://").unwrap().1;
    let (login, tail) = rest.rsplit_once('@').unwrap();
    let (host, path) = tail.split_once('/').unwrap();
    let name = path.split('?').next().unwrap();
    format!(
        "postgres://{}@{}/{}",
        user.unwrap_or(login),
        address.unwrap_or(host),
        database.unwrap_or(name)
    )
}

/// A port where nothing listens, for as long as the socket is kept: a port that is closed again may
/// be given to the server of another test.
fn refused_port() -> (u16, tokio::net::TcpSocket) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    (socket.local_addr().unwrap().port(), socket)
}

#[tokio::test]
async fn a_server_that_is_not_there_is_named_at_start() {
    let (port, _held) = refused_port();
    let url = format!("postgres://someone:hush-hush@127.0.0.1:{port}/shop");
    let err = Db::connect_with(options(&url)).await.err().unwrap();
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::Refused);
    assert_eq!((failure.host.as_str(), failure.port), ("127.0.0.1", port));
    assert_eq!(failure.database, "shop");
    assert!(err.is_retryable());
    let text = err.to_string();
    assert!(text.contains(&format!("127.0.0.1:{port}")), "{text}");
    assert!(text.contains("\"shop\""), "{text}");
    assert!(text.to_lowercase().contains("refused"), "{text}");
    assert!(!format!("{text}{err:?}").contains("hush-hush"), "{err:?}");
}

/// The pool is open, then the server goes away: the reason is not "all connections in use".
#[tokio::test]
async fn a_server_that_goes_away_is_not_a_full_pool() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let (proxy, through) = crate::faultproxy::Proxy::start(&url).await;
    let patient = options(&through).acquire_timeout(Duration::from_secs(5));
    let db = Db::connect_with(patient).await.unwrap();
    raw::execute("SELECT 1").run().on(&db).await.unwrap();
    proxy.stop();
    proxy.close_all();
    db.flush_idle(0).await;
    let started = Instant::now();
    let err = raw::execute("SELECT 1").run().on(&db).await.unwrap_err();
    // Refused is an answer: nobody waits for the acquire timeout.
    assert!(started.elapsed() < Duration::from_secs(1), "{err}");
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::Refused, "{err}");
    assert_eq!(failure.port, proxy.port);
    proxy.restart().await;
    raw::execute("SELECT 1").run().on(&db).await.unwrap();
}

/// An app may start before its database: opening the pool waits for the server.
#[tokio::test]
async fn opening_a_pool_waits_for_a_server_that_comes_up() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let (proxy, through) = crate::faultproxy::Proxy::start(&url).await;
    proxy.stop();
    let (db, ()) = tokio::join!(Db::connect_with(options(&through)), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        proxy.restart().await;
    });
    raw::execute("SELECT 1")
        .run()
        .on(&db.unwrap())
        .await
        .unwrap();
}

/// A login the server cuts is tried again within the acquire timeout.
#[tokio::test]
async fn a_login_that_is_cut_is_tried_again() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let (proxy, through) = crate::faultproxy::Proxy::start(&url).await;
    let patient = options(&through).acquire_timeout(Duration::from_secs(5));
    let db = Db::connect_with(patient).await.unwrap();
    db.flush_idle(0).await;
    proxy.mode(crate::faultproxy::Mode::CutAfter(20));
    let before = proxy.accepted();
    let (out, ()) = tokio::join!(raw::execute("SELECT 1").run().on(&db), async {
        while proxy.accepted() < before + 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        proxy.pass();
    });
    out.unwrap();

    proxy.mode(crate::faultproxy::Mode::CutAfter(20));
    let err = Db::connect_with(options(&through)).await.err().unwrap();
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::Interrupted, "{err}");
}

#[tokio::test]
async fn a_server_that_does_not_answer_is_a_timeout() {
    // Accepts by its backlog and never says a word.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let err = Db::connect_with(options(&format!("postgres://a:b@127.0.0.1:{port}/shop")))
        .await
        .err()
        .unwrap();
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::TimedOut, "{err}");
}

/// The address asks for encryption and the server has none.
#[tokio::test]
async fn a_server_without_tls_is_named_as_the_reason() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            // The 8 bytes of an SSLRequest, answered with "no".
            let mut request = [0; 8];
            if socket.read_exact(&mut request).await.is_ok() {
                socket.write_all(b"N").await.ok();
            }
        }
    });
    let url = format!("postgres://a:hush-hush@127.0.0.1:{port}/shop?sslmode=require");
    let err = Db::connect_with(options(&url)).await.err().unwrap();
    server.abort();
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::Tls, "{err}");
    assert!(!format!("{err} {err:?}").contains("hush-hush"), "{err:?}");
}

#[tokio::test]
async fn a_refused_login_and_a_missing_database_say_so() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let wrong = changed(&url, Some("nobody_here:hush-hush"), None, None);
    let err = Db::connect_with(options(&wrong)).await.err().unwrap();
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::Authentication);
    assert!(!err.is_retryable());
    let text = format!("{err} {err:?}");
    assert!(text.contains("nobody_here"), "{text}");
    assert!(!text.contains("hush-hush"), "{text}");

    let missing = changed(&url, None, None, Some("no_such_shop"));
    let err = Db::connect_with(options(&missing)).await.err().unwrap();
    assert!(
        matches!(&err, Error::NoDatabase { name, server } if name == "no_such_shop" && server.contains(':')),
        "{err:?}"
    );
}

#[tokio::test]
async fn a_role_at_its_connection_limit_is_too_many_clients() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let admin = Db::connect(&url).await.unwrap();
    let role = format!("ce_limited_{}", std::process::id());
    raw::execute(&format!(
        "CREATE ROLE {role} LOGIN PASSWORD 'hush' CONNECTION LIMIT 1"
    ))
    .run()
    .on(&admin)
    .await
    .unwrap();
    let limited = changed(&url, Some(&format!("{role}:hush")), None, None);
    let db = Db::connect_with(options(&limited)).await.unwrap();
    let held = db.acquire().await.unwrap();
    let err = db.acquire().await.err().unwrap();
    drop(held);
    db.close().await;
    let Error::ConnectionNotEstablished(failure) = &err else {
        panic!("{err:?}");
    };
    assert_eq!(failure.reason, ConnectReason::TooManyClients, "{err}");
    // The server drops the role's last session a moment after the pool closes it.
    raw::execute(&format!("DROP ROLE {role}"))
        .run()
        .on(&admin)
        .await
        .unwrap();
}

/// A runtime whose tasks always have work: a password login gives way hundreds of times, and must
/// not wait its turn behind them each time.
#[test]
fn a_connection_opens_in_time_on_a_busy_runtime() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let took = runtime.block_on(async move {
        for _ in 0..4 {
            tokio::spawn(async {
                loop {
                    let until = Instant::now() + Duration::from_micros(500);
                    while Instant::now() < until {
                        std::hint::spin_loop();
                    }
                    tokio::task::yield_now().await;
                }
            });
        }
        tokio::spawn(async move {
            let started = Instant::now();
            let options = ConnectOptions::new(&url).acquire_timeout(Duration::from_secs(20));
            let db = Db::connect_with(options).await.unwrap();
            raw::execute("SELECT 1").run().on(&db).await.unwrap();
            started.elapsed()
        })
        .await
        .unwrap()
    });
    runtime.shutdown_background();
    assert!(took < Duration::from_millis(500), "{took:?}");
}

#[tokio::test]
async fn a_locked_sqlite_database_says_locked_and_for_how_long() {
    let path = crate::scratch::path(format!("connect_errors_lock_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite:{}?mode=rwc", path.display());
    let open = || {
        Db::connect_with(ConnectOptions::new(&url).lock_timeout(Some(Duration::from_millis(300))))
    };
    let (holder, waiter) = (open().await.unwrap(), open().await.unwrap());
    raw::execute("CREATE TABLE t (n integer)")
        .run()
        .on(&holder)
        .await
        .unwrap();
    let held = holder.begin().await.unwrap();
    raw::execute("INSERT INTO t VALUES (1)")
        .run()
        .on(&held)
        .await
        .unwrap();

    let alone = raw::execute("INSERT INTO t VALUES (2)")
        .run()
        .on(&waiter)
        .await;
    let in_tx = waiter
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO t VALUES (3)")
                .run()
                .on(tx)
                .await
                .map(|_| ())
        })
        .await;
    for err in [alone.unwrap_err(), in_tx.unwrap_err()] {
        let Error::StatementTimeout {
            by: TimeoutSource::DatabaseLocked { waited },
        } = &err
        else {
            panic!("{err:?}");
        };
        assert!(*waited >= Duration::from_millis(250), "{waited:?}");
        assert!(*waited < Duration::from_secs(5), "{waited:?}");
        assert!(err.to_string().contains("database is locked"), "{err}");
    }
    held.rollback().await.unwrap();
}

/// A database that does not exist yet has nothing to protect, so dropping it is not an error.
#[tokio::test]
async fn dropping_a_missing_database_passes_the_protection_check() {
    use loco_orm::migrate::{DatabaseTasks, DbConfig};
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let missing = changed(&url, None, None, Some("loco_orm_never_created"));
    let config = DbConfig::from_url("primary", &missing);
    DatabaseTasks::new("db")
        .drop_checked(&config, "test")
        .await
        .unwrap();
}
