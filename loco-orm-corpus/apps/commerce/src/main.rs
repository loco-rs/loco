//! Ledger, Loco side (PLAN 5A.3). `commerce setup <sqlite-path>` runs the migrations and gen.rs;
//! `commerce run <sqlite-path> [G01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;
mod writes;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: commerce setup|run <sqlite-path> [steps..]");
        std::process::exit(2);
    };
    let pg = path.starts_with("postgres");
    let url = if pg {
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
            let url_rwc = format!("{url}?mode=rwc");
            let db = loco_orm::prelude::Db::connect(&url_rwc)
                .await
                .expect("connect");
            schema::migrate(&db).await;
            drop(db);
            r#gen::seed(
                &url,
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
                1,
            )
            .await
            .expect("seed");
        }
        "run" => {
            use chrono::TimeZone;
            let now = chrono::Utc.from_utc_datetime(&r#gen::now());
            let opts = loco_orm::ConnectOptions::new(&url)
                .clock(loco_orm::FixedClock(now))
                .max_connections(40);
            let db = loco_orm::prelude::Db::connect_with(opts)
                .await
                .expect("connect");
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
                // 31 and 33 need row locks and a deadlock detector: PostgreSQL only.
                if !pg && matches!(*id, "31" | "33") {
                    continue;
                }
                if wanted.is_empty() || wanted.iter().any(|w| w == id) {
                    println!(
                        "{}",
                        serde_json::json!({"step": id, "value": db.scope(f(&db)).await})
                    );
                }
            }
        }
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}
