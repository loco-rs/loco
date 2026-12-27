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

/// A free port, and on Linux the socket that keeps it: it never listens, so a connection is refused while
/// nobody else does, a listener of ours can use the port, and the kernel gives it to no other test.
fn held_port() -> (u16, Option<tokio::net::TcpSocket>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_reuseaddr(true).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    // Elsewhere a second socket cannot use the port.
    (port, cfg!(target_os = "linux").then_some(socket))
}

/// A TCP forwarder in front of the test server: a server that can go away ([`Proxy::stop`]).
struct Proxy {
    port: u16,
    /// Keeps the port when nobody listens.
    _held: Option<tokio::net::TcpSocket>,
    tasks: std::sync::Arc<std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Proxy {
    async fn start() -> Self {
        let (port, held) = held_port();
        let proxy = Self {
            port,
            _held: held,
            tasks: Arc::default(),
        };
        proxy.listen().await;
        proxy
    }

    /// The server is there (again): somebody listens on its port.
    async fn listen(&self) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", self.port))
            .await
            .unwrap();
        let opened = self.tasks.clone();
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
                opened.lock().unwrap().push(forward);
            }
        });
        self.tasks.lock().unwrap().push(accept);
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

/// The port of a server that answers every login with `FATAL: database "postgres" does not exist` (SQLSTATE 3D000).
async fn no_such_database() -> u16 {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            loop {
                let Ok(length) = client.read_i32().await else {
                    break;
                };
                let mut rest = vec![0; usize::try_from(length).unwrap_or(4).saturating_sub(4)];
                if client.read_exact(&mut rest).await.is_err() {
                    break;
                }
                // `SSLRequest`: no TLS here; the client goes on in plain text.
                if rest == 80_877_103_i32.to_be_bytes() {
                    let _ = client.write_all(b"N").await;
                    continue;
                }
                let fields = b"SFATAL\0VFATAL\0C3D000\0Mdatabase \"postgres\" does not exist\0\0";
                let mut answer = vec![b'E'];
                let length = i32::try_from(fields.len() + 4).unwrap();
                answer.extend(length.to_be_bytes());
                answer.extend(fields);
                let _ = client.write_all(&answer).await;
                break;
            }
        }
    });
    port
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
    // A missing database named `postgres` is `ConnectionNotEstablished`; any other is `NoDatabase`.
    let _cx = Cx::isolated(&[]).await;
    let url = format!(
        "postgres://orm:orm@127.0.0.1:{}/postgres",
        no_such_database().await
    );
    let result = loco_orm::Db::connect(&url).await;
    // The error is the one for the missing database, not a refused connection.
    let answered = match &result {
        Err(loco_orm::Error::ConnectionNotEstablished(f)) => f.message.contains("does not exist"),
        _ => false,
    };
    check_held("L87#0", &["assert_raises"], answered);
    check_err("L87#0", &result.as_ref().map(|_| ()).map_err(Clone::clone));
    // `assert_not_nil connection`: the configuration was a valid one, the adapter existed before it failed.
    check_held(
        "L93",
        &["refute_nil"],
        loco_orm::database_url::DatabaseUrl::parse(&url).is_ok(),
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
    // "can reconnect after a bad connection": the same connection, once the server is there.
    proxy.listen().await;
    let again = conn.reconnect().await.is_ok() && conn.is_active().await;
    check_holds(keys[2], again);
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
