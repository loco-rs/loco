//! D2011: `column_exists` / `index_exists` inside `change_table` (Rails
//! `Table#column_exists?`, `Table#index_exists?`) and on `Schema`. The answers are the
//! live schema's, read before the migration body is recorded the second time.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use std::cell::RefCell;

use common::{dbs, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrator};
use loco_orm::{Db, Dialect, Reflect};

// `#[tokio::test]` runs each test on its own thread, so this is per test.
thread_local! {
    static SEEN: RefCell<Vec<(String, bool)>> = const { RefCell::new(Vec::new()) };
}

fn note(what: &str, answer: bool) {
    SEEN.with(|s| s.borrow_mut().push((what.to_owned(), answer)));
}

fn base(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.string("title").null();
        t.string("slug").null();
        t.index("slug");
    });
}

/// Adds what is missing and leaves what is there alone: run twice, it adds `slug` and
/// its index only the first time they are absent.
fn guarded(s: &mut Schema) {
    let schema_level = s.column_exists("posts", "title");
    note("schema title", schema_level);
    s.change_table("posts", |t| {
        note("slug before", t.column_exists("slug"));
        if !t.column_exists("slug") {
            t.string("slug").null();
        }
        note("slug after add", t.column_exists("slug"));
        note("kind before", t.column_exists("kind"));
        if !t.column_exists("kind") {
            t.string("kind").null();
        }
        note("kind after add", t.column_exists("kind"));
        note("slug index", t.index_exists("slug"));
        if !t.index_exists("slug") {
            t.index("slug");
        }
        note("kind index", t.index_exists("kind"));
        if !t.index_exists("kind") {
            t.index("kind");
        }
        note("kind index after add", t.index_exists("kind"));
        t.rename("title", "headline");
        note("title after rename", t.column_exists("title"));
        note("headline after rename", t.column_exists("headline"));
    });
}

async fn columns(db: &Db) -> Vec<String> {
    let mut c: Vec<String> = db
        .schema()
        .columns("posts")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    c.sort();
    c
}

fn answers() -> std::collections::BTreeMap<String, bool> {
    SEEN.with(|s| s.borrow_mut().drain(..).collect())
}

#[tokio::test]
async fn probes_answer_from_the_live_schema() {
    for db in dbs("ar_change_exists").await {
        answers();
        let m = Migrator::new(&db, two(F(base), F(guarded)));
        m.up().await.unwrap();
        let seen = answers();
        let d = db.dialect();
        // The live read: `slug` and its index exist, `kind` and its index do not.
        assert!(seen["schema title"], "{d:?} {seen:?}");
        assert!(seen["slug before"], "{d:?} {seen:?}");
        assert!(seen["slug index"], "{d:?} {seen:?}");
        assert!(!seen["kind before"], "{d:?} {seen:?}");
        assert!(!seen["kind index"], "{d:?} {seen:?}");
        // What the block did above the call counts.
        assert!(seen["kind after add"], "{d:?} {seen:?}");
        assert!(seen["kind index after add"], "{d:?} {seen:?}");
        assert!(!seen["title after rename"], "{d:?} {seen:?}");
        assert!(seen["headline after rename"], "{d:?} {seen:?}");
        // `slug` was not added a second time (that would have failed), `kind` was.
        assert_eq!(
            columns(&db).await,
            ["headline", "id", "kind", "slug"],
            "{d:?}"
        );
    }
}

