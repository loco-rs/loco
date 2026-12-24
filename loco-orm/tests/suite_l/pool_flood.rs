//! A server that sends rows as fast as the client reads them: no read ever waits, so nothing but
//! the client itself gives the runtime's thread back.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

/// Statements with this in them are flooded.
const MARK: &[u8] = b"rows_without_end";
const FLOODED: &str = "SELECT id, name FROM pool_flood.rows_without_end";
type Flooded = (i64, Option<String>);

/// On the server one row that takes a minute.
#[model(table_name = "pool_flood.rows_without_end")]
pub struct Endless {
    pub id: Id<Endless>,
    pub name: Option<String>,
}

#[model(table_name = "pool_flood.few_rows")]
pub struct Few {
    pub id: Id<Few>,
}
/// A flood that nothing stops ends here, so that a failing test fails.
const ENOUGH: Duration = Duration::from_secs(12);

/// Stands between the pool and the real server. Until the server answers a flooded statement, its
/// client is sent rows without a pause.
struct Flood {
    port: u16,
    /// New connections are turned away: no cancel gets through.
    shut: Arc<AtomicBool>,
    /// Floods under way.
    running: Arc<AtomicUsize>,
}

impl Flood {
    fn before(host: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let shut = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicUsize::new(0));
        let (closed, floods) = (Arc::clone(&shut), Arc::clone(&running));
        std::thread::spawn(move || {
            for client in listener.incoming() {
                let client = client.unwrap();
                if closed.load(Ordering::SeqCst) {
                    continue;
                }
                let server = TcpStream::connect(&host).unwrap();
                Self::join(client, server, &floods);
            }
        });
        Self {
            port,
            shut,
            running,
        }
    }

    fn join(client: TcpStream, server: TcpStream, floods: &Arc<AtomicUsize>) {
        client.set_nodelay(true).unwrap();
        server.set_nodelay(true).unwrap();
        let down = Arc::new(Mutex::new(client.try_clone().unwrap()));
        let answered = Arc::new(AtomicBool::new(false));
        let (mut from, out, seen) = (
            server.try_clone().unwrap(),
            Arc::clone(&down),
            Arc::clone(&answered),
        );
        std::thread::spawn(move || {
            let mut buf = vec![0; 1 << 16];
            while let Ok(n @ 1..) = from.read(&mut buf) {
                seen.store(true, Ordering::SeqCst);
                if out.lock().unwrap().write_all(&buf[..n]).is_err() {
                    break;
                }
            }
            let _ = from.shutdown(Shutdown::Both);
            let _ = out.lock().unwrap().shutdown(Shutdown::Both);
        });
        let floods = Arc::clone(floods);
        std::thread::spawn(move || {
            let (mut from, mut to) = (client, server);
            let mut buf = vec![0; 1 << 16];
            let mut marked = false;
            while let Ok(n @ 1..) = from.read(&mut buf) {
                let sent = &buf[..n];
                marked |= sent.windows(MARK.len()).any(|w| w == MARK);
                // The statement is described first; `Bind` starts it.
                let starts = marked && sent[0] == b'B';
                if starts {
                    answered.store(false, Ordering::SeqCst);
                }
                if to.write_all(sent).is_err() {
                    break;
                }
                if starts {
                    marked = false;
                    floods.fetch_add(1, Ordering::SeqCst);
                    let (down, answered) = (Arc::clone(&down), Arc::clone(&answered));
                    let floods = Arc::clone(&floods);
                    std::thread::spawn(move || {
                        Self::pour(&down, &answered);
                        floods.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            }
            let _ = to.shutdown(Shutdown::Both);
        });
    }

    fn pour(down: &Mutex<TcpStream>, answered: &AtomicBool) {
        // `BindComplete`, then `DataRow`s with a `bigint` and a `text`.
        let mut row = vec![b'D', 0, 0, 0, 23, 0, 2];
        row.extend([0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 1]);
        row.extend([0, 0, 0, 1, b'x']);
        let block = row.repeat(40_000);
        let started = Instant::now();
        let mut down = down.lock().unwrap();
        let _ = down.write_all(&[b'2', 0, 0, 0, 4]);
        while !answered.load(Ordering::SeqCst)
            && started.elapsed() < ENOUGH
            && down.write_all(&block).is_ok()
        {}
    }
}

async fn setup(max: u32) -> Option<(Db, Flood)> {
    static VIEWS: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pool_flood: ORM_PG_URL is not set; skipped");
        return None;
    };
    VIEWS
        .get_or_init(async || {
            let db = Db::connect(&url).await.unwrap();
            for sql in [
                "CREATE SCHEMA IF NOT EXISTS pool_flood",
                "CREATE OR REPLACE VIEW pool_flood.rows_without_end AS \
                 SELECT 1::bigint AS id, pg_sleep(60)::text AS name",
                "CREATE OR REPLACE VIEW pool_flood.few_rows AS \
                 SELECT generate_series(1, 50)::bigint AS id",
            ] {
                raw::execute(sql).run().on(&db).await.unwrap();
            }
            db.close().await;
        })
        .await;
    // postgres://user:password@host[:port]/database
    let (login, rest) = url.split_once('@').unwrap();
    let (host, database) = rest.split_once('/').unwrap();
    let database = database.split('?').next().unwrap();
    let at = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:5432")
    };
    let flood = Flood::before(at);
    let url = format!(
        "{login}@127.0.0.1:{}/{database}?sslmode=disable",
        flood.port
    );
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(max)
            .acquire_timeout(Duration::from_secs(8)),
    )
    .await
    .unwrap();
    Some((db, flood))
}

