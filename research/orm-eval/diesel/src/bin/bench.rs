use std::hint::black_box;
use std::time::Instant;

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel_migrations::MigrationHarness;
use diesel_scenario::models::{NewPost, NewUser, Post, User};
use diesel_scenario::scenario::{MIGRATIONS, Res, ts};
use diesel_scenario::schema::{posts, users};
use serde_json::{Map, json};

const RUNS: usize = 5;

/// median of RUNS runs, in microseconds per op
fn time<F: FnMut(&mut SqliteConnection, usize) -> QueryResult<()>>(
    conn: &mut SqliteConnection,
    iters: usize,
    mut f: F,
) -> QueryResult<f64> {
    let mut samples = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        for i in 0..iters {
            f(conn, i)?;
        }
        samples.push(start.elapsed().as_secs_f64() * 1e6 / iters as f64);
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    Ok(samples[RUNS / 2])
}

fn main() -> Res<()> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    std::fs::create_dir_all(dir)?;
    let path = format!("{dir}/bench.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }
    let mut conn = SqliteConnection::establish(&path)?;
    conn.batch_execute("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    conn.run_pending_migrations(MIGRATIONS)?;

    let t0 = ts(2026, 1, 1);
    conn.transaction::<_, diesel::result::Error, _>(|c| {
        for u in 0..100 {
            let email = format!("user{u}@x.test");
            let user: User = diesel::insert_into(users::table)
                .values(NewUser { email: &email, name: "U", created_at: t0 })
                .returning(User::as_returning())
                .get_result(c)?;
            for p in 0..10 {
                let title = format!("P{u}-{p}");
                diesel::insert_into(posts::table)
                    .values(NewPost {
                        user_id: user.id,
                        title: &title,
                        body: Some("body"),
                        votes: p,
                        published_at: Some(t0),
                        created_at: t0,
                        updated_at: t0,
                    })
                    .execute(c)?;
            }
        }
        Ok(())
    })?;

    let mut out = Map::new();
    out.insert("b1_find_by_pk_us".into(), json!(time(&mut conn, 10_000, |c, i| {
        let p: Post = posts::table.find((i % 1000 + 1) as i64).select(Post::as_select()).first(c)?;
        black_box(p);
        Ok(())
    })?));
    out.insert("b2_list_100_us".into(), json!(time(&mut conn, 1_000, |c, _| {
        let ps: Vec<Post> = posts::table.order(posts::id).limit(100).select(Post::as_select()).load(c)?;
        black_box(ps);
        Ok(())
    })?));
    out.insert("b3_insert_us".into(), json!(time(&mut conn, 5_000, |c, i| {
        diesel::insert_into(posts::table)
            .values(NewPost {
                user_id: (i % 100 + 1) as i64,
                title: "bench",
                body: None,
                votes: 0,
                published_at: None,
                created_at: t0,
                updated_at: t0,
            })
            .execute(c)?;
        Ok(())
    })?));
    // remove b3's rows so b5 still sees 100 users x 10 posts
    diesel::delete(posts::table.filter(posts::title.eq("bench"))).execute(&mut conn)?;
    let loaded: Post = posts::table.find(1_i64).select(Post::as_select()).first(&mut conn)?;
    out.insert("b4_update_one_column_us".into(), json!(time(&mut conn, 5_000, |c, i| {
        diesel::update(&loaded).set(posts::votes.eq(i as i64)).execute(c)?;
        Ok(())
    })?));
    out.insert("b5_eager_100_users_us".into(), json!(time(&mut conn, 200, |c, _| {
        let us: Vec<User> = users::table.order(users::id).limit(100).select(User::as_select()).load(c)?;
        let ps: Vec<Post> = Post::belonging_to(&us).select(Post::as_select()).load(c)?;
        let grouped: Vec<(User, Vec<Post>)> = ps.grouped_by(&us).into_iter().zip(us).map(|(p, u)| (u, p)).collect();
        black_box(grouped);
        Ok(())
    })?));
    out.insert("notes".into(), json!("diesel 2.4.0 sync SqliteConnection, system libsqlite3 3.45.1, release build; b4 = diesel::update(&post).set(votes) (single column); b5 = 2 queries (users + belonging_to IN), b3 rows deleted before b4/b5 so b5 loads 100 users x 10 posts"));
    let doc = serde_json::to_string_pretty(&out)?;
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/bench.json"), &doc)?;
    println!("{doc}");
    Ok(())
}