#[tokio::test]
async fn without_a_database_probes_answer_false() {
    answers();
    let db = common::sqlite().await;
    let plan = Migrator::new(&db, two(F(base), F(guarded)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap();
    let seen = answers();
    assert!(!seen["slug before"], "{seen:?}");
    // So `plan` shows the statements for a database that has none of it.
    assert!(
        plan.iter().any(|l| l.contains("ADD COLUMN \"kind\"")),
        "{plan:?}"
    );
}

fn overlay(s: &mut Schema) {
    s.create_table("things", |t| {
        t.id();
    });
    s.change_table("things", |t| {
        note("created_at before", t.column_exists("created_at"));
        t.timestamps();
        note("created_at after timestamps", t.column_exists("created_at"));
        note("updated_at after timestamps", t.column_exists("updated_at"));
        t.remove_timestamps();
        note("created_at after remove", t.column_exists("created_at"));
        t.references("owner_id", "owners").foreign_key(true);
        note("owner column", t.column_exists("owner_id"));
        note("owner index", t.index_exists("owner_id"));
        t.remove_reference("owner_id", "owners").foreign_key(true);
        note("owner column after remove", t.column_exists("owner_id"));
        note("owner index after remove", t.index_exists("owner_id"));
        t.morph("subject");
        note("morph type", t.column_exists("subject_type"));
        note("morph id", t.column_exists("subject_id"));
        t.remove_morph("subject");
        note("morph type after remove", t.column_exists("subject_type"));
    });
}

#[tokio::test]
async fn a_block_sees_its_own_timestamps_references_and_morphs() {
    answers();
    let db = common::sqlite().await;
    Migrator::new(&db, two(F(base), F(overlay)))
        .plan(Direction::Up, Dialect::Sqlite)
        .unwrap();
    let seen = answers();
    for (what, want) in [
        ("created_at before", false),
        ("created_at after timestamps", true),
        ("updated_at after timestamps", true),
        ("created_at after remove", false),
        ("owner column", true),
        ("owner index", true),
        ("owner column after remove", false),
        ("owner index after remove", false),
        ("morph type", true),
        ("morph id", true),
        ("morph type after remove", false),
    ] {
        assert_eq!(seen[what], want, "{what}: {seen:?}");
    }
}

/// A later probe sees what earlier operations of the same migration did, as in Rails
/// where each runs at once (D2013).
fn sequence(s: &mut Schema) {
    note("tags before", s.column_exists("tags", "name"));
    s.create_table("tags", |t| {
        t.id();
        t.string("name");
        t.index("name");
    });
    note("tags name", s.column_exists("tags", "name"));
    note("tags name index", s.index_exists("tags", "name"));
    note("tags colour before", s.column_exists("tags", "colour"));
    s.add_column("tags", "colour", |c| {
        c.string().null();
    });
    note("tags colour after add", s.column_exists("tags", "colour"));
    s.change_table("tags", |t| {
        note("block sees colour", t.column_exists("colour"));
        note("block sees name index", t.index_exists("name"));
        t.remove_index("name");
        note("block name index removed", t.index_exists("name"));
    });
    note("schema name index removed", s.index_exists("tags", "name"));
    s.rename_column("tags", "colour", "color");
    note("colour renamed away", s.column_exists("tags", "colour"));
    note("color renamed in", s.column_exists("tags", "color"));
    s.rename_table("tags", "labels");
    note("tags renamed away", s.column_exists("tags", "name"));
    note("labels has color", s.column_exists("labels", "color"));
    s.drop_table("labels");
    note("labels dropped", s.column_exists("labels", "color"));
}

#[tokio::test]
async fn a_later_probe_sees_the_earlier_operations_of_its_migration() {
    for db in dbs("ar_change_exists_seq").await {
        answers();
        Migrator::new(&db, two(F(base), F(sequence)))
            .up()
            .await
            .unwrap();
        let seen = answers();
        let d = db.dialect();
        for (what, want) in [
            ("tags before", false),
            ("tags name", true),
            ("tags name index", true),
            ("tags colour before", false),
            ("tags colour after add", true),
            ("block sees colour", true),
            ("block sees name index", true),
            ("block name index removed", false),
            ("schema name index removed", false),
            ("colour renamed away", false),
            ("color renamed in", true),
            ("tags renamed away", false),
            ("labels has color", true),
            ("labels dropped", false),
        ] {
            assert_eq!(seen[what], want, "{d:?} {what}: {seen:?}");
        }
    }
}

fn constrained(s: &mut Schema) {
    s.create_table("owners", |t| {
        t.id();
    });
    s.create_table("items", |t| {
        t.id();
        t.integer("owner_id").null();
        t.integer("price").null();
        t.integer("qty").null();
        t.foreign_key("owners").column("owner_id");
        t.check_constraint("price_ok", "price >= 0");
    });
}

fn probing(s: &mut Schema) {
    s.change_table("items", |t| {
        note("fk to owners", t.foreign_key_exists("owners"));
        note("fk to nobody", t.foreign_key_exists("nobody"));
        note("fk on owner_id", t.foreign_key_exists_on("owner_id"));
        note("fk on qty", t.foreign_key_exists_on("qty"));
        note("check price_ok", t.check_constraint_exists("price_ok"));
        note("check qty_ok", t.check_constraint_exists("qty_ok"));
        t.check_constraint("qty_ok", "qty >= 0");
        note(
            "check qty_ok after add",
            t.check_constraint_exists("qty_ok"),
        );
        t.remove_check_constraint("price_ok", "price >= 0");
        note(
            "check price_ok after remove",
            t.check_constraint_exists("price_ok"),
        );
        t.foreign_key("owners").column("qty");
        note("fk on qty after add", t.foreign_key_exists_on("qty"));
        t.remove_foreign_key("owners").column("owner_id");
        note(
            "fk on owner_id after remove",
            t.foreign_key_exists_on("owner_id"),
        );
        note("fk to owners after", t.foreign_key_exists("owners"));
    });
}

#[tokio::test]
async fn foreign_key_and_check_probes_see_the_live_schema_and_the_block() {
    for db in dbs("ar_change_exists_fk").await {
        answers();
        Migrator::new(&db, two(F(constrained), F(probing)))
            .up()
            .await
            .unwrap();
        let seen = answers();
        let d = db.dialect();
        for (what, want) in [
            ("fk to owners", true),
            ("fk to nobody", false),
            ("fk on owner_id", true),
            ("fk on qty", false),
            ("check price_ok", true),
            ("check qty_ok", false),
            ("check qty_ok after add", true),
            ("check price_ok after remove", false),
            ("fk on qty after add", true),
            ("fk on owner_id after remove", false),
            ("fk to owners after", true),
        ] {
            assert_eq!(seen[what], want, "{d:?} {what}: {seen:?}");
        }
    }
}
