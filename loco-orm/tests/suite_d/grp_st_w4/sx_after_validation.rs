//! D1118: Rails runs `after_validation` whether or not the rules passed (`valid?` yields, then the
//! after callbacks run), so an invalid create still logs it and still fails with `Validation`.
use std::sync::Mutex;

use loco_orm::prelude::*;

static HISTORY: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

#[model(table_name = "sx_av_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    #[validate(presence)]
    pub title: String,
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                HISTORY.lock().unwrap().push("before_validation");
                Ok(())
            })
            .after_validation(|_| {
                HISTORY.lock().unwrap().push("after_validation");
                Ok(())
            });
    }
}

#[tokio::test]
async fn after_validation_runs_on_invalid() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    loco_orm::raw::execute(
        "CREATE TABLE sx_av_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    let bad = Note::new().set(Note::title, "").create().on(&db).await;
    assert!(matches!(bad, Err(Error::Validation(_))));
    assert_eq!(
        std::mem::take(&mut *HISTORY.lock().unwrap()),
        ["before_validation", "after_validation"]
    );
    Ok(())
}
