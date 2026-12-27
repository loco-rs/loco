//! Every kind of value of a hidden column, in the log's list of binds, in the text of a statement and in the
//! message of an error.
use std::sync::Arc;

use loco_orm::raw::{self, RawExecute};
use loco_orm::types::Numeric;

use super::support::{alone, Log};
use loco_orm::Error;

use super::*;

/// A kind of value: its type on PostgreSQL and how it is bound.
type Kind = (&'static str, fn(RawExecute) -> RawExecute);

fn noon(text: &str) -> NaiveDateTime {
    text.parse().unwrap()
}

/// The kinds both databases store.
const KINDS: [Kind; 20] = [
    ("text", |q| q.bind("s3cret 'x' \"y\" z")),
    ("text", |q| q.bind("s3")),
    ("text", |q| q.bind("\\x'; --")),
    ("smallint", |q| q.bind(7_i16)),
    ("integer", |q| q.bind(12_345_i32)),
    ("bigint", |q| q.bind(-1_234_567_i64)),
    ("real", |q| q.bind(1234.5_f32)),
    ("double precision", |q| q.bind(1.25e300_f64)),
    ("double precision", |q| q.bind(-0.000_012_5_f64)),
    ("bytea", |q| q.bind(b"s3cret".to_vec())),
    ("date", |q| q.bind(noon("2031-05-06T00:00:00").date())),
    ("timestamp", |q| q.bind(noon("2031-05-06T07:08:09.25"))),
    ("timestamptz", |q| {
        q.bind(noon("2031-05-06T07:08:09.25").and_utc())
    }),
    ("time", |q| q.bind(noon("2031-05-06T07:08:09.5").time())),
    ("numeric", |q| q.bind("1234.50".parse::<Decimal>().unwrap())),
    ("numeric", |q| {
        q.bind(Numeric::parse("123456789012345678901234567890.5").unwrap())
    }),
    ("jsonb", |q| {
        q.bind(serde_json::json!({"pin": "s3cret", "n": [12, 34567]}))
    }),
    ("jsonb", |q| q.bind(serde_json::json!("s3"))),
    ("uuid", |q| {
        q.bind(Uuid::from_u128(0x1234_5678_9abc_def0_1234_5678_9abc_def0))
    }),
    ("text", |q| q.bind_null::<String>()),
];

const ARRAYS: [Kind; 3] = [
    ("bigint[]", |q| q.bind(vec![7_i64, 345_678])),
    ("text[]", |q| {
        q.bind(vec!["s3".to_owned(), "a \"b".to_owned()])
    }),
    ("date[]", |q| {
        q.bind(vec![noon("2031-05-06T00:00:00").date()])
    }),
];

/// The text of a statement and its binds, as the log has them, for each kind on each database.
#[tokio::test]
async fn every_kind_of_value_of_a_hidden_column_is_hidden() {
    if !alone("OWN_MASKED", "1") {
        return;
    }
    loco_orm::exec::set_bind_mask(Some(Arc::new(|name| name == "token")));
    for prepared in [true, false] {
        for options in targets(&format!("own_qk_{prepared}")).await {
            let options = options.prepared_statements(prepared);
            let db = Db::connect_with(options).await.unwrap();
            let postgres = db.dialect() == Dialect::Postgres;
            let mark = if postgres { "$1" } else { "?" };
            let (texts, binds) = (Log::default(), Log::default());
            let (to_texts, to_binds) = (texts.clone(), binds.clone());
            db.on_statement(move |event| {
                to_texts.push(event.loggable_sql());
                to_binds.push(event.loggable_binds());
            });
            let arrays = ARRAYS.iter().filter(|_| postgres);
            for (nth, (ty, bind)) in KINDS.iter().chain(arrays).enumerate() {
                let what = format!("{:?}, prepared: {prepared}, {nth}: {ty}", db.dialect());
                let null = nth == KINDS.len() - 1;
                let column = if postgres {
                    format!("CAST(NULL AS {ty})")
                } else {
                    "NULL".to_owned()
                };
                let head = format!("SELECT 1 FROM (SELECT {column} AS token) AS t WHERE token = ");
                let query = bind(raw::execute(&format!("{head}{mark}")));
                query.run().on(&db).await.expect(&what);
                let (text, list) = (texts.all().pop().unwrap(), binds.all().pop().unwrap());
                // A list of dates has no literal form here, and stays a bind.
                if prepared || *ty == "date[]" {
                    let shown = if null { "nil" } else { "\"[FILTERED]\"" };
                    assert_eq!(list, format!("[[\"token\", {shown}]]"), "{what}");
                } else {
                    assert_eq!(list, "", "{what}");
                    let shown = text.strip_prefix(&head).expect(&what);
                    let shown = shown.split("::").next().unwrap().trim_start_matches('-');
                    let masked = ["'[FILTERED]'", "[FILTERED]", "X'[FILTERED]'"];
                    let ok = if null {
                        shown == "NULL"
                    } else {
                        masked.contains(&shown)
                    };
                    assert!(ok, "{what}: {text}");
                }

                // The database quotes the value it cannot read, in its own form of it.
                let other = if *ty == "uuid" { "bigint" } else { "uuid" };
                let (sql, message) = if postgres {
                    (
                        format!("SELECT CAST(CAST(CAST($1 AS {ty}) AS text) AS {other})"),
                        format!("invalid input syntax for type {other}: \"[FILTERED]\""),
                    )
                } else {
                    (
                        "SELECT json_extract('{}', ?)".to_owned(),
                        "bad JSON path: '[FILTERED]'".to_owned(),
                    )
                };
                let error = bind(raw::execute(&sql)).run().on(&db).await;
                if null {
                    error.expect(&what);
                    continue;
                }
                let Error::Database(error) = error.expect_err(&what) else {
                    panic!("{what}")
                };
                // The sign of a number in the text of the statement is no part of the literal.
                let told = error.message.replace("-[FILTERED]", "[FILTERED]");
                assert_eq!(told, message, "{what}");
            }
            db.close().await;
        }
    }
}

/// What is not the value of a hidden column stays in the message.
#[tokio::test]
async fn an_error_keeps_what_hides_nothing() {
    if !alone("OWN_MASKED_KEPT", "1") {
        return;
    }
    loco_orm::exec::set_bind_mask(Some(Arc::new(|name| name == "token")));
    for options in targets("own_qk_kept").await {
        let db = Db::connect_with(options).await.unwrap();
        let postgres = db.dialect() == Dialect::Postgres;
        let of = async |sql: &str, binds: &[&str]| {
            let query = binds.iter().fold(raw::execute(sql), |q, b| q.bind(*b));
            match query.run().on(&db).await.unwrap_err() {
                Error::Database(error) => error.message,
                other => panic!("{other:?}"),
            }
        };
        if postgres {
            let sql = "SELECT 1 FROM (SELECT '' AS name, '' AS token) t WHERE token <> $1 AND name <> $2 AND CAST(name = $2 AS text) = CAST(CAST($2 AS uuid) AS text)";
            assert_eq!(
                of(sql, &["s3cret", "Ann"]).await,
                "invalid input syntax for type uuid: \"Ann\""
            );
            let sql = "SELECT nowhere FROM (SELECT '' AS token) t WHERE token = $1";
            assert_eq!(
                of(sql, &["s3cret"]).await,
                "column \"nowhere\" does not exist"
            );
        } else {
            run(
                &db,
                "CREATE TABLE own_kept AS SELECT '' AS name, '{}' AS body",
            )
            .await;
            let message = of(
                "SELECT json_extract(body, name || ?) FROM own_kept",
                &["Ann"],
            )
            .await;
            assert_eq!(message, "bad JSON path: 'Ann'");
            let sql = "SELECT \"token\" FROM nowhere WHERE token = ?";
            assert_eq!(of(sql, &["s3cret"]).await, "no such table: nowhere");
        }
        db.close().await;
    }
}
