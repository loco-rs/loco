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
