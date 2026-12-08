//! Unit MI (D250): migration files on disk. File listing and copying need no database;
//! `status` over the listed files runs on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §138 is `guide_migration_files`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use std::path::Path;

use chrono::TimeZone;
use common::dbs;
use loco_orm::migrate::{class_name, copy_migrations, CopyOptions, MigrationState, Migrations, Migrator};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mi-features-{}-{name}", std::process::id()));
    std::fs::remove_dir_all(&dir).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(dir: &Path, file: &str, body: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(file), body).unwrap();
}

fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> chrono::DateTime<chrono::Utc> {
    chrono::Utc.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap()
}

#[test]
fn listing_is_recursive_and_ordered() {
    let dir = scratch("list");
    touch(&dir, "3_innocent_jointable.rb", "");
    touch(&dir.join("sub"), "2_we_need_reminders.rb", "");
    touch(&dir, "1_valid_people_have_last_names.rs", "");
    touch(&dir, "notes.txt", "");
    let list = Migrations::from_dir(&dir).unwrap().list();
    assert_eq!(
        list.iter().map(|m| (m.0, class_name(&m.1))).collect::<Vec<_>>(),
        [
            (1, "ValidPeopleHaveLastNames".to_owned()),
            (2, "WeNeedReminders".to_owned()),
            (3, "InnocentJointable".to_owned())
        ]
    );
}

#[test]
fn duplicates_are_configuration_errors() {
    let dir = scratch("dups");
    touch(&dir, "1_a.rb", "");
    touch(&dir, "1_b.rb", "");
    assert!(Migrations::from_dir(&dir).unwrap_err().to_string().contains("version 1"));
    std::fs::remove_file(dir.join("1_b.rb")).unwrap();
    touch(&dir, "2_a.rb", "");
    assert!(Migrations::from_dir(&dir).unwrap_err().to_string().contains("named A"));
}

#[test]
fn copy_numbers_after_the_destination_and_keeps_magic_comments() {
    let (src, dest) = (scratch("copy_src"), scratch("copy_dest"));
    touch(&src, "1_currencies.rb", "# frozen_string_literal: true\n\nclass C; end\n");
    touch(&dest, "20100301010101_existing.rb", "");
    let copied = copy_migrations(
        &dest,
        &[("bukkits", src.as_path())],
        CopyOptions::default().at(at(2010, 2, 20, 10, 10, 10)),
    )
    .unwrap();
    assert_eq!(copied[0].version, 20_100_301_010_102);
    let text = std::fs::read_to_string(&copied[0].path).unwrap();
    assert_eq!(
        text,
        "# frozen_string_literal: true\n\n# This migration comes from bukkits (originally 1)\nclass C; end\n"
    );
    // A second copy has nothing new to add.
    let again = copy_migrations(&dest, &[("bukkits", src.as_path())], CopyOptions::default()).unwrap();
    assert!(again.is_empty());
}

#[test]
fn copy_skips_a_name_from_another_scope() {
    let (a, b, dest) = (scratch("skip_a"), scratch("skip_b"), scratch("skip_dest"));
    touch(&a, "1_hobbies.rb", "");
    touch(&b, "1_hobbies.rb", "");
    let mut skipped = Vec::new();
    let copied = copy_migrations(
        &dest,
        &[("bukkits", a.as_path()), ("omg", b.as_path())],
        CopyOptions::default().sequential().on_skip(|s, m| skipped.push(format!("{s} {}", m.class_name()))),
    )
    .unwrap();
    assert_eq!(copied.len(), 1);
    assert_eq!(skipped, ["omg Hobbies"]);
}

#[tokio::test]
async fn status_over_files() {
    let dir = scratch("status");
    touch(&dir, "1_a.rb", "");
    touch(&dir, "2_b.rb", "");
    for db in dbs("mi_status").await {
        let migrator = Migrator::new(&db, Migrations::from_dir(&dir).unwrap());
        migrator.up_to(1).await.unwrap();
        let states: Vec<_> = migrator.status().await.unwrap().iter().map(|s| s.state).collect();
        assert_eq!(states, [MigrationState::Applied, MigrationState::Pending]);
    }
}

#[tokio::test]
async fn guide_migration_files() {
    let (engine, app) = (scratch("guide_engine"), scratch("guide_app"));
    touch(&engine, "1_create_articles.rb", "");
    let copied = copy_migrations(
        &app,
        &[("bukkits", engine.as_path())],
        CopyOptions::default().at(at(2010, 7, 26, 10, 10, 10)),
    )
    .unwrap();
    assert_eq!(copied[0].path.file_name().unwrap(), "20100726101010_create_articles.bukkits.rb");
    for db in dbs("mi_guide").await {
        let migrations = Migrations::from_dirs(&[app.as_path()]).unwrap();
        let status = Migrator::new(&db, migrations).status().await.unwrap();
        assert_eq!(status[0].version, 20_100_726_101_010);
    }
}
