//! What a dump writes for the parts of an index or a constraint the DSL has no word for.
use loco_orm::migrate::DumpOptions;
use loco_orm::{Db, Reflect};

use super::common::{pg, sqlite};
use super::up;

async fn dump(db: &Db) -> String {
    db.dump_schema(&DumpOptions::new()).await.unwrap().render()
}

#[tokio::test]
async fn the_collation_of_an_index_is_dumped() {
    let sqlite = sqlite().await;
    up(&sqlite, 1, |s| {
        s.create_table("notes", |t| {
            t.string("title");
            t.string("kind");
        });
        s.execute(
            "CREATE INDEX by_title ON notes (title COLLATE NOCASE DESC, kind) WHERE kind <> 'x'",
        );
        s.execute("CREATE INDEX by_kind ON notes (kind) WHERE title <> 'collate'");
    })
    .await
    .unwrap();
    let text = dump(&sqlite).await;
    assert!(
        text.contains(
            r#"t.index(Vec::<&str>::new()).expression("title COLLATE NOCASE DESC, kind").name("by_title").where_("kind <> 'x'");"#
        ),
        "{text}"
    );
    assert!(
        text.contains(r#"t.index("kind").name("by_kind")"#),
        "{text}"
    );

    let Some(db) = pg("mg_dump_collation").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("notes", |t| {
            t.string("title");
            t.string("kind");
        });
        s.execute(r#"CREATE INDEX by_title ON notes (title COLLATE "C" DESC, kind)"#);
        s.execute("CREATE INDEX by_lower ON notes (lower(title) text_pattern_ops DESC NULLS LAST)");
        s.execute("CREATE INDEX by_kind ON notes (kind DESC)");
        s.execute(
            "CREATE INDEX by_case ON notes ((CASE WHEN kind = 'a  ( b' THEN 1 ELSE 2 END) DESC)",
        );
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    for call in [
        r#"t.index(Vec::<&str>::new()).expression("title COLLATE \"C\" DESC, kind").name("by_title");"#,
        r#"t.index(Vec::<&str>::new()).expression("lower(title::text) text_pattern_ops DESC NULLS LAST").name("by_lower");"#,
        r#"t.index("kind").name("by_kind").desc("kind");"#,
        "WHEN kind::text = 'a  ( b'::text THEN 1 ELSE 2 END",
    ] {
        assert!(text.contains(call), "{call}\n{text}");
    }
}

#[tokio::test]
async fn a_constraint_the_dsl_cannot_say_is_dumped_as_its_statement() {
    let Some(db) = pg("mg_dump_constraints").await else {
        return;
    };
    let statements = [
        "ALTER TABLE parts ADD CONSTRAINT positive CHECK ((n > 0)) NO INHERIT",
        "ALTER TABLE parts ADD CONSTRAINT whole FOREIGN KEY (a, b) REFERENCES pairs(a, b) MATCH FULL",
        "ALTER TABLE parts ADD CONSTRAINT partly FOREIGN KEY (a, c) REFERENCES pairs(a, b) ON DELETE SET NULL (c)",
    ];
    up(&db, 1, |s| {
        s.create_table("pairs", |t| {
            t.integer("a");
            t.integer("b");
            t.index(["a", "b"]).unique();
        });
        s.create_table("parts", |t| {
            t.integer("a");
            t.integer("b");
            t.integer("c");
            t.integer("n");
            t.check_constraint("small", "n < 10");
        });
        s.execute("ALTER TABLE parts ADD CONSTRAINT positive CHECK (n > 0) NO INHERIT");
        s.execute("ALTER TABLE parts ADD CONSTRAINT whole FOREIGN KEY (a, b) REFERENCES pairs (a, b) MATCH FULL");
        s.execute(
            "ALTER TABLE parts ADD CONSTRAINT partly FOREIGN KEY (a, c) REFERENCES pairs (a, b) ON DELETE SET NULL (c)",
        );
    })
    .await
    .unwrap();
    let text = dump(&db).await;
    for sql in statements {
        assert!(
            text.contains(&format!("s.execute(\"{sql}\");")),
            "{sql}\n{text}"
        );
    }
    assert!(
        text.contains(r#"t.check_constraint("small", "n < 10");"#),
        "{text}"
    );
    assert!(!text.contains("add_foreign_key"), "{text}");
    let checks = db.schema().check_constraints("parts").await.unwrap();
    assert!(checks.iter().any(|c| c.expression == "n > 0"), "{checks:?}");
}

/// Three virtual tables, each with tables of its own in the file, and an ordinary table whose name
/// looks like one of those.
fn with_virtual_tables(s: &mut loco_orm::migrate::Schema) {
    s.create_virtual_table("places", "rtree", ["id", "min_x", "max_x"]);
    s.create_virtual_table("old_notes", "fts4", ["title"]);
    s.create_virtual_table("notes", "fts5", ["title"]);
    s.create_table("places_data", |t| {
        t.string("kind");
        t.index("kind");
    });
}

#[tokio::test]
async fn the_tables_a_virtual_table_keeps_are_not_dumped() {
    let db = sqlite().await;
    up(&db, 1, with_virtual_tables).await.unwrap();
    let schema = db.schema();
    let names: Vec<String> = schema
        .all_tables()
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .filter(|name| !name.starts_with("schema_") && !name.starts_with("loco_"))
        .collect();
    assert_eq!(names, ["places_data"]);
    let text = dump(&db).await;
    for call in [
        r#"s.create_table("places_data""#,
        r#"s.create_virtual_table("places", "rtree""#,
        r#"s.create_virtual_table("old_notes", "fts4""#,
        r#"s.create_virtual_table("notes", "fts5""#,
    ] {
        assert!(text.contains(call), "{call}\n{text}");
    }
    assert_eq!(text.matches("create_").count(), 4, "{text}");
}

#[tokio::test]
async fn a_structure_file_with_virtual_tables_loads() {
    use loco_orm::structure::{dump, load, StructureDump};
    let dir = std::env::temp_dir().join(format!("loco_orm_virtual_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = |name: &str| format!("sqlite://{}/{name}.db?mode=rwc", dir.display());
    let from = Db::connect(&url("from")).await.unwrap();
    up(&from, 1, with_virtual_tables).await.unwrap();
    let file = dir.join("structure.sql");
    dump(&url("from"), &file, &StructureDump::default())
        .await
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("places_node"), "{text}");
    assert!(text.contains("places_data"), "{text}");
    load(&url("to"), &file).await.unwrap();
    let to = Db::connect(&url("to")).await.unwrap();
    assert_eq!(
        to.schema().tables().await.unwrap(),
        from.schema().tables().await.unwrap()
    );
    from.close().await;
    to.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_schema_with_virtual_tables_replaces_one_that_has_them() {
    let db = sqlite().await;
    up(&db, 1, with_virtual_tables).await.unwrap();
    let before = db.schema().tables().await.unwrap();
    let migrations =
        loco_orm::migrate::Migrations::new().add(1, "change", super::F(with_virtual_tables));
    loco_orm::migrate::Migrator::new(&db, migrations)
        .load_schema(with_virtual_tables)
        .await
        .unwrap();
    assert_eq!(db.schema().tables().await.unwrap(), before);
}
