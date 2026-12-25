//! How much memory a list from a SQLite file takes while it is read.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

use loco_orm::{prelude::*, raw, Db};

#[model(table_name = "list_memory_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

const ROWS: usize = 2000;

/// The text of note `n`: 0 to 1,999 bytes, in no order.
fn length(n: usize) -> usize {
    n * 7919 % 2000
}

/// The most bytes held at once for each row while the notes are read.
fn read(url: &str) -> usize {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = runtime.block_on(async {
        let db = Db::connect(url).await.unwrap();
        for sql in [
            "DROP TABLE IF EXISTS list_memory_notes",
            "CREATE TABLE list_memory_notes (id BIGINT PRIMARY KEY NOT NULL, body TEXT NOT NULL)",
        ] {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
        let notes = (1..=ROWS).map(|n| {
            Note::new()
                .set(Note::id, Id::<Note>::from(n as i64))
                .set(Note::body, "x".repeat(length(n)))
        });
        Note::insert_all(notes).run().on(&db).await.unwrap();
        db
    });
    let mut notes = Vec::new();
    let mut held = usize::MAX;
    for _ in 0..5 {
        let info = allocation_counter::measure(|| {
            notes = runtime.block_on(async {
                Note::query()
                    .order(Note::id.asc())
                    .all()
                    .on(&db)
                    .await
                    .unwrap()
            });
        });
        held = held.min(info.bytes_max as usize / ROWS);
    }
    runtime.block_on(async {
        raw::execute("DROP TABLE list_memory_notes")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.close().await;
    });
    assert_eq!(notes.len(), ROWS);
    for (at, note) in notes.iter().enumerate() {
        assert_eq!(
            (*note.id.get(), note.body.len()),
            (at as i64 + 1, length(at + 1))
        );
    }
    held
}

/// Parts of 128 rows whose texts differ in length: a buffer sized for one part is
/// too small for the next.
#[test]
fn a_list_from_sqlite_takes_little_more_than_its_text() {
    let file = std::env::temp_dir().join(format!("loco_orm_list_{}.sqlite", std::process::id()));
    let held = read(&format!("sqlite://{}?mode=rwc", file.display()));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
    }
    let text = (1..=ROWS).map(length).sum::<usize>() / ROWS;
    eprintln!("held {held} bytes a row, text {text}");
    assert!(held <= text + 300, "{held} bytes a row for {text} of text");
}
