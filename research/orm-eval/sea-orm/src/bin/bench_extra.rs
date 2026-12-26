//! c1-c12 (the broader ops) on SeaORM 2.0.4, SQLite and PostgreSQL. Same tables, seed, iteration counts and
//! JSON keys as loco-orm's `BENCH_MODE=extra`. Env protocol identical to bench.rs (connect_backend).
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, JoinType,
    LoaderTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, RelationTrait, prelude::DateTimeWithTimeZone,
    sea_query::Expr,
};
use seaorm_bench::extra::{self, comments, images, tags, taggings};
use seaorm_bench::{connect_backend, models::_entities::prelude::*, models::{posts, users}, scenario};
use serde_json::{Map, json};
use std::time::{Duration, Instant};

fn t0() -> DateTimeWithTimeZone {
    DateTimeWithTimeZone::parse_from_rfc3339("2026-01-01T00:00:00Z").unwrap()
}

fn new_post(user_id: i64, title: String) -> posts::ActiveModel {
    posts::ActiveModel {
        user_id: Set(user_id),
        title: Set(title),
        body: Set(Some("body".into())),
        votes: Set(0),
        published_at: Set(None),
        created_at: Set(t0()),
        updated_at: Set(t0()),
        ..Default::default()
    }
}

async fn seed(db: &DatabaseConnection, pg: bool) -> Result<i64, DbErr> {
    scenario::migrate(db).await?;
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
        let rows: Vec<_> = (0..10i64)
            .map(|i| {
                let mut p = new_post(user.id, format!("P{u}-{i}"));
                p.votes = Set(i);
                p
            })
            .collect();
        Posts::insert_many(rows).exec_without_returning(db).await?;
    }
    for s in if pg { extra::PG_DDL } else { extra::SQLITE_DDL } {
        db.execute_unprepared(s).await?;
    }
    for s in extra::INDEXES.iter().chain(extra::EXTRA_SEED.iter()) {
        db.execute_unprepared(s).await?;
    }
    let sink = users::ActiveModel {
        email: Set("sink@x.test".into()),
        name: Set("Sink".into()),
        created_at: Set(t0()),
        ..Default::default()
    }
    .insert(db)
    .await?;
    Ok(sink.id)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[2]
}

