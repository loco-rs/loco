//! What a subscriber of statements gets.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use super::*;

/// What a statement's event said: its SQL, binds, whether it named its line, its outcome.
type Said = (String, usize, bool, Option<String>);

#[tokio::test]
async fn the_details_are_there_for_a_subscriber_that_wants_them() {
    for db in shops("own_qe_details").await {
        let (wanted, said) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(Mutex::new(Vec::<Said>::new())),
        );
        let (wants, to) = (wanted.clone(), said.clone());
        db.on_statement_when(
            move || wants.load(Ordering::Relaxed),
            move |event| {
                assert_eq!(event.kind().is_none(), event.name().is_none());
                to.lock().unwrap().push((
                    event.sql().to_owned(),
                    event.binds().len(),
                    event.source().is_some(),
                    event.error().map(ToString::to_string),
                ));
            },
        );
        let read = || async {
            Shop::filter(Shop::name.eq("a"))
                .all()
                .on(&db)
                .await
                .unwrap();
            said.lock().unwrap().drain(..).next_back().unwrap()
        };

        let bare = read().await;
        assert!(bare.0.starts_with("SELECT") && bare.0.contains("shops"));
        assert_eq!((bare.1, bare.2, &bare.3), (0, false, &None));

        // A statement that fails says so, with its text.
        raw::execute("SELECT nothing FROM shops")
            .run()
            .on(&db)
            .await
            .unwrap_err();
        let failed = said.lock().unwrap().drain(..).next_back().unwrap();
        assert_eq!(failed.0, "SELECT nothing FROM shops");
        assert!(failed.3.unwrap().contains("nothing"));

        wanted.store(true, Ordering::Relaxed);
        let full = read().await;
        assert_eq!((&full.0, full.1, full.2), (&bare.0, 1, true));

        // Nor does it take them from another subscriber.
        wanted.store(false, Ordering::Relaxed);
        let binds = Arc::new(Mutex::new(Vec::new()));
        let to = binds.clone();
        db.on_statement(move |event| {
            to.lock()
                .unwrap()
                .push((event.binds().len(), event.source().is_some()));
        });
        read().await;
        assert_eq!(*binds.lock().unwrap(), [(1, true)]);
    }
}

#[tokio::test]
async fn a_transaction_is_told_to_a_subscriber_without_details() {
    for db in shops("own_qe_transaction").await {
        let said = Arc::new(Mutex::new(Vec::new()));
        let to = said.clone();
        db.on_statement_when(
            || false,
            move |event| {
                to.lock()
                    .unwrap()
                    .push((event.sql().to_owned(), event.is_transaction_control()));
            },
        );
        let tx = db.begin().await.unwrap();
        run_in(&tx).await;
        tx.commit().await.unwrap();
        let said = said.lock().unwrap();
        let control: Vec<_> = said.iter().map(|(_, control)| *control).collect();
        assert_eq!(control, [true, false, true], "{said:?}");
        assert_eq!(said.last().unwrap().0, "COMMIT");
    }
}

async fn run_in(tx: &Transaction<'_>) {
    raw::execute("UPDATE shops SET rank = rank")
        .run()
        .on(tx)
        .await
        .unwrap();
}

/// Takes every span and event, and keeps none.
struct Everything;

impl tracing::Subscriber for Everything {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, _: &tracing::Event<'_>) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn a_tracing_subscriber_does_not_ask_for_the_details() {
    for db in shops("own_qe_traced").await {
        let said = Arc::new(Mutex::new(Vec::new()));
        let to = said.clone();
        db.on_statement_when(
            || false,
            move |event| {
                to.lock()
                    .unwrap()
                    .push((event.binds().len(), event.source().is_some()));
            },
        );
        let _guard = tracing::subscriber::set_default(Everything);
        Shop::filter(Shop::name.eq("a"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(*said.lock().unwrap(), [(0, false)]);
    }
}
