//! Runs the generators without `loco_rs`, from inside an app directory:
//!
//! ```sh
//! cargo run --manifest-path <loco>/loco-gen/Cargo.toml --features with-db \
//!   --example generate -- scaffold posts title:string! user:references
//! ```
//!
//! `loco-new/e2e-orm.sh` uses it, so the generators are exercised against real
//! generated apps whatever the app's own `cargo loco generate` wiring is.
//! Grammar: `<model|migration|scaffold|controller|job|task|mailer|authentication>
//! <name> [--without-tz] [--no-auth]
//! [--app-name <name>] [field:type ...]` (`controller` and `mailer` take action names
//! instead of fields).

use loco_gen::{AppInfo, Component};

fn main() {
    let mut args = std::env::args().skip(1);
    let kind = args.next().expect("usage: generate <kind> <name> [fields]");
    let name = args.next().expect("usage: generate <kind> <name> [fields]");
    let (mut with_tz, mut auth) = (true, true);
    let mut app_name = None;
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--without-tz" => with_tz = false,
            "--no-auth" => auth = false,
            "--app-name" => app_name = args.next(),
            _ => rest.push(arg),
        }
    }
    let fields = || -> Vec<(String, String)> {
        rest.iter()
            .map(|f| {
                let (k, v) = f.split_once(':').expect("field is name:type");
                (k.to_string(), v.to_string())
            })
            .collect()
    };
    let component = match kind.as_str() {
        "model" => Component::Model {
            name,
            with_tz,
            fields: fields(),
        },
        "authentication" => Component::Authentication {},
        "job" => Component::Job { name },
        "task" => Component::Task { name },
        "mailer" => Component::Mailer {
            name,
            actions: rest.clone(),
        },
        "migration" => Component::Migration {
            name,
            with_tz,
            fields: fields(),
        },
        "scaffold" => Component::Scaffold {
            name,
            with_tz,
            fields: fields(),
            frontend: std::path::Path::new("frontend/src/routes.tsx").exists(),
            auth,
        },
        "controller" => Component::Controller {
            name,
            actions: rest.clone(),
            auth,
        },
        other => panic!("unknown generator `{other}`"),
    };
    let result = loco_gen::generate(
        &loco_gen::new_generator(),
        component,
        &AppInfo {
            app_name: app_name.unwrap_or_else(|| "app".to_string()),
            working_dir: ".".into(),
        },
    )
    .expect("generate");
    println!("{}", loco_gen::collect_messages(&result));
}
