//! Auction, Loco side. `auction setup <sqlite-path>` migrates and seeds; `auction schema <pg-url>`
//! migrates only; `auction seedpg <pg-url>` seeds PostgreSQL; `auction run <path|url> [steps..]`
//! prints one `{"step","value"}` line per step.

#[path = "../gen.rs"]
mod r#gen;
mod schema;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(path)) = (args.first().map(String::as_str), args.get(1)) else {
        eprintln!("usage: auction setup|schema|seedpg|run <sqlite-path|pg-url> [steps..]");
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
        "seedpg" => r#gen::seed_pg(&url).await.expect("seed"),
        "setup" => {
            let _ = std::fs::remove_file(path);
            let db = loco_orm::prelude::Db::connect(&format!("{url}?mode=rwc"))
                .await
                .expect("connect");
            schema::migrate(&db).await;
            drop(db);
            r#gen::seed_with(
                &url,
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
                1,
                &[],
            )
            .await
            .expect("seed");
        }
        "run" => {
            let db = loco_orm::prelude::Db::connect_with(
                loco_orm::ConnectOptions::new(&url)
                    .max_connections(40)
                    .clock(loco_orm::FixedClock(
                        "2026-03-01T12:00:00Z".parse().unwrap(),
                    )),
            )
            .await
            .expect("connect");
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
