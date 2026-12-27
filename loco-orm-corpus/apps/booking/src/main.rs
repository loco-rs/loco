//! Booking, Loco side. `booking setup <sqlite-path>` runs the migrations and gen.rs;
//! `booking schema <pg-url>` runs the migrations only (PG tier);
//! `booking run <sqlite-path> [B01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: booking setup|run <sqlite-path> [steps..]");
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
            // PG tier (D646): migrations only; corpus_diff --pg loads the seeded rows.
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
            let scale = std::env::var("CORPUS_SCALE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1);
            let shapes: Vec<String> = std::env::var("CORPUS_SHAPES")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            r#gen::seed_with(
                &url,
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
                scale,
                &shapes,
            )
            .await
            .expect("seed");
        }
        "run" => {
            use loco_orm::{ConnectOptions, Db, FixedClock};
            let now = chrono::DateTime::from_timestamp(r#gen::NOW, 0).unwrap();
            let opts = ConnectOptions::new(&url)
                .max_connections(40)
                .lock_timeout(Some(std::time::Duration::from_millis(5000)))
                .clock(FixedClock(now));
            let db = Db::connect_with(opts).await.expect("connect");
            let _ = steps::DB_URL.set(url.clone());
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
