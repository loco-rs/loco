//! For `app-update`: takes `loco new`'s templates from the `loco` crate and
//! records what its script copies for every choice it can be asked.
//!
//! The script runs here, at build time, so that the script engine is never part
//! of an application: `rhai` brings `impl Add<SmartString> for String` with it,
//! which breaks `string + &other` in the app's own code.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(feature = "app-update")]
    app_update::run();
}

#[cfg(feature = "app-update")]
mod app_update {
    use std::{
        collections::BTreeMap,
        env, fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    use loco_new::{
        generator::{
            executer::{Executer, Result},
            extract_default_template, Generator,
        },
        settings::{Initializers, Settings},
        wizard::{AssetsOption, BackgroundOption, DBOption},
        OS,
    };
    use serde_json::{json, Value};

    #[derive(Default)]
    struct Recorder(Mutex<Vec<Value>>);

    impl Recorder {
        fn push(&self, op: Value) {
            self.0.lock().expect("recorder").push(op);
        }
    }

    struct Handle(Arc<Recorder>);

    fn text(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    impl Executer for Handle {
        fn copy_file(&self, path: &Path) -> Result<PathBuf> {
            self.0.push(json!(["file", text(path)]));
            Ok(path.to_path_buf())
        }
        fn create_file(&self, path: &Path, content: String) -> Result<PathBuf> {
            self.0.push(json!(["create", text(path), content]));
            Ok(path.to_path_buf())
        }
        fn copy_dir(&self, path: &Path) -> Result<()> {
            self.0.push(json!(["dir", text(path)]));
            Ok(())
        }
        fn copy_dir_to(&self, from: &Path, to: &Path) -> Result<()> {
            self.0.push(json!(["dir_to", text(from), text(to)]));
            Ok(())
        }
        fn copy_template(&self, path: &Path, _: &Settings) -> Result<()> {
            self.0.push(json!(["template", text(path)]));
            Ok(())
        }
        fn copy_template_dir(&self, path: &Path, _: &Settings) -> Result<()> {
            self.0.push(json!(["template_dir", text(path)]));
            Ok(())
        }
    }

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("create the template directory");
        for entry in fs::read_dir(from).expect("read the templates") {
            let entry = entry.expect("a template");
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).expect("copy a template");
            }
        }
    }

    pub fn run() {
        let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let templates = extract_default_template().expect("extract the templates");
        let target = out.join("base_template");
        fs::remove_dir_all(&target).ok();
        copy(&templates.root, &target);
        fs::remove_dir_all(&templates.root).ok();

        let mut lists: Vec<Value> = Vec::new();
        let mut keys = BTreeMap::new();
        for db in [DBOption::Sqlite, DBOption::Postgres, DBOption::None] {
            for background in [
                None,
                Some(BackgroundOption::Async),
                Some(BackgroundOption::QueueRedis),
                Some(BackgroundOption::QueuePostgres),
                Some(BackgroundOption::QueueSqlite),
                Some(BackgroundOption::Blocking),
            ] {
                for asset in [
                    AssetsOption::Serverside,
                    AssetsOption::Clientside,
                    AssetsOption::None,
                ] {
                    // auth, mailer, view engine, windows
                    for bits in 0..16_u8 {
                        let flag = |bit: u8| bits & (1 << bit) != 0;
                        let settings = Settings {
                            db: db.clone().into(),
                            background: background.clone().and_then(Into::into),
                            asset: asset.clone().into(),
                            auth: flag(0),
                            mailer: flag(1),
                            initializers: flag(2).then_some(Initializers { view_engine: true }),
                            os: if flag(3) { OS::Windows } else { OS::Linux },
                            ..Settings::default()
                        };
                        // The same key `app_update` builds at run time.
                        let key = format!(
                            "{}|{}|{}|{}{}{}{}",
                            settings.db.is_some(),
                            settings.background.is_some(),
                            settings.asset.as_ref().map_or("none", |a| match a.kind {
                                AssetsOption::Serverside => "server",
                                AssetsOption::Clientside => "client",
                                AssetsOption::None => "none",
                            }),
                            u8::from(flag(0)),
                            u8::from(flag(1)),
                            u8::from(flag(2)),
                            u8::from(flag(3)),
                        );
                        let recorder = Arc::new(Recorder::default());
                        Generator::new(Arc::new(Handle(recorder.clone())), settings)
                            .run()
                            .expect("run the template script");
                        let ops = Value::Array(recorder.0.lock().expect("recorder").clone());
                        let at = lists.iter().position(|l| *l == ops).unwrap_or_else(|| {
                            lists.push(ops.clone());
                            lists.len() - 1
                        });
                        if let Some(old) = keys.insert(key.clone(), at) {
                            assert_eq!(
                                old, at,
                                "the script's files depend on more than the key: {key}"
                            );
                        }
                    }
                }
            }
        }
        fs::write(
            out.join("app_update_ops.json"),
            json!({ "lists": lists, "keys": keys }).to_string(),
        )
        .expect("write the operations");
    }
}
