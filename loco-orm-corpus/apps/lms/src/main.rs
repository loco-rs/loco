//! LMS, Loco side (KPI16, D937). `lms setup <sqlite-path>` runs the migrations and gen.rs;
//! `lms run <sqlite-path|url> [L01 ..]` prints one `{"step","value"}` line per step.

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
        eprintln!("usage: lms setup|schema|run <sqlite-path|url> [steps..]");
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
                .max_connections(40)
                .clock(loco_orm::FixedClock(steps::now()));
            let db = loco_orm::prelude::Db::connect_with(opts)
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
