//! Multidb, Loco side. `multidb setup <sqlite-path>` runs the migrations and gen.rs;
//! `multidb schema <url>` migrates only (PG tier); `multidb run <sqlite-path|url> [steps..]`
//! prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: multidb setup|schema|run <sqlite-path|url> [steps..]");
        std::process::exit(2);
    };
    let url = if path.starts_with("postgres") {
        path.clone()
    } else {
        format!("sqlite:{path}")
    };
    match cmd {
        "schema" => {
            let db = loco_orm::prelude::Db::connect(&url).await.expect("connect");
            schema::migrate(&db).await;
        }
        "setup" => {
            let _ = std::fs::remove_file(path);
            let db = loco_orm::prelude::Db::connect(&format!("{url}?mode=rwc"))
                .await
                .expect("connect");
            schema::migrate(&db).await;
            drop(db);
            r#gen::seed(&url).await.expect("seed");
        }
        "run" => {
            let opts = loco_orm::ConnectOptions::new(url.clone())
                .max_connections(8)
                .clock(loco_orm::FixedClock(
                    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 10, 12, 0, 0)
                        .unwrap(),
                ));
            let db = loco_orm::prelude::Db::connect_with(opts)
                .await
                .expect("connect");
            steps::URL.set(url.clone()).ok();
            steps::install(&db);
            steps::prepare(&url).await;
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
                if wanted.is_empty() || wanted.iter().any(|w| w == id) {
                    println!(
                        "{}",
                        serde_json::json!({"step": id, "value": db.scope(f(&db)).await})
                    );
                }
            }
            // The replica and shard files `steps::prepare` made: nothing else removes them.
            let _ = std::fs::remove_dir_all(
                std::env::temp_dir().join(format!("mdb_{}", std::process::id())),
            );
        }
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}
