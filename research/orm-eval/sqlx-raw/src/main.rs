use serde_json::{Map, Value};
use sqlx_raw_bench::{open_fresh, scenario as s, sqllog};

macro_rules! run {
    ($out:ident, $sql:ident, $db:ident, $($op:ident),*) => {$(
        sqllog::take();
        let v = s::$op(&$db).await?;
        $out.insert(stringify!($op).into(), v);
        $sql.insert(stringify!($op).into(), Value::from(sqllog::take()));
    )*};
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    sqllog::install();
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/scenario.db").await?;
    let mut out = Map::new();
    let mut sql = Map::new();
    run!(out, sql, db, migrate, seed, find, filter, update, eager, count, paginate, txn, delete);
    out.insert("sql".into(), Value::Object(sql));
    println!("{}", serde_json::to_string_pretty(&Value::Object(out))?);
    Ok(())
}