async fn time<F, Fut>(name: &str, n: usize, mut f: F) -> Result<f64, DbErr>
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
        runs.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    eprintln!("  {name} samples {runs:.1?}");
    Ok(median(runs))
}

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let pg = std::env::var("BENCH_BACKEND").is_ok_and(|v| v == "postgres");
    let db = connect_backend().await?;
    let sink = seed(&db, pg).await?;
    let db = &db;
    let mut out = Map::new();

    let c1 = time("c1", 200, |_| async move {
        let us = Users::find().order_by_asc(users::Column::Id).limit(20).all(db).await?;
        let ps = us.load_many(Posts, db).await?;
        let flat: Vec<posts::Model> = ps.iter().flatten().cloned().collect();
        let cs = flat.load_many(extra::comments::Entity, db).await?;
        assert_eq!(us.len(), 20);
        assert_eq!(cs.iter().map(Vec::len).sum::<usize>(), 600);
        std::hint::black_box((us, ps, cs));
        Ok(())
    })
    .await?;
    let c2 = time("c2", 200, |_| async move {
        let ps = Posts::find().order_by_asc(posts::Column::Id).limit(100).all(db).await?;
        let ts = ps.load_many_to_many(extra::tags::Entity, extra::taggings::Entity, db).await?;
        assert_eq!(ts.iter().map(Vec::len).sum::<usize>(), 200);
        std::hint::black_box((ps, ts));
        Ok(())
    })
    .await?;
    // SeaORM has no polymorphic relation: load images, then both parents by id list (hand-written, 3 queries)
    let c3 = time("c3", 200, |_| async move {
        let imgs = images::Entity::find().order_by_asc(images::Column::Id).limit(100).all(db).await?;
        let uids: Vec<i64> = imgs.iter().filter(|i| i.imageable_type == "User").map(|i| i.imageable_id).collect();
        let pids: Vec<i64> = imgs.iter().filter(|i| i.imageable_type == "Post").map(|i| i.imageable_id).collect();
        let us = Users::find().filter(users::Column::Id.is_in(uids)).all(db).await?;
        let ps = Posts::find().filter(posts::Column::Id.is_in(pids)).all(db).await?;
        assert_eq!(imgs.len(), 100);
        assert_eq!(us.len() + ps.len(), 100);
        std::hint::black_box((imgs, us, ps));
        Ok(())
    })
    .await?;
    let c4 = time("c4", 500, |_| async move {
        let us = Users::find()
            .join(JoinType::InnerJoin, seaorm_bench::models::_entities::users::Relation::Posts.def())
            .filter(posts::Column::Votes.gte(5))
            .distinct()
            .order_by_asc(users::Column::Id)
            .limit(50)
            .all(db)
            .await?;
        assert_eq!(us.len(), 50);
        std::hint::black_box(us);
        Ok(())
    })
    .await?;
    let mut c5v = vec![];
    for _ in 0..5 {
        let mut total = Duration::ZERO;
        for _ in 0..10 {
            let rows: Vec<_> = (0..1000).map(|i| new_post(sink, format!("bulk{i}"))).collect();
            let start = Instant::now();
            let r = Posts::insert_many(rows).exec_without_returning(db).await?;
            total += start.elapsed();
            assert_eq!(r, 1000);
            Posts::delete_many().filter(posts::Column::UserId.eq(sink)).exec(db).await?;
        }
        c5v.push(total.as_secs_f64() * 1e6 / 10.0);
    }
    eprintln!("  c5 samples {c5v:.1?}");
    let c5 = median(c5v);
    let c6 = time("c6", 2_000, |_| async move {
        let r = Posts::update_many()
            .col_expr(posts::Column::Votes, Expr::value(7i64))
            .filter(posts::Column::UserId.eq(5))
            .exec(db)
            .await?;
        assert_eq!(r.rows_affected, 10);
        Ok(())
    })
    .await?;
    let mut c7v = vec![];
    for _ in 0..5 {
        let mut total = Duration::ZERO;
        for _ in 0..100 {
            let rows: Vec<_> = (0..100).map(|i| new_post(sink, format!("del{i}"))).collect();
            Posts::insert_many(rows).exec_without_returning(db).await?;
            let start = Instant::now();
            let r = Posts::delete_many().filter(posts::Column::UserId.eq(sink)).exec(db).await?;
            total += start.elapsed();
            assert_eq!(r.rows_affected, 100);
        }
        c7v.push(total.as_secs_f64() * 1e6 / 100.0);
    }
    eprintln!("  c7 samples {c7v:.1?}");
    let c7 = median(c7v);
    let c8 = time("c8", 2_000, |_| async move {
        let n = Posts::find().filter(posts::Column::Votes.gte(5)).count(db).await?;
        std::hint::black_box(n);
        Ok(())
    })
    .await?;
    let c9 = time("c9", 5_000, |_| async move {
        let r = Posts::find()
            .select_only()
            .column(posts::Column::Id)
            .filter(posts::Column::UserId.eq(5))
            .limit(1)
            .into_tuple::<i64>()
            .one(db)
            .await?;
        assert!(r.is_some());
        Ok(())
    })
    .await?;
    let c10 = time("c10", 1_000, |_| async move {
        let t = Posts::find()
            .select_only()
            .column(posts::Column::Title)
            .order_by_asc(posts::Column::Id)
            .limit(100)
            .into_tuple::<String>()
            .all(db)
            .await?;
        assert_eq!(t.len(), 100);
        std::hint::black_box(t);
        Ok(())
    })
    .await?;
    let c11 = time("c11", 5_000, |i| async move {
        let u = Users::find().filter(users::Column::Email.eq(format!("u{}@x.test", i % 100))).one(db).await?;
        assert!(u.is_some());
        Ok(())
    })
    .await?;

    // c12: 20 posts with their comments. SeaORM's idiom under a limit is two statements (load_many).
    let c12 = time("c12", 500, |_| async move {
        let ps = Posts::find().order_by_asc(posts::Column::Id).limit(20).all(db).await?;
        let cs = ps.load_many(extra::comments::Entity, db).await?;
        assert_eq!(ps.len(), 20);
        assert_eq!(cs.iter().map(Vec::len).sum::<usize>(), 60);
        std::hint::black_box((ps, cs));
        Ok(())
    })
    .await?;

    out.insert("orm".into(), json!("sea-orm 2.0.4"));
    out.insert("backend".into(), json!(std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into())));
    out.insert("unit".into(), json!("us/op (median of 5 runs); c5 and c7 are per batch (1000 rows / 100 rows)"));
    for (k, v) in [
        ("c1_nested_includes_3level", c1), ("c2_has_many_through_includes", c2), ("c3_polymorphic_includes", c3),
        ("c4_scope_join", c4), ("c5_insert_all_1k", c5), ("c6_update_all", c6), ("c7_delete_all_100", c7),
        ("c8_count", c8), ("c9_exists", c9), ("c10_pluck_100", c10), ("c11_find_by_indexed", c11),
        ("c12_eager_load_has_many_limit", c12),
    ] {
        out.insert(k.into(), json!(v));
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
    let _ = (comments::Entity, tags::Entity, taggings::Entity);
    Ok(())
}
