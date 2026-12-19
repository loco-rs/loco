//! Newsdesk (timestampsx), Loco side (KPI 16 maturity workload). `timestampsx setup <sqlite-path>`
//! runs the migrations and gen.rs; `timestampsx schema <pg-url>` migrations only (PG tier);
//! `timestampsx run <path-or-pg-url> [D01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: timestampsx setup|schema|run <path> [steps..]");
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
            let now = chrono::DateTime::from_timestamp(r#gen::NOW_SECS, 0).unwrap();
            let opts = loco_orm::ConnectOptions::new(url.clone())
                .max_connections(40)
                .clock(loco_orm::FixedClock(now));
            let db = loco_orm::prelude::Db::connect_with(opts)
                .await
                .expect("connect");
            steps::URL.set(url.clone()).ok();
            steps::PG.store(
                path.starts_with("postgres"),
                std::sync::atomic::Ordering::Relaxed,
            );
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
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