/// The longest time in which another task of this runtime did not get its turn.
struct Pulse {
    longest: Arc<Mutex<(Duration, Instant)>>,
    task: tokio::task::JoinHandle<()>,
}

impl Pulse {
    fn start() -> Self {
        let longest = Arc::new(Mutex::new((Duration::ZERO, Instant::now())));
        let seen = Arc::clone(&longest);
        let task = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let mut seen = seen.lock().unwrap();
                *seen = (seen.1.elapsed().max(seen.0), Instant::now());
            }
        });
        Self { longest, task }
    }

    /// Fails when the thread was held for long at any time up to now.
    fn check(self) {
        self.task.abort();
        let (longest, last) = *self.longest.lock().unwrap();
        let longest = longest.max(last.elapsed());
        assert!(
            longest < Duration::from_secs(1),
            "the runtime's thread was held for {longest:?}"
        );
    }
}

async fn answers(db: &Db) {
    let (n,): (i32,) = raw::query("SELECT 41 + 1").one().on(db).await.unwrap();
    assert_eq!(n, 42);
}

/// The server process behind the only connection of `db`.
async fn pid(db: &Db) -> i32 {
    let (pid,) = raw::query("SELECT pg_backend_pid()")
        .one()
        .on(db)
        .await
        .unwrap();
    pid
}

/// Start a flood on `db`, take some of its rows and go away.
async fn abandon(db: &Db) {
    let mut rows = Endless::query().stream().on(db).await.unwrap();
    for _ in 0..100 {
        assert!(rows.next().await.unwrap().is_some());
    }
}

/// The caller of a stream leaves: the statement is stopped and the only connection replaced.
#[tokio::test]
async fn an_abandoned_stream_does_not_hold_the_thread() {
    let Some((db, _flood)) = setup(1).await else {
        return;
    };
    let pulse = Pulse::start();
    abandon(&db).await;
    answers(&db).await;
    pulse.check();
}

/// No cancel gets through: the connection is given up without reading what is left.
#[tokio::test]
async fn a_flood_that_cannot_be_cancelled_does_not_hold_the_thread() {
    let Some((db, flood)) = setup(1).await else {
        return;
    };
    let pulse = Pulse::start();
    let left = pid(&db).await;
    flood.shut.store(true, Ordering::SeqCst);
    abandon(&db).await;
    let started = Instant::now();
    while flood.running.load(Ordering::SeqCst) > 0 {
        assert!(started.elapsed() < Duration::from_secs(8), "still flooded");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    flood.shut.store(false, Ordering::SeqCst);
    answers(&db).await;
    pulse.check();
    // Nobody could tell the server: it still sleeps, with a lock on the view and a snapshot that
    // holds up `CREATE INDEX CONCURRENTLY` in other tests.
    let (_ended,): (bool,) = raw::query(&format!("SELECT pg_terminate_backend({left}, 5000)"))
        .one()
        .on(&db)
        .await
        .unwrap();
}

/// A long read shares the thread, and the deadline its caller set for it is met.
#[tokio::test]
async fn a_long_read_shares_the_thread() {
    let Some((db, _flood)) = setup(1).await else {
        return;
    };
    let limit = Duration::from_millis(100);
    let pulse = Pulse::start();
    let read = raw::query::<Flooded>(FLOODED);
    assert!(tokio::time::timeout(limit, read.all().on(&db))
        .await
        .is_err());
    answers(&db).await;
    let run = raw::execute(FLOODED);
    assert!(tokio::time::timeout(limit, run.run().on(&db))
        .await
        .is_err());
    answers(&db).await;
    pulse.check();
}

/// The caller keeps the connection: its next statement waits for the end of the flood.
#[tokio::test]
async fn a_held_connection_leaves_a_flood_without_holding_the_thread() {
    let Some((db, _flood)) = setup(1).await else {
        return;
    };
    let pulse = Pulse::start();
    let conn = db.acquire().await.unwrap();
    let read = raw::query::<Flooded>(FLOODED);
    let limit = Duration::from_millis(100);
    assert!(tokio::time::timeout(limit, read.all().on(&conn))
        .await
        .is_err());
    let (n,): (i32,) = raw::query("SELECT 7").one().on(&conn).await.unwrap();
    assert_eq!(n, 7);
    pulse.check();
}

/// The server had almost finished when the caller left: the rest is read and the connection stays.
#[tokio::test]
async fn a_stream_left_near_its_end_keeps_its_connection() {
    let Some((db, _flood)) = setup(1).await else {
        return;
    };
    let before = pid(&db).await;
    let mut rows = Few::query().stream().on(&db).await.unwrap();
    assert!(rows.next().await.unwrap().is_some());
    drop(rows);
    assert_eq!(pid(&db).await, before);
}
