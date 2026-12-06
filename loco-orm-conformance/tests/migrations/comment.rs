//! `comment_test.rb`, the reflection rows (D120). Comments exist on PostgreSQL only; a blank
//! comment is no comment. loco-orm comments columns (`comment(..)`), not tables or indexes, so
//! the table and index comments of the setup are left out; the rows below read column comments
//! and the (comment-less) indexes back through `db.schema()`.
use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("commenteds", |t| {
            t.id();
            t.string("name")
                .null()
                .comment("Comment should help clarify the column purpose");
            t.boolean("obvious")
                .null()
                .comment("Question is: should you comment obviously named objects?");
            t.string("content").null();
            t.index("name");
        });
        s.create_table("blank_comments", |t| {
            t.id();
            t.string("space_comment").null().comment(" ");
            t.string("empty_comment").null().comment("");
            t.string("nil_comment").null();
            t.string("absent_comment").null();
            t.index("space_comment");
            t.index("empty_comment");
            t.index("nil_comment");
            t.index("absent_comment");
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
        .unwrap_or(None);
    check("L57", &col.and_then(|c| c.comment));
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
        .unwrap_or(None);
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
            .unwrap_or(None);
        check("L69", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
        check("L70", &col.and_then(|c| c.comment));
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
        .unwrap_or_default();
    for index in indexes {
        check("L76", &index.comment);
    }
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
        .unwrap_or(None);
    check("L85", &col.as_ref().map(|c| Sym::new(rails_type(c.ty))));
    check("L86", &col.and_then(|c| c.comment));
}
