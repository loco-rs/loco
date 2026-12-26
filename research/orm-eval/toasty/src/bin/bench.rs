//! Benchmark: fresh SQLite file DB (WAL, synchronous=NORMAL), 100 users x 10 posts.
use bench_toasty::models::{Post, User};
use bench_toasty::scenario;
use std::time::Instant;
use toasty::Db;
use toasty_driver_sqlite::{JournalMode, Sqlite, Synchronous};

type E = Box<dyn std::error::Error>;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

async fn open() -> Result<Db, E> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    std::fs::create_dir_all(dir)?;
    let path = format!("{dir}/bench.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }
    let driver = Sqlite::open(&path)
        .journal_mode(JournalMode::Wal)
        .synchronous(Synchronous::Normal);
    let mut db = Db::builder()
        .models(toasty::models!(bench_toasty::*))
        .build(driver)
        .await?;
    scenario::migrate(&mut db).await?;
    Ok(db)
}

async fn seed(db: &mut Db) -> Result<(), E> {
    for u in 0..100 {
        let user = toasty::create!(User { email: format!("u{u}@x.test"), name: format!("User {u}") })
            .exec(&mut *db)
            .await?;
        let mut many = Post::create_many();
        for p in 0..10 {
            many = many.item(toasty::create!(Post {
                user_id: user.id,
                title: format!("u{u} p{p}"),
                body: "body",
                votes: p as i64,
            }));
        }
        many.exec(&mut *db).await?;
    }
    Ok(())
}

macro_rules! bench {
    ($n:expr, |$i:ident| $body:block) => {{
        let mut runs = Vec::new();
        for _ in 0..5 {
            let t = Instant::now();
            for $i in 0..$n {
                $body
            }
            runs.push(t.elapsed().as_secs_f64() * 1e6 / $n as f64);
        }
        (median(runs.clone()), runs)
    }};
}

#[tokio::main]
async fn main() -> Result<(), E> {
    let mut db = open().await?;
    seed(&mut db).await?;
    assert_eq!(Post::all().count().exec(&mut db).await?, 1000);

    let b1 = bench!(10_000, |i| {
        let id = (i % 1000) as i64 + 1;
        Post::get_by_id(&mut db, &id).await?;
    });
    let b2 = bench!(1_000, |_i| {
        let v = Post::all()
            .order_by(Post::fields().id().asc())
            .limit(100)
            .exec(&mut db)
            .await?;
        assert_eq!(v.len(), 100);
    });
    let b3 = bench!(5_000, |i| {
        toasty::create!(Post { user_id: 1_i64, title: format!("new {i}"), votes: 0_i64 })
            .exec(&mut db)
            .await?;
    });
    let mut post = Post::get_by_id(&mut db, &1).await?;
    let b4 = bench!(5_000, |i| {
        toasty::update!(post { votes: i as i64 }).exec(&mut db).await?;
    });
    let posts_before_clean = Post::all().count().exec(&mut db).await?;
    // restore the 100x10 data set for b5 (not timed), as diesel/sqlx/laravel/AR do
    Post::filter(Post::fields().id().gt(1000_i64)).delete().exec(&mut db).await?;
    assert_eq!(Post::all().count().exec(&mut db).await?, 1000);
    let b5 = bench!(200, |_i| {
        let users = User::all()
            .order_by(User::fields().id().asc())
            .include(User::fields().posts())
            .exec(&mut db)
            .await?;
        assert_eq!(users.len(), 100);
        assert_eq!(users[1].posts.get().len(), 10);
    });
    let check = Post::get_by_id(&mut db, &1).await?;
    assert_eq!(check.votes, 4999);
    let b5c = bench!(200, |_i| {
        let users = User::all()
            .order_by(User::fields().id().asc())
            .include(User::fields().posts())
            .exec(&mut db)
            .await?;
        assert_eq!(users[0].posts.get().len(), 10);
    });

    let j = serde_json::json!({
        "orm": "toasty",
        "version": "0.11.0 (path dep, clone HEAD 02c8619d)",
        "unit": "us/op (median of 5 runs)",
        "pragmas": { "journal_mode": "WAL", "synchronous": "NORMAL" },
        "b1_find_by_pk": b1.0, "b2_list_100": b2.0, "b3_insert": b3.0,
        "b4_update_one_col": b4.0, "b5_eager_100_users": b5.0,
        "posts_in_table_during_b5": posts_before_clean,
        "extra_b5_clean_1000_posts": b5c.0,
        "runs": { "b1": b1.1, "b2": b2.1, "b3": b3.1, "b4": b4.1, "b5": b5.1, "b5_clean": b5c.1 },
    });
    let s = serde_json::to_string_pretty(&j)?;
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/bench.json"), &s)?;
    println!("{s}");
    Ok(())
}
