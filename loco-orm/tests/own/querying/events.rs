//! What a subscriber of statements gets.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use super::*;
use loco_orm::{raw, Value};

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

#[model(table_name = "people")]
#[has_many(seats: Seat)]
#[has_many(halls: Hall, through = seats, source = hall)]
#[has_many(far_halls: Hall, through = seats, source = hall, disable_joins)]
pub struct Person {
    pub id: Id<Person>,
}

#[model(table_name = "seats")]
#[belongs_to(person: Person)]
#[belongs_to(hall: Hall)]
pub struct Seat {
    pub id: Id<Seat>,
    pub person_id: Id<Person>,
    pub hall_id: Id<Hall>,
}

#[model(table_name = "halls")]
pub struct Hall {
    pub id: Id<Hall>,
}

/// Rails names the read of an association after the model it reads (`Seat Load`), as any other.
#[tokio::test]
async fn a_read_of_an_association_is_named_after_its_target() {
    for options in targets("own_qe_named").await {
        let db = &Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE people (id bigint PRIMARY KEY)",
            "CREATE TABLE halls (id bigint PRIMARY KEY)",
            "CREATE TABLE seats (id bigint PRIMARY KEY, person_id bigint NOT NULL, hall_id bigint NOT NULL)",
            "INSERT INTO people VALUES (1)",
            "INSERT INTO halls VALUES (1), (2)",
            "INSERT INTO seats VALUES (1, 1, 1), (2, 1, 2)",
        ] {
            run(db, sql).await;
        }
        let person = Person::find(1).on(db).await.unwrap();
        let names = Arc::new(Mutex::new(Vec::new()));
        let to = names.clone();
        db.on_statement(move |event| to.lock().unwrap().push((event.name(), event.is_async())));
        let heard = || std::mem::take(&mut *names.lock().unwrap());
        let load = |model: &str| (Some(format!("{model} Load")), false);

        person.related(Person::seats).all().on(db).await.unwrap();
        assert_eq!(heard(), [load("Seat")]);
        person.related(Person::halls).all().on(db).await.unwrap();
        assert_eq!(heard(), [load("Hall")]);
        person.related(Person::halls).count().on(db).await.unwrap();
        assert_eq!(heard(), [(Some("Hall Count".to_owned()), false)]);
        let found = person.related(Person::far_halls).all().on(db).await;
        assert_eq!(found.unwrap().len(), 2);
        assert_eq!(heard().last(), Some(&load("Hall")));

        let preloads = Person::query().preload(Person::seats);
        preloads.all().on(db).await.unwrap();
        assert_eq!(heard(), [load("Person"), load("Seat")]);
        let preloads = Person::query().preload(Person::halls);
        preloads.all().on(db).await.unwrap();
        assert_eq!(heard(), [load("Person"), load("Seat"), load("Hall")]);
        let preloads = Person::query().preload(Person::far_halls);
        preloads.all().on(db).await.unwrap();
        assert_eq!(heard().last(), Some(&load("Hall")));

        let mut later = person
            .related(Person::seats)
            .load_async()
            .on(db)
            .await
            .unwrap();
        later.get().await.unwrap();
        let (name, _) = heard().pop().unwrap();
        assert_eq!(name.as_deref(), Some("Seat Load"));
    }
}

/// Rails `StatementInvalid#binds`: there for the program, and in nothing that is printed.
#[tokio::test]
async fn a_database_error_keeps_the_values_sent() {
    for db in &shops("own_qe_binds").await {
        run(db, "ALTER TABLE items RENAME COLUMN name TO title").await;
        let secret = "s3cret".to_owned();
        let read = Item::filter(Item::name.eq(secret.clone()))
            .limit(7)
            .all()
            .on(db)
            .await
            .unwrap_err();
        let write = Item::filter(Item::name.ne("x"))
            .change()
            .set(Item::name, secret.clone())
            .update_all()
            .on(db)
            .await
            .unwrap_err();
        for error in [&read, &write] {
            let statement = error.statement().unwrap();
            assert!(statement.contains("name"), "{statement}");
            assert!(
                error
                    .binds()
                    .unwrap()
                    .contains(&Value::Text(secret.clone())),
                "{statement}"
            );
            assert!(!format!("{error} {error:?} {error:#?}").contains("s3cret"));
        }
        let sent = read.binds().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].as_i64(), Some(7));
        assert!(raw::execute("SELECT nothing")
            .run()
            .on(db)
            .await
            .unwrap_err()
            .binds()
            .is_none_or(<[Value]>::is_empty));
        let many = Item::filter(Item::name.in_list(vec![secret; 200])).all();
        let many = many.on(db).await.unwrap_err();
        assert_eq!(many.binds().is_some(), db.dialect() == Dialect::Postgres);
        assert!(Shop::find(99).on(db).await.unwrap_err().binds().is_none());
    }
}
