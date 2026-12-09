//! Cms, Loco side . `cms setup <sqlite-path>` runs the migrations and gen.rs;
//! `cms schema <pg-url>` runs the migrations only (PG tier);
//! `cms run <sqlite-path|pg-url> [cms.01 ..]` prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: cms setup|run <sqlite-path> [steps..]");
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
            let scale = std::env::var("CORPUS_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
            let shapes: Vec<String> = std::env::var("CORPUS_SHAPES")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            r#gen::seed_with(&url, 1, scale, &shapes).await.expect("seed");
        }
        "run" => {
            let db = loco_orm::prelude::Db::connect_with(
                loco_orm::ConnectOptions::new(url.clone())
                    .max_connections(40)
                    .clock(loco_orm::FixedClock(steps::now())),
            )
            .await
            .expect("connect");
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
                if wanted.is_empty() || wanted.iter().any(|w| w == id) {
                    println!("{}", serde_json::json!({"step": id, "value": f(&db).await}));
                }
            }
        }
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    }
}
