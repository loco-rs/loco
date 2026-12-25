//! How many times one operation waits for the PostgreSQL server: the largest part of its time on a
//! real network. A statement that is prepared or tagged on every call, or a `BEGIN` of its own round trip
//! where none is needed, shows here as a number.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

#[path = "w4_support/common.rs"]
mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use loco_orm::{prelude::*, raw, transaction, ConnectOptions, Db};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[model(table_name = "trip_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "trip_books", timestamps)]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What the client sent after an answer of the server, counted once per wait.
#[derive(Default)]
struct Trips {
    count: AtomicU64,
    answered: AtomicBool,
}

/// A URL of the server behind a proxy that counts.
async fn counted(url: &str) -> (Arc<Trips>, String) {
    let (scheme, rest) = url.split_once("://").unwrap();
    let (auth, tail) = rest.rsplit_once('@').map_or(("", rest), |(a, t)| (a, t));
    let (server, path) = tail.split_once('/').unwrap();
    let upstream = if server.contains(':') {
        server.to_owned()
    } else {
        format!("{server}:5432")
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let trips = Arc::new(Trips::default());
    let seen = trips.clone();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let server = TcpStream::connect(&upstream).await.unwrap();
            let (mut from_client, mut to_client) = client.into_split();
            let (mut from_server, mut to_server) = server.into_split();
            let trips = seen.clone();
            tokio::spawn(async move {
                let mut buf = vec![0; 1 << 16];
                while let Ok(n @ 1..) = from_client.read(&mut buf).await {
                    if trips.answered.swap(false, Ordering::SeqCst) {
                        trips.count.fetch_add(1, Ordering::SeqCst);
                    }
                    if to_server.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
            let trips = seen.clone();
            tokio::spawn(async move {
                let mut buf = vec![0; 1 << 16];
                while let Ok(n @ 1..) = from_server.read(&mut buf).await {
                    trips.answered.store(true, Ordering::SeqCst);
                    if to_client.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    let auth = if auth.is_empty() {
        String::new()
    } else {
        format!("{auth}@")
    };
    let url = format!("{scheme}://{auth}127.0.0.1:{port}/{path}");
    (trips, url)
}

/// The waits of `work`, once its statements are prepared.
async fn waits(trips: &Trips, mut work: impl AsyncFnMut()) -> u64 {
    work().await;
    work().await;
    let before = trips.count.load(Ordering::SeqCst);
    work().await;
    trips.count.load(Ordering::SeqCst) - before
}

async fn create(author: Id<Author>, title: &str) -> Book {
    Book::new()
        .set(Book::author_id, author)
        .set(Book::title, title.to_owned())
        .create()
        .await
        .unwrap()
}

#[tokio::test]
async fn an_operation_waits_for_the_server_as_often_as_it_must() {
    let Ok(url) = common::pg_url() else {
        eprintln!("round_trips: ORM_PG_URL is not set; skipped");
        return;
    };
    let (trips, url) = counted(&url).await;
    let db = Db::connect_with(ConnectOptions::new(url).max_connections(1))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE trip_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
        "CREATE TABLE trip_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL, \
         created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    db.scope_with(async || {
        let trips = &*trips;
        let author = Author::new().set(Author::name, "A".to_owned());
        let author = author.create().await.unwrap().id;
        let id = create(author, "first").await.id;
        let mut found = Vec::new();
        found.push((
            "find",
            waits(trips, async || drop(Book::find(id).await.unwrap())).await,
        ));
        found.push((
            "list",
            waits(trips, async || {
                Book::query().limit(50).all().await.unwrap();
            })
            .await,
        ));
        found.push((
            "preload",
            waits(trips, async || {
                Author::query().preload(Author::books).all().await.unwrap();
            })
            .await,
        ));
        found.push((
            "count",
            waits(trips, async || {
                assert!(Book::query().count().await.unwrap() > 0)
            })
            .await,
        ));
        found.push((
            "exists",
            waits(trips, async || {
                let named = Book::query().filter(Book::title.eq("first"));
                assert!(named.exists().await.unwrap());
            })
            .await,
        ));
        found.push((
            "create",
            waits(trips, async || drop(create(author, "one").await)).await,
        ));
        let mut n = 0;
        found.push((
            "update",
            waits(trips, async || {
                n += 1;
                let book = Book::find(id).await.unwrap();
                let change = book.change().set(Book::title, format!("title {n}"));
                change.update().await.unwrap();
            })
            .await
                - 1,
        ));
        found.push((
            "create and destroy",
            waits(trips, async || {
                create(author, "gone").await.destroy().await.unwrap();
            })
            .await,
        ));
        found.push((
            "five creates in a transaction",
            waits(trips, async || {
                transaction(async |_| {
                    for i in 0..5 {
                        create(author, &format!("title {i}")).await;
                    }
                    Ok::<(), loco_orm::Error>(())
                })
                .await
                .unwrap();
            })
            .await,
        ));
        found.push((
            "insert 1000",
            waits(trips, async || {
                let books = (0..1000).map(|i| {
                    Book::new()
                        .set(Book::author_id, author)
                        .set(Book::title, format!("title {i}"))
                });
                Book::insert_all(books).run().await.unwrap();
            })
            .await,
        ));
        assert_eq!(
            found,
            [
                ("find", 1),
                ("list", 1),
                ("preload", 2),
                ("count", 1),
                ("exists", 1),
                ("create", 1),
                ("update", 1),
                ("create and destroy", 2),
                // `BEGIN` and `COMMIT` around them.
                ("five creates in a transaction", 7),
                ("insert 1000", 1),
            ]
        );
    })
    .await;
    db.close().await;
}
