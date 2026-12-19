//! A freshly generated starter must have nothing `loco doctor --wiring` would
//! flag: every file under `src/workers` is declared, and the worker is
//! registered exactly when it exists.
//!
//! The runtime half of `doctor --wiring` needs the generated app compiled, so
//! this checks the same facts from the generated source.
use loco::{
    settings::{self, Background},
    wizard::{BackgroundOption, DBOption},
};
use regex::Regex;
use rstest::rstest;

use super::*;

fn read(generator: &TestGenerator, path: &str) -> String {
    std::fs::read_to_string(generator.path(path)).unwrap_or_default()
}

#[rstest]
fn a_generated_starter_wires_its_worker_consistently(
    #[values(
        None,
        Some(BackgroundOption::Async),
        Some(BackgroundOption::Blocking),
        Some(BackgroundOption::QueueSqlite)
    )]
    background: Option<BackgroundOption>,
    #[values(DBOption::None, DBOption::Sqlite)] db: DBOption,
) {
    let background: Option<Background> = background.and_then(Option::<Background>::from);
    let has_worker = background.is_some();
    let generator = TestGenerator::generate(settings::Settings {
        package_name: "loco-app-test".to_string(),
        module_name: "loco_app_test".to_string(),
        db: db.into(),
        background,
        ..Default::default()
    });

    let lib_rs = read(&generator, "src/lib.rs");
    let app_rs = read(&generator, "src/app.rs");
    let mod_rs = read(&generator, "src/workers/mod.rs");
    let worker_file = generator.path("src/workers/downloader.rs").is_file();

    let declares_workers = Regex::new(r"(?m)^\s*pub\s+mod\s+workers\s*;").unwrap();
    let declares_downloader = Regex::new(r"(?m)^\s*pub\s+mod\s+downloader\s*;").unwrap();

    assert_eq!(
        worker_file, has_worker,
        "downloader.rs follows the background option"
    );
    assert_eq!(
        declares_workers.is_match(&lib_rs),
        has_worker,
        "src/lib.rs declares `workers` exactly when the directory exists"
    );
    assert_eq!(
        generator.path("src/workers/mod.rs").is_file(),
        has_worker,
        "src/workers/mod.rs exists exactly when there is a worker"
    );
    assert_eq!(
        declares_downloader.is_match(&mod_rs),
        worker_file,
        "src/workers/mod.rs declares each worker file it has"
    );
    assert_eq!(
        app_rs.contains("queue.register(DownloadWorker::build(ctx))"),
        worker_file,
        "the worker is registered exactly when its file exists"
    );
}
