//! The columns named when PostgreSQL refuses a value.
use super::common::pg;
use super::*;
use loco_orm::Error;

#[model(table_name = "refused_values")]
pub struct Coded {
    pub id: Id<Coded>,
    pub code: String,
    pub name: String,
    pub note: String,
    pub low: i64,
    pub high: i64,
}

/// The server names none: when several can be meant, all of them are named, and no other.
#[tokio::test]
async fn every_column_that_can_be_meant_is_named() {
    let Some(db) = pg("own_refused_values").await else {
        return;
    };
    run(
        &db,
        "CREATE TABLE refused_values (id bigserial PRIMARY KEY, code varchar(5) NOT NULL, name varchar(5) NOT NULL, \
         note varchar(9) NOT NULL, low integer NOT NULL, high integer NOT NULL)",
    )
    .await;
    let write = async |code: &str, name: &str, first: i64, second: i64| {
        let new = Coded::new()
            .set(Coded::code, code)
            .set(Coded::name, name)
            .set(Coded::note, "123456")
            .set(Coded::low, first)
            .set(Coded::high, second);
        new.create().on(&db).await.map(drop).unwrap_err()
    };
    let both = write("secret-1", "secret-2", 1, 1).await;
    let said = both.to_string();
    assert!(
        matches!(both, Error::ValueTooLong { column: None, .. }),
        "{both:?}"
    );
    assert!(
        said.ends_with("character varying(5) (one of `code`, `name`)"),
        "{said}"
    );
    assert!(!said.contains("secret"), "{said}");

    let one = write("abc", "abcdef", 1, 1).await;
    assert!(
        matches!(&one, Error::ValueTooLong { column: Some(c), .. } if c == "name"),
        "{one:?}"
    );
    let far = i64::from(i32::MAX) + 1;
    let numbers = write("abc", "abc", far, far).await.to_string();
    assert!(numbers.contains("(one of `low`, `high`)"), "{numbers}");
}
