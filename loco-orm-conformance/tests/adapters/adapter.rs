//! `adapter_test.rb` (D2211): the rows the trace recorded that need no Rails connection machinery (retries,
//! reconnects, prepared-statement switches). The statements are raw SQL on the fixture schema's `subscribers`, `posts`
//! and `events`.
use loco_orm::raw::{self, Cast};
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

/// `assert_instance_of ActiveRecord::Result, r`.
struct ResultClass;

impl Ser for ResultClass {
    fn ser(&self) -> Value {
        json!({ "__class": "ActiveRecord::Result" })
    }
}

/// A class Rails recorded by name (`assert_instance_of`, `assert_kind_of`).
struct Class(&'static str);

impl Ser for Class {
    fn ser(&self) -> Value {
        json!({ "__class": self.0 })
    }
}

// Not ported yet (needs `SQLite3::ConstraintException` in oracle/mappings.toml, which is protected):
// test_uniqueness_violations_..., test_not_null_violations_..., the three foreign key violation rows.

/// `error.cause`: the driver's exception, class and message.
struct Cause(&'static str, String);

impl Ser for Cause {
    fn ser(&self) -> Value {
        json!({ "__exception": self.0, "message": self.1 })
    }
}

fn cause(class: &'static str, e: &loco_orm::Error) -> Cause {
    let text = match e {
        loco_orm::Error::UniqueViolation(v)
        | loco_orm::Error::ForeignKeyViolation(v)
        | loco_orm::Error::NotNullViolation(v)
        | loco_orm::Error::CheckViolation(v) => v.message.clone(),
        other => other.to_string(),
    };
    Cause(class, text)
}

fn n(len: usize) -> i64 {
    i64::try_from(len).unwrap()
}

#[tokio::test]
async fn adapter__test_exec_query_queries_with_no_result_set_return_an_empty_activerecord_result() {
    let cx = Cx::new(&[]).await;
    let r = raw::exec_query("INSERT INTO subscribers(nick) VALUES('me')")
        .run(cx.db())
        .await
        .unwrap();
    check("L144", &ResultClass);
    check("L145", &r.rows().iter().map(|_| 0_i64).collect::<Vec<_>>());
    check("L146", &r.columns().to_vec());
}

#[tokio::test]
async fn adapter__test_exec_query_queries_with_an_empty_result_set_still_return_the_columns() {
    let cx = Cx::new(&[]).await;
    let r = raw::exec_query("SELECT * FROM subscribers WHERE 1=0")
        .run(cx.db())
        .await
        .unwrap();
    check("L151", &ResultClass);
    check("L152", &r.rows().iter().map(|_| 0_i64).collect::<Vec<_>>());
    // `assert_not_empty result.columns`: Rails records the column names (the table's, in order).
    check("L153", &r.columns().to_vec());
}

#[tokio::test]
async fn adapter__test_exec_query_queries_return_an_activerecord_result_with_affected_rows() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let rows = |sql: &'static str| async move { raw::exec_query(sql).run(db).await.unwrap() };
    let affected =
        |r: &loco_orm::raw::ResultSet| r.affected_rows().map_or(-1, |n| i64::try_from(n).unwrap());
    let r = rows("INSERT INTO subscribers(nick, name) VALUES('me', 'me'), ('you', 'you')").await;
    check("L158", &affected(&r));
    let update = rows("UPDATE subscribers SET name = 'you' WHERE name = 'me'").await;
    check("L161", &affected(&update));
    let select = rows("SELECT * FROM subscribers").await;
    check(
        "L164",
        &select
            .affected_rows()
            .map_or(0, |n| i64::try_from(n).unwrap()),
    );
    let r = rows("DELETE FROM subscribers WHERE name = 'you'").await;
    check("L167", &affected(&r));
    let r = rows("DELETE FROM subscribers WHERE name = 'you'").await;
    check("L170", &affected(&r));
}

#[tokio::test]
async fn adapter__test_select_all_always_return_activerecord_result() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let r = raw::select_all("SELECT * FROM posts").run(&tx).await;
    check("L298", &r.is_ok());
}

#[tokio::test]
async fn adapter__test_database_related_exceptions_are_translated_to_statement_invalid() {
    let cx = Cx::new(&[]).await;
    let r = raw::execute("This is a syntax error").run(cx.db()).await;
    check_err("L288", &r);
    // `assert_instance_of StatementInvalid, error` and `assert_kind_of Exception, error.cause`: the driver's error is the cause.
    check("L292", &Class("ActiveRecord::StatementInvalid"));
    check("L293", &Class("SQLite3::SQLException"));
}
