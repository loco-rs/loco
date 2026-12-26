//! A blank `annotate` note or optimizer hint writes nothing (Rails `compact_blank!`).
use loco_orm::prelude::*;
use loco_orm::Error;

use super::support::{run, statements, targets};

#[model(table_name = "blank_notes")]
#[has_many(replies: Reply, foreign_key = note_id, scope = |q| q.annotate(" ").annotate("kept"))]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

#[model(table_name = "blank_replies")]
#[belongs_to(note: Note)]
pub struct Reply {
    pub id: Id<Reply>,
    pub note_id: Id<Note>,
}

#[tokio::test]
async fn a_blank_note_or_hint_writes_nothing() {
    for options in targets("own_blank").await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE blank_notes (id bigint PRIMARY KEY, body text NOT NULL)",
            "CREATE TABLE blank_replies (id bigint PRIMARY KEY, note_id bigint NOT NULL)",
            "INSERT INTO blank_notes VALUES (1, 'a')",
            "INSERT INTO blank_replies VALUES (1, 1)",
        ] {
            run(&db, sql).await;
        }
        let log = statements(&db);
        let blank = || {
            Note::query()
                .annotate("")
                .annotate(" \t")
                .optimizer_hints("")
                .optimizer_hints("\n")
        };
        assert_eq!(blank().all().on(&db).await.unwrap().len(), 1);
        assert_eq!(blank().count().on(&db).await.unwrap(), 1);
        assert!(blank().exists().on(&db).await.unwrap());
        assert_eq!(
            blank()
                .select(Note::body)
                .annotate("")
                .all()
                .on(&db)
                .await
                .unwrap(),
            ["a"]
        );
        let merged = Note::query().merge(blank());
        assert_eq!(merged.count().on(&db).await.unwrap(), 1);
        assert_eq!(
            blank()
                .filter(Note::body.eq("a"))
                .change()
                .set(Note::body, "b")
                .update_all()
                .on(&db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            blank()
                .filter(Note::body.eq("z"))
                .delete_all()
                .on(&db)
                .await
                .unwrap(),
            0
        );
        assert!(!log.all().is_empty());
        for sql in log.all() {
            assert!(!sql.contains("/*"), "{sql}");
        }

        // The one that says something stays.
        let log = statements(&db);
        let notes = Note::query()
            .annotate("")
            .annotate("x")
            .optimizer_hints("")
            .optimizer_hints("y");
        notes.all().on(&db).await.unwrap();
        let sql = log.all().remove(0);
        assert!(sql.starts_with("SELECT /*+ y */ "), "{sql}");
        assert!(sql.ends_with(" /* x */"), "{sql}");

        let log = statements(&db);
        let note = Note::find(1).on(&db).await.unwrap();
        note.related(Note::replies).all().on(&db).await.unwrap();
        Note::query()
            .includes(Note::replies)
            .all()
            .on(&db)
            .await
            .unwrap();
        let noted: Vec<_> = log.all().into_iter().filter(|s| s.contains("/*")).collect();
        assert_eq!(noted.len(), 2, "{noted:?}");
        assert!(
            noted
                .iter()
                .all(|s| s.contains(" /* kept */") && !s.contains("/*  */")),
            "{noted:?}"
        );
    }
}

/// Rails `select("")`, `group("")`: `compact_blank` drops the text. Where the caller is promised a value for it, it
/// is refused, not sent.
#[tokio::test]
async fn a_blank_text_selects_and_groups_nothing() {
    use loco_orm::sql::raw_expr;
    for options in targets("own_blank_text").await {
        let db = Db::connect_with(options).await.unwrap();
        let dialect = db.dialect();
        let blank = || raw_expr::<String>(" ");
        let plain = Note::query().to_sql(dialect).unwrap();
        for query in [
            Note::query().narrow_select(blank()),
            Note::query().group_records(blank()),
        ] {
            assert_eq!(query.to_sql(dialect).unwrap(), plain);
        }
        let narrowed = Note::query().narrow_select((Note::id, blank()));
        assert_eq!(
            narrowed.to_sql(dialect).unwrap(),
            Note::query()
                .narrow_select(Note::id)
                .to_sql(dialect)
                .unwrap()
        );
        let sent = statements(&db);
        let refused = [
            Note::query().select(blank()).all().on(&db).await.err(),
            Note::query()
                .select((Note::body, blank()))
                .all()
                .on(&db)
                .await
                .err(),
            Note::query().group(blank()).count().on(&db).await.err(),
        ];
        for error in refused {
            assert!(
                matches!(&error, Some(Error::Configuration(text)) if text.contains("blank")),
                "{error:?}"
            );
        }
        assert_eq!(sent.all(), [""; 0]);
    }
}
