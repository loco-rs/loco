use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, IntoActiveModel,
    ColumnTrait, LoaderTrait, QueryFilter, QueryOrder, QuerySelect, prelude::DateTimeWithTimeZone,
};
use seaorm_bench::{connect_backend, dense, models::_entities::prelude::*, models::{posts, users}, scenario};
use serde_json::{Map, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

async fn drive(db: &DatabaseConnection, tasks: usize, dur: Duration) -> (u64, f64) {
    let stop = Arc::new(AtomicBool::new(false));
    let total = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for t in 0..tasks {
        let (db, stop, total) = (db.clone(), stop.clone(), total.clone());
        set.spawn(async move {
            let mut i = t * 37;
            let mut n = 0u64;
            while !stop.load(Ordering::Relaxed) {
                let p = Posts::find_by_id((i % 1000) as i64 + 1).one(&db).await.unwrap();
                std::hint::black_box(p);
                i += 1;
                n += 1;
            }
            total.fetch_add(n, Ordering::Relaxed);
        });
    }
    tokio::time::sleep(dur).await;
    stop.store(true, Ordering::Relaxed);
    while set.join_next().await.is_some() {}
    (total.load(Ordering::Relaxed), start.elapsed().as_secs_f64())
}

fn t0() -> DateTimeWithTimeZone {
    DateTimeWithTimeZone::parse_from_rfc3339("2026-01-01T00:00:00Z").unwrap()
}

fn new_post(user_id: i64, i: i64) -> posts::ActiveModel {
    posts::ActiveModel {
        user_id: Set(user_id),
        title: Set(format!("post {i}")),
        body: Set(Some("body".into())),
        votes: Set(i),
        published_at: Set(None),
        created_at: Set(t0()),
        updated_at: Set(t0()),
        ..Default::default()
    }
}

async fn seed(db: &DatabaseConnection) -> Result<(), DbErr> {
    scenario::migrate(db).await?;
    // the other stacks' schema has an index on posts.user_id (b5); the Loco-style migration does not, so add it here
    db.execute_unprepared("CREATE INDEX IF NOT EXISTS posts_user_id ON posts(user_id)").await?;
    for u in 0..100i64 {
        let user = users::ActiveModel {
            email: Set(format!("u{u}@x.test")),
            name: Set(format!("User {u}")),
            created_at: Set(t0()),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Posts::insert_many((0..10).map(|i| new_post(user.id, u * 10 + i)))
            .exec(db)
            .await?;
    }
    Ok(())
}

async fn time<F, Fut>(n: usize, mut f: F) -> Result<f64, DbErr>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Result<(), DbErr>>,
{
    let mut runs = vec![];
    for _ in 0..5 {
        let start = Instant::now();
        for i in 0..n {
            f(i).await?;
        }
        eprintln!("  run {:.1}us/op", start.elapsed().as_secs_f64() * 1e6 / n as f64);
        runs.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    runs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Ok(runs[2])
}

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = connect_backend().await?;
    seed(&db).await?;
    eprintln!("seeded");
    if std::env::var("BENCH_MODE").as_deref() == Ok("concurrent") {
        let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
        let counts: Vec<usize> = std::env::var("BENCH_CONC")
            .unwrap_or_else(|_| "1,8,32".into())
            .split(',')
            .map(|s| s.trim().parse().unwrap())
            .collect();
        let mut out = Map::new();
        for n in counts {
            let _ = drive(&db, n, Duration::from_secs(1)).await;
            let (ops, wall) = drive(&db, n, Duration::from_secs(secs)).await;
            eprintln!("  tasks={n}: {ops} ops in {wall:.2}s = {:.0} ops/s", ops as f64 / wall);
            out.insert(n.to_string(), json!(ops as f64 / wall));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "orm": "sea-orm 2.0.4",
                "backend": std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into()),
                "scenario": "b1 find by pk, N concurrent tasks, one pool of 32 connections, fixed duration",
                "unit": "ops/s", "concurrent_b1_ops_per_s": out,
            }))
            .unwrap()
        );
        return Ok(());
    }
    let db = &db;
    let mut out = Map::new();

    let b1 = time(10_000, |i| async move {
        let p = Posts::find_by_id((i % 1000) as i64 + 1).one(db).await?;
        assert!(p.is_some());
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b1_find_post_by_pk_us".into(), json!(b1));

    let b2 = time(1_000, |_| async move {
        let v = Posts::find().order_by_asc(posts::Column::Id).limit(100).all(db).await?;
        assert_eq!(v.len(), 100);
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b2_list_100_posts_us".into(), json!(b2));

    let b3 = time(5_000, |i| async move {
        new_post((i % 100) as i64 + 1, i as i64).insert(db).await?;
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b3_insert_post_us".into(), json!(b3));
    // restore the 100x10 data set for b4/b5 (not timed), as diesel/sqlx/laravel/AR do
    Posts::delete_many().filter(posts::Column::Id.gt(1000)).exec(db).await?;

    let loaded = Posts::find_by_id(1).one(db).await?.unwrap();
    let cell = std::cell::RefCell::new(loaded);
    let b4 = time(5_000, |i| {
        let cell = &cell;
        async move {
            let mut am = cell.borrow().clone().into_active_model();
            am.votes = Set(i as i64);
            let m = am.update(db).await?;
            *cell.borrow_mut() = m;
            Ok(())
        }
    })
    .await?;
    eprintln!("stage done");
    out.insert("b4_update_one_column_us".into(), json!(b4));

    // b5: LoaderTrait::load_many (2 queries) — what a Loco app with compact entities writes
    let b5 = time(200, |_| async move {
        let us = Users::find().order_by_asc(users::Column::Id).limit(100).all(db).await?;
        let ps = us.load_many(Posts, db).await?;
        assert_eq!(ps.len(), 100);
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b5_eager_users_posts_load_many_us".into(), json!(b5));

    // b5 variants for reference
    let b5_join = time(200, |_| async move {
        let v = Users::find().find_with_related(Posts).all(db).await?;
        assert_eq!(v.len(), 100);
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b5_variant_find_with_related_join_us".into(), json!(b5_join));

    let b5_dense = time(200, |_| async move {
        let v = dense::users::Entity::load()
            .with(dense::posts::Entity)
            .order_by_asc(dense::users::Column::Id)
            .all(db)
            .await?;
        assert_eq!(v.len(), 100);
        Ok(())
    })
    .await?;
    eprintln!("stage done");
    out.insert("b5_variant_dense_entity_loader_us".into(), json!(b5_dense));

    // the shared key names (same shape as every other stack); b5 = the load_many variant
    out.insert("backend".into(), json!(std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into())));
    out.insert("b1_find_by_pk".into(), json!(b1));
    out.insert("b2_list_100".into(), json!(b2));
    out.insert("b3_insert".into(), json!(b3));
    out.insert("b4_update_one_column".into(), json!(b4));
    out.insert("b5_eager_100_users_posts".into(), json!(b5));
    out.insert(
        "notes".into(),
        json!("median of 5 runs, microseconds per op; sea-orm 2.0.4 + sqlx-sqlite 0.9, default ConnectOptions (pool), journal_mode=WAL, synchronous=NORMAL, --release"),
    );
    let doc = serde_json::to_string_pretty(&out).unwrap();
    println!("{doc}");
    Ok(())
}
