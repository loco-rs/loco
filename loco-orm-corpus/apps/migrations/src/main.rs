//! Migrations, Loco side (D1854). `migrations setup <sqlite-path>` creates an empty database;
//! `migrations schema <pg-url>` does nothing (the steps create the tables);
//! `migrations run <sqlite-path|pg-url> [M01 ..]` applies one migration per step and prints the schema it left.

#[rustfmt::skip]
mod dump_pg;
#[rustfmt::skip]
mod dump_sqlite;
#[path = "../gen.rs"]
mod r#gen;
mod steps;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, path) = (args.first().map(String::as_str), args.get(1));
    let (Some(cmd), Some(path)) = (cmd, path) else {
        eprintln!("usage: migrations setup|schema|run <path> [steps..]");
        std::process::exit(2);
    };
    let pg = path.starts_with("postgres");
    let url = if pg {
        path.clone()
    } else {
        format!("sqlite:{path}")
    };
    match cmd {
        "schema" => {}
        "setup" => {
            let _ = std::fs::remove_file(path);
            let db = loco_orm::prelude::Db::connect(&format!("{url}?mode=rwc"))
                .await
                .expect("connect");
            drop(db);
            r#gen::seed(
                &url,
                1,
                std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED")),
            )
            .await
            .expect("seed");
        }
        "dump" => {
            // The schema after migrations 1..15, as the dump renders it (`src/dump_{sqlite,pg}.rs` hold the output).
            let db = loco_orm::prelude::Db::connect(&format!("{url}?mode=rwc"))
                .await
                .expect("connect");
            print!("{}", steps::dump_text(&db).await);
        }
        "run" => {
            let db = loco_orm::prelude::Db::connect_with(
                loco_orm::ConnectOptions::new(url.clone()).max_connections(2),
            )
            .await
            .expect("connect");
            let wanted = &args[2..];
            for (id, f) in steps::ALL {
                if wanted.is_empty() || wanted.iter().any(|w| w == id) {
                    println!(
                        "{}",
                        serde_json::json!({"step": id, "value": db.scope(f(&db, &url)).await})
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
