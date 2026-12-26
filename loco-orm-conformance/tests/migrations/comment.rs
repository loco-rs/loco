//! `comment_test.rb`, the reflection rows (D120, D229). Comments exist on PostgreSQL only; a
//! blank comment is no comment. loco-orm comments columns (`comment(..)`), tables
//! (`t.comment(..)`, `change_table_comment`) and indexes (`IndexBuilder::comment`); the rows
//! below read them back through `db.schema()` and the schema dump.
use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("commenteds", |t| {
            t.comment("A table with comment");
            t.id();
            t.string("name")
                .null()
                .comment("Comment should help clarify the column purpose");
            t.boolean("obvious")
                .null()
                .comment("Question is: should you comment obviously named objects?");
            t.string("content").null();
            t.index("name").comment(
                "\"Very important\" index that powers all the performance.\nAnd it's fun!",
            );
        });
        s.create_table("blank_comments", |t| {
            t.comment(" ");
            t.id();
            t.string("space_comment").null().comment(" ");
            t.string("empty_comment").null().comment("");
            t.string("nil_comment").null();
            t.string("absent_comment").null();
            t.index("space_comment").comment(" ");
            t.index("empty_comment").comment("");
            t.index("nil_comment");
            t.index("absent_comment");
        });
        s.create_table("pk_commenteds", |t| {
            t.comment("Table comment");
            t.id().comment("Primary key comment");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn comment__test_default_primary_key_comment() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let col = m
        .db()
        .schema()
        .column("commenteds", "id")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    check("L57", &col.expect("commenteds.id").comment);
}

#[tokio::test]
async fn comment__test_column_created_in_block() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let col = m
        .db()
        .schema()
        .column("commenteds", "name")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    check("L62", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L63", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_blank_columns_created_in_block() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for field in [
        "space_comment",
        "empty_comment",
        "nil_comment",
        "absent_comment",
    ] {
        let col = m
            .db()
            .schema()
            .column("blank_comments", field)
            .await
            .unwrap_or_else(|e| panic!("column: {e}"));
        let col = col.unwrap_or_else(|| panic!("blank_comments.{field}"));
        check("L69", &Sym::new(rails_type(col.ty)));
        check("L70", &col.comment);
    }
}

#[tokio::test]
async fn comment__test_blank_indexes_created_in_block() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let indexes = m
        .db()
        .schema()
        .indexes("blank_comments")
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"));
    // The four indexes of the table, one by one: a fifth or a missing one has no recorded value.
    for (n, index) in indexes[..4].iter().enumerate() {
        check(&format!("L76#{n}"), &index.comment);
    }
    check("L76#3", &indexes.get(4).map(|extra| &extra.name));
}

#[tokio::test]
async fn comment__test_add_column_with_comment_later() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("commenteds", "rating", |c| {
            c.integer()
                .null()
                .comment("I am running out of imagination");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let col = m
        .db()
        .schema()
        .column("commenteds", "rating")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    check("L85", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L86", &col.and_then(|c| c.comment));
}

// ---- table, index and column comment changes (D229) -------------------------------------

/// `connection.table_comment(table)`.
async fn table_comment(m: &Mig, table: &str) -> Option<String> {
    m.db()
        .schema()
        .table(table)
        .await
        .unwrap_or_else(|e| panic!("table: {e}"))
        .and_then(|t| t.comment)
}

/// `Commented.columns_hash[name]`.
async fn column(m: &Mig, table: &str, name: &str) -> Option<loco_orm::reflect::DbColumn> {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
}

#[tokio::test]
async fn comment__test_add_index_with_comment_later() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("commenteds", "obvious")
            .name("idx_obvious")
            .comment("We need to see obvious comments");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let index = m
        .db()
        .schema()
        .indexes("commenteds")
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"))
        .into_iter()
        .find(|i| i.name == "idx_obvious");
    check("L92", &index.and_then(|i| i.comment));
}

#[tokio::test]
async fn comment__test_add_comment_to_column() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_column("commenteds", "content", |c| {
            c.string().null().comment("Whoa, content describes itself!");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let col = column(&m, "commenteds", "content").await;
    check("L101", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L102", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_remove_comment_from_column() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_column("commenteds", "obvious", |c| {
            c.string().null().no_comment();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let col = column(&m, "commenteds", "obvious").await;
    check("L111", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L112", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_rename_column_preserves_comment() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("commenteds", "rating", |c| {
            c.string().null().comment("I am running out of imagination");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| s.rename_column("commenteds", "rating", "new_rating"))
        .await
        .unwrap_or_else(|e| panic!("rename_column: {e}"));
    let col = column(&m, "commenteds", "new_rating").await;
    check("L122", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L123", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_change_table_comment() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table_comment(
            "commenteds",
            Some("A table with comment"),
            Some("Edited table comment"),
        );
    })
    .await
    .unwrap_or_else(|e| panic!("change_table_comment: {e}"));
    check("L166", &table_comment(&m, "commenteds").await);
}

#[tokio::test]
async fn comment__test_change_table_comment_to_nil() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.change_table_comment("commenteds", Some("A table with comment"), None))
        .await
        .unwrap_or_else(|e| panic!("change_table_comment: {e}"));
    check("L171", &table_comment(&m, "commenteds").await);
}

