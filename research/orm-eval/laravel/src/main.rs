use std::process::ExitCode;

use laravel_bench::{configure, scenario, take_sql};
use serde_json::{Map, Value, json};

fn db_path() -> String {
    std::env::var("BENCH_DB")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite").to_owned())
}

fn main() -> ExitCode {
    let path = db_path();
    // The child process that `scenario::migrate` starts: the framework's own console.
    if std::env::args().nth(1).as_deref() == Some("migrate") {
        return configure(&path, "").run();
    }

    let _ = std::fs::remove_file(&path);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let out = runtime.block_on(async {
        let app = configure(&path, "").create();
        let mut results = Map::new();
        let mut sql = Map::new();

        let (migrated, migrate_sql) = scenario::migrate(&path).expect("migrate");
        results.insert("migrate".into(), migrated);
        sql.insert("migrate".into(), json!(migrate_sql));

        app.scope(async || {
            take_sql();
            macro_rules! op {
                ($name:literal, $f:path) => {{
                    let value = $f().await.expect($name);
                    results.insert($name.into(), value);
                    sql.insert($name.into(), json!(take_sql()));
                }};
            }
            op!("seed", scenario::seed);
            op!("find", scenario::find);
            op!("filter", scenario::filter);
            op!("update", scenario::update);
            op!("eager", scenario::eager);
            op!("count", scenario::count);
            op!("paginate", scenario::paginate);
            op!("txn", scenario::txn);
            op!("delete", scenario::delete);
        })
        .await;

        let eager_statements = sql["eager"].as_array().map_or(0, Vec::len);
        results.insert("eager_sql_statements".into(), json!(eager_statements));
        results.insert("sql".into(), Value::Object(sql));
        Value::Object(results)
    });
    let text = serde_json::to_string_pretty(&out).unwrap();
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/out.json"), &text).unwrap();
    println!("{text}");
    ExitCode::SUCCESS
}
