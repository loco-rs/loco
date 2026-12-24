//! `cargo loco app update` renders the templates in `loco-gen`; these compare
//! that with what this crate writes.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use loco::{
    generator::{executer::FileSystem, extract_default_template, operations, Generator},
    settings,
    wizard::{AssetsOption, BackgroundOption, DBOption},
    OPERATIONS, OS,
};
use loco_gen::app_update::{format_rust, plan, settle_migrations, template, FileUpdate};

fn read(root: &Path, dir: PathBuf, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(root.join(&dir)).unwrap() {
        let entry = entry.unwrap();
        let path = dir.join(entry.file_name());
        if entry.path().is_dir() {
            read(root, path, out);
        } else {
            out.insert(
                path.to_string_lossy().replace('\\', "/"),
                fs::read(entry.path()).unwrap(),
            );
        }
    }
}

/// The templates as `loco-rs` embeds them.
fn templates() -> template::Templates {
    let source = extract_default_template().unwrap();
    let files = template::read_all(&source.root)
        .unwrap()
        .into_iter()
        .map(|(path, content)| (path, Cow::Owned(content)))
        .collect();
    fs::remove_dir_all(&source.root).ok();
    template::Templates::new(OPERATIONS, files).unwrap()
}

/// `loco-rs` replays the recorded operations. After a change of `setup.rhai`:
/// `UPDATE_OPERATIONS=1 cargo test recorded_operations`.
#[test]
fn the_recorded_operations_are_what_the_script_does() {
    let found = serde_json::to_string(&operations::record().unwrap()).unwrap();
    if std::env::var_os("UPDATE_OPERATIONS").is_some() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("operations.json");
        fs::write(path, found).unwrap();
    } else {
        assert!(found == OPERATIONS, "operations.json is stale");
    }
}

fn new_app(settings: settings::Settings) -> tree_fs::Tree {
    let source = extract_default_template().unwrap();
    let out = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    Generator::new(Arc::new(FileSystem::new(&source.root, &out.root)), settings)
        .run()
        .unwrap();
    fs::remove_dir_all(&source.root).ok();
    out
}

/// An app just made by `loco new` has nothing to update, whatever it was
/// asked: the choices are read back from its files.
#[test]
fn a_new_app_is_up_to_date() {
    use loco::wizard::Selections;
    let templates = templates();
    for (db, bg, asset) in [
        (
            DBOption::Sqlite,
            BackgroundOption::QueueSqlite,
            AssetsOption::Serverside,
        ),
        (
            DBOption::Postgres,
            BackgroundOption::QueuePostgres,
            AssetsOption::Clientside,
        ),
        (
            DBOption::Sqlite,
            BackgroundOption::Async,
            AssetsOption::Inertia,
        ),
        (
            DBOption::None,
            BackgroundOption::Async,
            AssetsOption::Inertia,
        ),
        (
            DBOption::Sqlite,
            BackgroundOption::Async,
            AssetsOption::None,
        ),
        (
            DBOption::None,
            BackgroundOption::Blocking,
            AssetsOption::None,
        ),
    ] {
        let asked = format!("{db} {bg} {asset}");
        let selections = Selections {
            db,
            background: bg,
            asset,
        };
        let app = new_app(settings::Settings::from_wizard(
            "demo",
            &selections,
            OS::Linux,
        ));
        let files = list_rust(&app.root, PathBuf::new());
        for file in files {
            format_rust(&app.root, &app.root.join(&file), &file);
        }
        // As Git for Windows checks a file out.
        let ignore = app.root.join(".gitignore");
        let lf = fs::read_to_string(&ignore).unwrap().replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        fs::write(&ignore, crlf).unwrap();
        let plan = plan(&app.root, true, &templates).unwrap();
        assert!(plan.len() > 10);
        let stale: Vec<String> = plan
            .iter()
            .filter(|f| !f.identical())
            .map(FileUpdate::diff)
            .collect();
        assert!(stale.is_empty(), "{asked}\n{}", stale.join("\n"));
    }
}

fn list_rust(root: &Path, dir: PathBuf) -> Vec<String> {
    let mut out = BTreeMap::new();
    read(root, dir, &mut out);
    out.into_keys().filter(|p| p.ends_with(".rs")).collect()
}

