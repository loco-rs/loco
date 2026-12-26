//! `authenticate_by` needs a condition that names a record: Rails raises `ArgumentError` ("One or
//! more finder arguments are required") when it gets none.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{password, Cond, Error};

#[model(table_name = "xb_nobody_users")]
#[has_secure_password(cost = 4, reset_token = false)]
pub struct Person {
    pub id: Id<Person>,
    pub token: Option<String>,
}

/// `schema` is the test's own, so that two tests do not meet in one.
async fn databases(schema: &str, rows: bool) -> Vec<Db> {
    let dbs = crate::common::dbs(schema).await;
    for db in &dbs {
        let key = if db.dialect() == loco_orm::Dialect::Postgres {
            "bigserial primary key"
        } else {
            "integer primary key"
        };
        loco_orm::raw::execute(&format!(
            "create table xb_nobody_users (id {key}, token text, password_digest text not null)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
        if rows {
            for token in ["first", "second"] {
                Person::new()
                    .set(Person::token, token.to_owned())
                    .set(Person::password, "secret")
                    .create()
                    .on(db)
                    .await
                    .unwrap();
            }
        }
    }
    dbs
}

fn always() -> Cond<Person> {
    Cond::always()
}

fn never() -> Cond<Person> {
    Cond::never()
}

/// Every condition here is passed by every row, or reads none.
fn naming_nobody() -> Vec<(&'static str, Option<Cond<Person>>)> {
    let token = || Person::token.eq("second");
    let nobody = Vec::<String>::new;
    vec![
        ("None", None),
        ("always", Some(always())),
        ("all_of []", Some(Cond::all_of([]))),
        ("all_of always", Some(Cond::all_of([always(), always()]))),
        ("not never", Some(!never())),
        ("not any_of []", Some(!Cond::any_of([]))),
        ("not in []", Some(!Person::token.in_list(nobody()))),
        ("always or token", Some(always() | token())),
        (
            "token or not in []",
            Some(token() | !Person::token.in_list(nobody())),
        ),
        ("always and always", Some(always() & always())),
        ("not (never and token)", Some(!(never() & token()))),
    ]
}

fn refused<T: std::fmt::Debug>(what: &str, result: Result<T, Error>) {
    match result {
        Err(Error::Configuration(message)) => {
            assert_eq!(
                message, "One or more finder arguments are required",
                "{what}"
            );
        }
        other => panic!("{what}: expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_condition_that_names_nobody_is_refused() {
    // The answer does not depend on whether the table has a row.
    for rows in [true, false] {
        for db in databases("xb_nobody_refused", rows).await {
            for (what, condition) in naming_nobody() {
                for given in ["secret", "wrong", ""] {
                    let checked = || password(Person::password_digest, given);
                    refused(
                        what,
                        Person::query()
                            .authenticate_by(condition.clone(), checked())
                            .on(&db)
                            .await,
                    );
                    // The query's own condition does not stand in for the missing one.
                    refused(
                        what,
                        Person::filter(Person::token.eq("second"))
                            .authenticate_by(condition.clone(), checked())
                            .on(&db)
                            .await,
                    );
                    if let Some(condition) = condition.clone() {
                        refused(
                            what,
                            Person::authenticate_by(condition, given).on(&db).await,
                        );
                    }
                }
            }
            refused(
                "blank text",
                Person::query()
                    .authenticate_by(
                        loco_orm::raw::condition(" "),
                        password(Person::password_digest, "secret"),
                    )
                    .on(&db)
                    .await,
            );
        }
    }
}

#[tokio::test]
async fn a_condition_that_names_somebody_still_signs_in() {
    for db in databases("xb_nobody_signs_in", true).await {
        let sign_in = |condition: Cond<Person>| {
            Person::query()
                .authenticate_by(Some(condition), password(Person::password_digest, "secret"))
                .on(&db)
        };
        let token = || Person::token.eq("second");
        for condition in [
            token(),
            token() & always(),
            Cond::all_of([always(), token()]),
            token() | never(),
            !Person::token.eq("first"),
            !(Person::token.eq("first") | never()),
            Person::token.in_list(["second".to_owned()]),
        ] {
            let found = sign_in(condition).await.unwrap().expect("signed in");
            assert_eq!(found.token.as_deref(), Some("second"));
        }
        // No row passes these: nobody is found, and that is no error.
        for condition in [
            never(),
            Person::token.in_list(Vec::<String>::new()),
            token() & never(),
            Person::token.is_null(),
        ] {
            assert!(sign_in(condition).await.unwrap().is_none());
        }
    }
}

/// Everywhere else an absent condition is no condition, as Rails' `where(nil)` answers the relation
/// itself: `find_by(nil)` takes a row, `delete_by(nil)` and `destroy_by(nil)` take every row.
#[tokio::test]
async fn an_absent_condition_elsewhere_is_no_condition() {
    let none = || None::<Cond<Person>>;
    for db in databases("xb_nobody_elsewhere", true).await {
        let second = || Person::filter(Person::token.eq("second"));
        let found = second().find_by(none()).on(&db).await.unwrap().unwrap();
        assert_eq!(found.token.as_deref(), Some("second"));
        assert!(Person::find_by(none()).on(&db).await.unwrap().is_some());
        assert!(Person::filter(none()).exists().on(&db).await.unwrap());

        let new = || Person::new().set(Person::token, "third".to_owned());
        let (found, created) = Person::query()
            .find_or_create_by(none(), new())
            .on(&db)
            .await
            .unwrap();
        assert!(!created);
        assert_ne!(found.token.as_deref(), Some("third"));

        // The query's own conditions stay.
        assert_eq!(second().delete_by(none()).on(&db).await.unwrap(), 1);
        assert_eq!(Person::query().count().on(&db).await.unwrap(), 1);
        assert_eq!(Person::destroy_by(none()).on(&db).await.unwrap().len(), 1);
        assert_eq!(Person::query().count().on(&db).await.unwrap(), 0);
    }
}

/// A refusal must not tell whether the user exists: a known user with a wrong password takes as long as an
/// unknown one.
#[tokio::test]
async fn a_wrong_password_takes_as_long_as_an_unknown_user() {
    for db in databases("xb_nobody_time", true).await {
        let time = async |token: &str| {
            let started = std::time::Instant::now();
            let found = Person::query()
                .authenticate_by(
                    Person::token.eq(token),
                    password(Person::password_digest, "not it"),
                )
                .on(&db)
                .await
                .unwrap();
            assert!(found.is_none());
            started.elapsed().as_secs_f64()
        };
        time("second").await;
        let mut close = false;
        for _ in 0..4 {
            let (mut known, mut unknown) = (0.0, 0.0);
            // One of each in turn, so a change in machine speed reaches both sums.
            for _ in 0..100 {
                known += time("second").await;
                unknown += time("nobody").await;
            }
            close = (known - unknown).abs() < 0.2 * known.max(unknown);
            if close {
                break;
            }
        }
        assert!(close);
    }
}
