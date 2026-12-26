//! A freshly generated starter must have nothing `loco doctor --wiring` would
//! flag: every file under `src/jobs` is declared, and the job is registered
//! exactly when it exists.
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
fn a_generated_starter_wires_its_job_consistently(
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
    let has_job = background.is_some();
    let generator = TestGenerator::generate(settings::Settings {
        package_name: "loco-app-test".to_string(),
        module_name: "loco_app_test".to_string(),
        db: db.into(),
        background,
        ..Default::default()
    });

    let lib_rs = read(&generator, "src/lib.rs");
    let app_rs = read(&generator, "src/app.rs");
    let mod_rs = read(&generator, "src/jobs/mod.rs");
    let job_file = generator.path("src/jobs/download_job.rs").is_file();

    let declares_jobs = Regex::new(r"(?m)^\s*pub\s+mod\s+jobs\s*;").unwrap();
    let declares_download_job = Regex::new(r"(?m)^\s*pub\s+mod\s+download_job\s*;").unwrap();

    assert_eq!(
        job_file, has_job,
        "download_job.rs follows the background option"
    );
    assert_eq!(
        declares_jobs.is_match(&lib_rs),
        has_job,
        "src/lib.rs declares `jobs` exactly when the directory exists"
    );
    assert_eq!(
        generator.path("src/jobs/mod.rs").is_file(),
        has_job,
        "src/jobs/mod.rs exists exactly when there is a job"
    );
    assert_eq!(
        declares_download_job.is_match(&mod_rs),
        job_file,
        "src/jobs/mod.rs declares each job file it has"
    );
    assert_eq!(
        app_rs.contains("jobs.register::<DownloadJob>()"),
        job_file,
        "the job is registered exactly when its file exists"
    );
}
