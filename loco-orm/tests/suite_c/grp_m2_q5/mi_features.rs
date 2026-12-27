//! Migration files on disk. File listing and copying need no database;
//! `status` over the listed files runs on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §138 is `guide_migration_files`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use std::path::Path;

use chrono::TimeZone;
use common::dbs;
use loco_orm::migrate::{
    class_name, copy_migrations, CopyOptions, MigrationState, Migrations, Migrator,
};

fn scratch(name: &str) -> scratch::Scratch {
    let dir = scratch::path(format!("mi-features-{}-{name}", std::process::id()));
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
        list.iter()
            .map(|m| (m.0, class_name(&m.1)))
            .collect::<Vec<_>>(),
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
    assert!(Migrations::from_dir(&dir)
        .unwrap_err()
        .to_string()
        .contains("Multiple migrations have the version number 1."));
    std::fs::remove_file(dir.join("1_b.rb")).unwrap();
    touch(&dir, "2_a.rb", "");
    assert!(Migrations::from_dir(&dir)
        .unwrap_err()
        .to_string()
        .contains("Multiple migrations have the name A."));
}

#[test]
fn copy_numbers_after_the_destination_and_keeps_magic_comments() {
    let (src, dest) = (scratch("copy_src"), scratch("copy_dest"));
    touch(
        &src,
        "1_currencies.rb",
        "# frozen_string_literal: true\n\nclass C; end\n",
    );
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
    let again =
        copy_migrations(&dest, &[("bukkits", src.as_path())], CopyOptions::default()).unwrap();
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
        CopyOptions::default()
            .sequential()
            .on_skip(|s, m| skipped.push(format!("{s} {}", m.class_name()))),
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
        let states: Vec<_> = migrator
            .status()
            .await
            .unwrap()
            .iter()
            .map(|s| s.state)
            .collect();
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
    assert_eq!(
        copied[0].path.file_name().unwrap(),
        "20100726101010_create_articles.bukkits.rb"
    );
    for db in dbs("mi_guide").await {
        let migrations = Migrations::from_dirs(&[app.as_path()]).unwrap();
        let status = Migrator::new(&db, migrations).status().await.unwrap();
        assert_eq!(status[0].version, 20_100_726_101_010);
    }
}

#[tokio::test]
async fn statement_registry_lists_and_clears() {
    use loco_orm::raw;
    for db in dbs("mi_registry").await {
        db.clear_statement_cache().await;
        assert!(db.prepared_statements().is_empty());
        let one = |sql: &str| {
            let sql = sql.to_owned();
            let db = &db;
            async move { raw::query::<(i64,)>(&sql).all().on(db).await.unwrap() }
        };
        one("SELECT 1").await;
        one("SELECT 2").await;
        one("SELECT 1").await;
        // Least recently used first: `SELECT 1` was sent again after `SELECT 2`.
        assert_eq!(db.prepared_statements(), ["SELECT 2", "SELECT 1"]);
        db.clear_statement_cache().await;
        assert!(db.prepared_statements().is_empty());
        // The driver cache was emptied too: the statement still runs.
        assert_eq!(one("SELECT 1").await, [(1,)]);
    }
}

#[tokio::test]
async fn statement_registry_is_bounded_by_the_cache_capacity() {
    use loco_orm::{raw, ConnectOptions, Db};
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").statement_cache_capacity(2))
        .await
        .unwrap();
    for sql in ["SELECT 1", "SELECT 2", "SELECT 3"] {
        raw::query::<(i64,)>(sql).all().on(&db).await.unwrap();
    }
    assert_eq!(db.prepared_statements(), ["SELECT 2", "SELECT 3"]);
}

#[test]
fn file_errors_are_typed() {
    let dir = scratch("io_error");
    touch(&dir, "1_a.rb", "");
    let file = dir.join("1_a.rb");
    let error = copy_migrations(&file.join("sub"), &[], CopyOptions::default()).unwrap_err();
    assert!(matches!(error, loco_orm::Error::Io { .. }));
    assert_eq!(error.label(), "io");
}

#[test]
fn non_utf8_sources_are_copied_byte_for_byte() {
    let (src, dest) = (scratch("bytes_src"), scratch("bytes_dest"));
    let body: Vec<u8> = b"# coding: ISO-8859-15\n\nclass C; end # \xa4\n".to_vec();
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("1_euro.rb"), &body).unwrap();
    let copied = copy_migrations(
        &dest,
        &[("e", src.as_path())],
        CopyOptions::default().sequential(),
    )
    .unwrap();
    let text = std::fs::read(&copied[0].path).unwrap();
    assert!(text.ends_with(b"class C; end # \xa4\n"));
}

#[test]
fn from_dir_in_reads_relative_to_a_base() {
    let base = scratch("base");
    touch(&base.join("valid"), "1_a.rb", "");
    assert_eq!(Migrations::from_dir_in(&base, "valid").unwrap().len(), 1);
}

#[tokio::test]
async fn statement_registry_with_no_cache_remembers_nothing() {
    use loco_orm::{raw, ConnectOptions, Db};
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").statement_cache_capacity(0))
        .await
        .unwrap();
    raw::query::<(i64,)>("SELECT 1")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert!(db.prepared_statements().is_empty());
}

#[test]
fn integer_cast_reads_as_ruby_to_i() {
    use loco_orm::raw::{Cast, CastType};
    let cast = |t: &str| CastType::Integer.cast(&Cast::Text(t.to_owned()));
    assert_eq!(cast("1.1"), Cast::Int(1));
    assert_eq!(cast("1-2"), Cast::Int(1));
    assert_eq!(cast("-7x"), Cast::Int(-7));
    assert_eq!(cast("abc"), Cast::Int(0));
}

#[tokio::test]
async fn savepoint_and_begin_carry_the_query_log_comment() {
    use loco_orm::query_logs::{QueryLogs, Tag};
    use loco_orm::raw;
    use std::sync::{Arc, Mutex};
    for db in dbs("mi_logs").await {
        db.set_query_logs(QueryLogs::new().application("mi").tag(Tag::Application));
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().trim().to_owned()));
        let tx = db.begin().await.unwrap();
        raw::execute("SELECT 1").run().on(&tx).await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        raw::execute("SELECT 2").run().on(&sp).await.unwrap();
        sp.rollback_to().await.unwrap();
        sp.release().await.unwrap();
        tx.commit().await.unwrap();
        let all = seen.lock().unwrap().clone();
        let tagged = |prefix: &str| {
            all.iter()
                .any(|s| s.starts_with(prefix) && s.ends_with("/*application:mi*/"))
        };
        assert!(tagged("BEGIN"), "{all:?}");
        assert!(tagged("SAVEPOINT"), "{all:?}");
        assert!(tagged("ROLLBACK TO SAVEPOINT"), "{all:?}");
        assert!(tagged("RELEASE SAVEPOINT"), "{all:?}");
        // `COMMIT` / `ROLLBACK` are not asserted: they stay untagged (known gap, UPSTREAM U3).
    }
}
