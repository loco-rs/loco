use bench_toasty::{scenario, sqllog};
use serde_json::{Map, Value};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    sqllog::install();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
    std::fs::create_dir_all(dir)?;
    let path = format!("{dir}/scenario.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }
    let mut db = toasty::Db::builder()
        .models(toasty::models!(bench_toasty::*))
        .connect(&format!("sqlite:{path}"))
        .await?;
    sqllog::take();

    let mut out = Map::new();
    let mut sql = Map::new();
    macro_rules! op {
        ($name:ident) => {{
            let v = scenario::$name(&mut db).await?;
            out.insert(stringify!($name).into(), v);
            sql.insert(stringify!($name).into(), sqllog::take().into());
        }};
    }
    op!(migrate);
    op!(seed);
    op!(find);
    op!(filter);
    op!(update);
    op!(eager);
    op!(count);
    op!(paginate);
    op!(txn);
    op!(delete);
    out.insert("sql".into(), Value::Object(sql));
    let s = serde_json::to_string_pretty(&Value::Object(out))?;
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/out.json"), &s)?;
    println!("{s}");
    Ok(())
}