/// The replay writes the files `loco new` writes, with the same content
/// apart from the generated secrets.
#[test]
fn a_replay_is_what_loco_new_writes() {
    let templates = templates();
    for (db, background, asset, auth) in [
        (
            DBOption::Sqlite,
            Some(BackgroundOption::Async),
            AssetsOption::Serverside,
            true,
        ),
        (
            DBOption::Postgres,
            Some(BackgroundOption::QueueRedis),
            AssetsOption::Clientside,
            true,
        ),
        (
            DBOption::Sqlite,
            Some(BackgroundOption::Async),
            AssetsOption::Inertia,
            true,
        ),
        (DBOption::None, None, AssetsOption::Inertia, false),
        (DBOption::None, None, AssetsOption::None, false),
    ] {
        let theirs = settings::Settings {
            package_name: "demo".to_string(),
            module_name: "demo".to_string(),
            db: db.clone().into(),
            background: background.clone().and_then(Into::into),
            asset: asset.clone().into(),
            auth,
            mailer: auth,
            initializers: (asset == AssetsOption::Serverside)
                .then_some(settings::Initializers { view_engine: true }),
            features: settings::Features::default(),
            loco_version_text: r#"version = "1.0""#.to_string(),
            os: OS::Linux,
            kamal: auth,
        };
        let ours = template::Settings {
            package_name: "demo".to_string(),
            module_name: "demo".to_string(),
            db: theirs.db.as_ref().map(|d| match d.kind {
                DBOption::Postgres => template::Db::postgres(),
                _ => template::Db::sqlite(),
            }),
            background: theirs.background.as_ref().map(|b| template::Background {
                mode: b.mode.clone(),
                queue_kind: b.queue_kind.clone(),
            }),
            asset: theirs.asset.as_ref().map(|a| template::Asset {
                kind: match a.kind {
                    AssetsOption::Clientside => "client",
                    AssetsOption::Inertia => "inertia",
                    _ => "server",
                },
            }),
            auth,
            mailer: auth,
            initializers: theirs
                .initializers
                .as_ref()
                .map(|_| template::Initializers { view_engine: true }),
            features: template::Features {
                default_features: true,
                names: Vec::new(),
            },
            loco_version_text: r#"version = "1.0""#.to_string(),
            os: "linux",
            kamal: auth,
        };

        let source = extract_default_template().unwrap();
        let out = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        Generator::new(Arc::new(FileSystem::new(&source.root, &out.root)), theirs)
            .run()
            .unwrap();
        fs::remove_dir_all(&source.root).ok();
        let mut expected = BTreeMap::new();
        read(&out.root, PathBuf::new(), &mut expected);

        // Migrations are named after the second they were made in.
        let expected = settle_migrations(expected, &out.root, &mut BTreeMap::new());
        let actual = settle_migrations(
            template::render(&templates, &ours).unwrap(),
            &out.root,
            &mut BTreeMap::new(),
        );
        assert_eq!(
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>()
        );
        for (path, content) in actual {
            let theirs = &expected[&path];
            if content != *theirs {
                // Only a secret may differ.
                let (a, b) = (
                    String::from_utf8_lossy(&content),
                    String::from_utf8_lossy(theirs),
                );
                for (a, b) in a.lines().zip(b.lines()) {
                    assert!(
                        a == b || a.trim_start().starts_with("secret: "),
                        "{path}: {a} != {b}"
                    );
                }
                assert_eq!(a.lines().count(), b.lines().count(), "{path}");
            }
        }
    }
}

/// `cargo loco skills` writes `app.md` from the app's own code, so a grown app
/// is not told to put the file of a new one back.
#[test]
fn what_the_app_says_of_itself_is_not_a_template_change() {
    let templates = templates();
    let app = new_app(settings::Settings::from_wizard(
        "demo",
        &loco::wizard::Selections {
            db: DBOption::Sqlite,
            background: BackgroundOption::Async,
            asset: AssetsOption::Serverside,
        },
        OS::Linux,
    ));
    for dir in [".claude", ".agents"] {
        let path = app.root.join(dir).join("skills/loco/app.md");
        assert!(path.is_file(), "{} is missing", path.display());
        fs::write(path, "## Models\n\n### `Post`\n").unwrap();
    }
    let offered: Vec<String> = plan(&app.root, true, &templates)
        .unwrap()
        .iter()
        .filter(|f| !f.identical())
        .map(|f| f.path.clone())
        .filter(|path| path.contains("skills/loco/"))
        .collect();
    assert_eq!(offered, Vec::<String>::new());
}
