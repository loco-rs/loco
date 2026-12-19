//! Tokens, Loco side (PLAN 5A.3). `tokens setup <sqlite-path>` runs the migrations and gen.rs;
//! `tokens schema <pg-url>` runs the migrations only (PG tier);
//! `tokens run <sqlite-path> [G01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
#[path = "../../stats.rs"]
mod stats;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: tokens setup|run <sqlite-path> [steps..]");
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
            r#gen::seed(
                &url,
                1,
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
            )
            .await
            .expect("seed");
        }
        "run" => {
            let db = loco_orm::prelude::Db::connect_with(
                loco_orm::ConnectOptions::new(url.clone())
                    .max_connections(8)
                    .clock(schema::MovableClock)
                    .message_verifiers(
                        loco_orm::MessageVerifiers::new("corpus-secret").expect("verifiers"),
                    ),
            )
            .await
            .expect("connect");
            let stats = stats::install(&db);
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
                if wanted.is_empty() || wanted.iter().any(|w| w == id) {
                    let started = stats.as_ref().map(stats::Stats::start);
                    let value = db.scope(f(&db)).await;
                    if let (Some(s), Some(t)) = (&stats, started) {
                        s.report(id, t);
                    }
                    println!("{}", serde_json::json!({"step": id, "value": value}));
                }
            }
        }
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}
