//! Ledger, Loco side (PLAN 5A.3). `ledger setup <sqlite-path>` runs the migrations and gen.rs;
//! `ledger run <sqlite-path> [G01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod posting;
mod schema;
#[path = "../../stats.rs"]
mod stats;
mod steps;
mod steps_c;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: ledger setup|run <sqlite-path> [steps..]");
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
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
                1,
            )
            .await
            .expect("seed");
        }
        "run" => {
            let opts = loco_orm::ConnectOptions::new(url.clone())
                .max_connections(40)
                .clock(loco_orm::FixedClock(posting::now()));
            let db = loco_orm::prelude::Db::connect_with(opts)
                .await
                .expect("connect");
            let _ = steps_c::URL.set(url.clone());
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
            for (id, f, pg_only) in steps_c::ALL {
                if steps_c::applicable(*pg_only)
                    && (wanted.is_empty() || wanted.iter().any(|w| w == id))
                {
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
