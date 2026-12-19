//! `#[polymorphic(.., dependent = delete)]` is Rails' `belongs_to :x, polymorphic: true, dependent: :destroy` and
//! `delegated_type .., dependent: :destroy` (D2202): the target row goes through its own delete after this record,
//! as itself (not `destroyed_by_association`), whichever class the key names. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: scratch::Serial = scratch::Serial::new("xc_morph_dependent_SERIAL");

#[model(table_name = "xc_md_messages", callbacks)]
pub struct Message {
    pub id: Id<Message>,
    pub subject: String,
}

#[model(table_name = "xc_md_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}

impl Callbacks for Message {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            LOG.lock()
                .unwrap()
                .push(format!("message {} by_association={by}", row.subject));
            Ok(())
        });
    }
}

#[model(table_name = "xc_md_receipts")]
#[delegated_type(entryable(Message, Comment))]
pub struct Receipt {
    pub id: Id<Receipt>,
    #[polymorphic(Message, Comment, dependent = delete)]
    pub entryable: ReceiptEntryable,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let m = Message::new()
        .set(Message::subject, "m")
        .create()
        .on(db)
        .await
        .unwrap();
    let c = Comment::new()
        .set(Comment::body, "c")
        .create()
        .on(db)
        .await
        .unwrap();
    let keep = Message::new()
        .set(Message::subject, "keep")
        .create()
        .on(db)
        .await
        .unwrap();
    let rm = Receipt::new()
        .set(Receipt::entryable, m.id)
        .create()
        .on(db)
        .await
        .unwrap();
    let rc = Receipt::new()
        .set(Receipt::entryable, c.id)
        .create()
        .on(db)
        .await
        .unwrap();
    LOG.lock().unwrap().clear();
    rm.destroy().on(db).await.unwrap();
    assert_eq!(
        std::mem::take(&mut *LOG.lock().unwrap()),
        ["message m by_association=false"]
    );
    assert_eq!(Message::query().count().on(db).await.unwrap(), 1);
    rc.destroy().on(db).await.unwrap();
    assert_eq!(Comment::query().count().on(db).await.unwrap(), 0);
    assert_eq!(Message::find(keep.id).on(db).await.unwrap().subject, "keep");
}

#[tokio::test]
async fn sqlite_morph_dependent() {
    let _g = SERIAL.lock().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_md_messages (id INTEGER PRIMARY KEY AUTOINCREMENT, subject TEXT NOT NULL)",
            "CREATE TABLE xc_md_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)",
            "CREATE TABLE xc_md_receipts (id INTEGER PRIMARY KEY AUTOINCREMENT, entryable_type TEXT NOT NULL, entryable_id INTEGER NOT NULL)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_morph_dependent() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _g = SERIAL.lock().await;
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_md_messages, xc_md_comments, xc_md_receipts",
            "CREATE TABLE xc_md_messages (id bigserial PRIMARY KEY, subject text NOT NULL)",
            "CREATE TABLE xc_md_comments (id bigserial PRIMARY KEY, body text NOT NULL)",
            "CREATE TABLE xc_md_receipts (id bigserial PRIMARY KEY, entryable_type text NOT NULL, entryable_id bigint NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_md_messages, xc_md_comments, xc_md_receipts")
        .run()
        .on(&db)
        .await
        .unwrap();
}
