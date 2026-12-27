use sea_orm::DbErr;
use seaorm_bench::{connect, scenario as s};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    std::fs::create_dir_all(dir).ok();
    let mut db = connect(&format!("{dir}/scenario.db")).await?;

    // SQL capture: sea-orm's per-connection metric callback receives every Statement it executes.
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.set_metric_callback(move |info| sink.lock().unwrap().push(info.statement.to_string()));
    let take = || std::mem::take(&mut *log.lock().unwrap());

    let mut out = Map::new();
    let mut sql = Map::new();
    let mut eager_counts = Map::new();
    macro_rules! op {
        ($name:literal, $f:expr) => {{
            let v = $f.await?;
            out.insert($name.into(), v);
            sql.insert($name.into(), json!(take()));
        }};
    }
    op!("migrate", s::migrate(&db));
    op!("seed", s::seed(&db));
    op!("find", s::find(&db));
    op!("filter", s::filter(&db));
    op!("update", s::update(&db));

    // eager: four strategies, each with its own statement list/count
    let mut eager = Map::new();
    let mut eager_sql = Map::new();
    macro_rules! eg {
        ($name:literal, $f:expr) => {{
            let v = $f.await?;
            let stmts = take();
            eager_counts.insert($name.into(), json!(stmts.len()));
            eager.insert($name.into(), v);
            eager_sql.insert($name.into(), json!(stmts));
        }};
    }
    eg!("users_with_posts__find_with_related", s::eager_find_with_related(&db));
    eg!("users_with_posts__loader_trait_load_many", s::eager_loader_trait(&db));
    eg!("posts_with_user__find_also_related", s::eager_post_users(&db));
    eg!("both__dense_entity_loader", s::eager_entity_loader(&db));
    eager.insert("statement_counts".into(), Value::Object(eager_counts));
    out.insert("eager".into(), Value::Object(eager));
    sql.insert("eager".into(), Value::Object(eager_sql));

    op!("count", s::count(&db));
    op!("paginate", s::paginate(&db));
    op!("txn", s::txn(&db));
    op!("delete", s::delete(&db));

    out.insert("sql".into(), Value::Object(sql));
    let doc = serde_json::to_string_pretty(&Value::Object(out)).unwrap();
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/out.json"), &doc).unwrap();
    println!("{doc}");
    Ok(())
}
