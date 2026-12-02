use diesel::prelude::*;
use diesel_scenario::{SqlLog, scenario};
use serde_json::{Map, Value, json};

fn main() -> scenario::Res<()> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    std::fs::create_dir_all(dir)?;
    let path = format!("{dir}/scenario.db");
    let _ = std::fs::remove_file(&path);
    let mut conn = SqliteConnection::establish(&path)?;
    let log = SqlLog::default();
    conn.set_instrumentation(log.instrumentation());

    type Op = fn(&mut SqliteConnection) -> scenario::Res<Value>;
    let ops: [(&str, Op); 10] = [
        ("migrate", scenario::migrate),
        ("seed", scenario::seed),
        ("find", scenario::find),
        ("filter", scenario::filter),
        ("update", scenario::update),
        ("eager", scenario::eager),
        ("count", scenario::count),
        ("paginate", scenario::paginate),
        ("txn", scenario::txn),
        ("delete", scenario::delete),
    ];
    let mut out = Map::new();
    let mut sql = Map::new();
    for (name, op) in ops {
        log.take();
        let v = op(&mut conn)?;
        out.insert(name.into(), v);
        let stmts = log.take();
        if name == "eager" {
            out.insert("eager_statement_count".into(), json!(stmts.len()));
        }
        sql.insert(name.into(), json!(stmts));
    }
    sql.insert(
        "update_targeted_debug_query".into(),
        json!([scenario::update_targeted_sql(1)]),
    );
    out.insert("sql".into(), Value::Object(sql));
    let doc = serde_json::to_string_pretty(&Value::Object(out))?;
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/out.json"), &doc)?;
    println!("{doc}");
    Ok(())
}
