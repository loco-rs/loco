//! A write that is built and never awaited is named in the log of a debug build.

use std::fmt::Debug;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use tracing::field::{Field, Visit};

use super::common::sqlite;

#[model(table_name = "unawaited_marks")]
pub struct UnawaitedMark {
    pub id: Id<UnawaitedMark>,
    pub n: i64,
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

struct Text<'a>(&'a mut String);
impl Visit for Text<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.push_str(&format!("{}={value:?} ", field.name()));
    }
}

impl tracing::Subscriber for Log {
    fn enabled(&self, meta: &tracing::Metadata<'_>) -> bool {
        meta.target() == "loco_orm::unawaited"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut text = String::new();
        event.record(&mut Text(&mut text));
        self.0.lock().unwrap().push(text);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

impl Log {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[tokio::test]
async fn a_write_nobody_awaits_is_named() {
    let db = sqlite().await;
    loco_orm::raw::execute("CREATE TABLE unawaited_marks (id INTEGER PRIMARY KEY, n integer)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let log = Log::default();
    let _guard = tracing::subscriber::set_default(log.clone());

    let mark = UnawaitedMark::new()
        .set(UnawaitedMark::n, 1)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(log.take(), Vec::<String>::new());

    let line = line!() + 1;
    let _ = mark.clone().destroy();
    let seen = log.take();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].contains(&format!("unawaited_write.rs:{line}:")),
        "{seen:?}"
    );
    assert!(seen[0].contains("add `.await`"), "{seen:?}");

    // Named once, also with a database, and for every kind of write.
    let _ = mark.clone().destroy().on(&db);
    let _ = mark.change().set(UnawaitedMark::n, 2).update();
    let _ = UnawaitedMark::new().set(UnawaitedMark::n, 1).create();
    let _ = UnawaitedMark::query().all_rows().delete_all();
    let _ = Graph::create(UnawaitedMark::new().set(UnawaitedMark::n, 1)).save();
    let seen = log.take();
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert!(
        seen.iter().all(|s| s.contains("unawaited_write.rs:")),
        "{seen:?}"
    );
    assert_eq!(UnawaitedMark::query().count().on(&db).await.unwrap(), 1);

    // A read that is not awaited loses nothing, and an awaited or joined write ran.
    let _ = UnawaitedMark::query().count();
    let (one, two) = tokio::join!(
        UnawaitedMark::new()
            .set(UnawaitedMark::n, 2)
            .create()
            .on(&db),
        UnawaitedMark::new()
            .set(UnawaitedMark::n, 3)
            .create()
            .on(&db)
    );
    one.unwrap();
    two.unwrap();
    db.transaction(async |tx| UnawaitedMark::query().all_rows().delete_all().on(tx).await)
        .await
        .unwrap();
    assert_eq!(log.take(), Vec::<String>::new());
}