#[tokio::test]
async fn comment__test_change_column_comment() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| s.change_column_comment("commenteds", "id", None, Some("Edited column comment")))
        .await
        .unwrap_or_else(|e| panic!("change_column_comment: {e}"));
    let col = column(&m, "commenteds", "id").await;
    check("L177", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_change_column_comment_to_nil() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_column_comment(
            "commenteds",
            "name",
            Some("Comment should help clarify the column purpose"),
            None,
        );
    })
    .await
    .unwrap_or_else(|e| panic!("change_column_comment: {e}"));
    let col = column(&m, "commenteds", "name").await;
    check("L187", &col.and_then(|c| c.comment));
}

#[tokio::test]
async fn comment__test_comment_on_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let col = column(&m, "pk_commenteds", "id").await;
    check("L192", &col.and_then(|c| c.comment));
    check("L193", &table_comment(&m, "pk_commenteds").await);
}

// ---- the schema dump of comments (D229) -------------------------------------------------

/// `dump_table_schema table`.
async fn dump_table(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn comment__test_schema_dump_with_comments() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("commenteds", "rating", |c| {
            c.integer()
                .null()
                .comment("I am running out of imagination");
        });
        s.change_column("commenteds", "content", |c| {
            c.string().null().comment("Whoa, content describes itself!");
        });
        s.change_column("commenteds", "content", |c| {
            c.string().null();
        });
        s.change_column("commenteds", "obvious", |c| {
            c.string().null().no_comment();
        });
        s.add_index("commenteds", "obvious")
            .name("idx_obvious")
            .comment("We need to see obvious comments");
    })
    .await
    .unwrap_or_else(|e| panic!("changes: {e}"));
    let out = dump_table(&m, "commenteds").await;
    check_match(
        "L136",
        &out,
        r#"s\.create_table\("commenteds", \|t\| \{\n\s+t\.comment\("A table with comment"\);"#,
    );
    check_match(
        "L137",
        &out,
        r#"t\.string\("name"\)\.null\(\)\.comment\("Comment should help clarify the column purpose"\);"#,
    );
    check_match("L138", &out, r#"t\.string\("obvious"\)\.null\(\);"#);
    check_match(
        "L139",
        &out,
        r#"t\.string\("content"\)\.null\(\)\.comment\("Whoa, content describes itself!"\);"#,
    );
    check_match(
        "L140",
        &out,
        r#"t\.integer\("rating"\)\.null\(\)\.comment\("I am running out of imagination"\);"#,
    );
    check_match(
        "L141",
        &out,
        r#"t\.index\("name"\)\.name\("index_commenteds_on_name"\)\.comment\("\\"Very important\\" index that powers all the performance\.\\nAnd it's fun!"\);"#,
    );
    check_match(
        "L142",
        &out,
        r#"t\.index\("obvious"\)\.name\("idx_obvious"\)\.comment\("We need to see obvious comments"\);"#,
    );
}

#[tokio::test]
async fn comment__test_schema_dump_omits_blank_comments() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let out = dump_table(&m, "blank_comments").await;
    check_match("L148", &out, r#"s\.create_table\("blank_comments""#);
    check_match(
        "L149",
        &out,
        r#"s\.create_table\("blank_comments", \|t\| \{\n\s+t\.comment"#,
    );
    for (matches, absent, column) in [
        ("L151", "L152", "space_comment"),
        ("L154", "L155", "empty_comment"),
        ("L157", "L158", "nil_comment"),
        ("L160", "L161", "absent_comment"),
    ] {
        check_match(
            matches,
            &out,
            &format!(r#"t\.string\("{column}"\)\.null\(\);"#),
        );
        check_match(
            absent,
            &out,
            &format!(r#"t\.string\("{column}"\)[^;\n]*\.comment"#),
        );
    }
}

#[tokio::test]
async fn comment__test_schema_dump_with_primary_key_comment() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let out = dump_table(&m, "pk_commenteds").await;
    check_match(
        "L198",
        &out,
        r#"s\.create_table\("pk_commenteds", \|t\| \{\n\s+t\.comment\("Table comment"\);\n\s+t\.id\(\)\.comment\("Primary key comment"\);"#,
    );
}
