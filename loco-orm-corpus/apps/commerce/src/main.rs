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
    let url = format!("sqlite:{path}");
    match cmd {
        "setup" => {
            let _ = std::fs::remove_file(path);
            let url_rwc = format!("{url}?mode=rwc");
            let db = loco_orm::prelude::Db::connect(&url_rwc)
                .await
                .expect("connect");
            schema::migrate(&db).await;
            drop(db);
            r#gen::seed(&url, 1, 1).await.expect("seed");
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
