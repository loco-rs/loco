//! `adapter_test.rb` (D2211): the rows the trace recorded that need no Rails connection machinery (retries,
//! reconnects, prepared-statement switches). The statements are raw SQL on the fixture schema's `subscribers`, `posts`
//! and `events`.
use super::adapter_connection::{connected, reconnected};
use loco_orm::raw::{self, Cast};
use loco_orm_conformance::oracle::{check_completes, check_err, check_held, rails_skipped};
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

/// `error.cause`: the driver's exception, class and message.
struct Cause(String, String);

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
    // The oracle maps the recorded driver class to the variants loco-orm raises for it (`mappings.toml`).
    let _ = class;
    Cause(e.label().to_string(), text)
}

fn n(len: usize) -> i64 {
    i64::try_from(len).unwrap()
}

#[tokio::test]
async fn adapter__test_exec_query_queries_with_no_result_set_return_an_empty_activerecord_result() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let r = raw::exec_query("INSERT INTO subscribers(nick) VALUES('me')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L144", &ResultClass);
    check("L145", &r.rows().iter().map(|_| 0_i64).collect::<Vec<_>>());
    check("L146", &r.columns().to_vec());
}

#[tokio::test]
async fn adapter__test_exec_query_queries_with_an_empty_result_set_still_return_the_columns() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let r = raw::exec_query("SELECT * FROM subscribers WHERE 1=0")
        .run()
        .on(&tx)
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
    let tx = cx.tx().await;
    let db = &tx;
    let rows = |sql: &'static str| async move { raw::exec_query(sql).run().on(db).await.unwrap() };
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
    let r = raw::select_all("SELECT * FROM posts").run().on(&tx).await;
    check("L298", &r.is_ok());
}

#[tokio::test]
async fn adapter__test_database_related_exceptions_are_translated_to_statement_invalid() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let r = raw::execute("This is a syntax error").run().on(&tx).await;
    check_err("L288", &r);
    // `assert_instance_of StatementInvalid, error` and `assert_kind_of Exception, error.cause`: the driver's error is the cause.
    // No narrower variant than the general database error, and the driver's own code says which failure it was
    // (`42601` is PostgreSQL's `syntax_error`, `1` SQLite's `SQLITE_ERROR`).
    let (class, driver) = match r.unwrap_err() {
        loco_orm::Error::Database(e) => (
            "ActiveRecord::StatementInvalid",
            match (e.dialect, e.code.as_deref()) {
                (loco_orm::Dialect::Postgres, Some("42601")) => "PG::SyntaxError",
                (loco_orm::Dialect::Sqlite, Some("1")) => "SQLite3::SQLException",
                _ => "another code",
            },
        ),
        _ => ("another variant", "another variant"),
    };
    check("L292", &Class(class));
    check("L293", &Class(driver));
}

use loco_orm_conformance::models::Book;

/// `Book.create(name: "my \x00 book")`, reloaded, updated and reloaded.
#[tokio::test]
async fn adapter__test_update_prepared_statement() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b = Book::new()
        .set(Book::name, "my \0 book")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let b = Book::find(b.id).on(&tx).await.unwrap();
    check("L35", &b.name);
    let b = b
        .change()
        .set(Book::name, "my other \0 book")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let b = Book::find(b.id).on(&tx).await.unwrap();
    check("L38", &b.name);
}

/// `Book.create(id: 0)`, `Book.find(0).id`, `Book.destroy(0)`.
#[tokio::test]
async fn adapter__test_create_record_with_pk_as_zero() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Book::new()
        .set(Book::id, loco_orm::Id::new(0))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Book::find(loco_orm::Id::new(0)).on(&tx).await.unwrap();
    check("L44", &i64::from(*found.id.get()));
    // `assert_nothing_raised { Book.destroy(0) }` records the destroyed record.
    let destroyed = found.clone().destroy().on(&tx).await;
    destroyed.unwrap();
    check("L45", &found);
}

/// `table_alias_for` with a 10 character alias length.
#[tokio::test]
async fn adapter__test_table_alias() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check(
        "L230",
        &loco_orm::raw::quoting::table_alias_for("posts", 10),
    );
    check(
        "L231",
        &loco_orm::raw::quoting::table_alias_for("posts_comments", 10),
    );
    check(
        "L232",
        &loco_orm::raw::quoting::table_alias_for("dbo.posts", 10),
    );
}

use loco_orm_conformance::ar::ij;
use loco_orm_conformance::models::Post;

/// `select_one` / `select_all` / `select_value` / `select_values` of a relation, each its own statement. The raw calls take
/// text, so the first two get the relation's text; the last two are the relation's own `first` and `all`.
async fn select_methods<S>(
    tx: &impl loco_orm::Executor,
    query: loco_orm::Select<S, String>,
    keys: [&str; 4],
) {
    let sql = query.to_sql_inline(tx.dialect()).unwrap();
    let text = |cell: &Cast| match cell {
        Cast::Text(text) => json!(text),
        other => panic!("not a text: {other:?}"),
    };
    let one = raw::select_all(&sql).run().on(tx).await.unwrap();
    let one = one.first().unwrap();
    let row: serde_json::Map<_, _> = one
        .cells()
        .iter()
        .map(|(column, cell)| (column.clone(), text(cell)))
        .collect();
    check(keys[0], &Value::Object(row));
    let all = raw::select_all(&sql).run().on(tx).await.unwrap();
    check(keys[1], &(all.columns() == ["title"] && all.len() == 1));
    check(keys[2], &query.clone().first().on(tx).await.unwrap());
    check(keys[3], &query.all().on(tx).await.unwrap());
}

#[tokio::test]
async fn adapter__test_select_methods_passing_a_relation() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    Post::new()
        .set(Post::title, "foo")
        .set(Post::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    select_methods(
        &tx,
        Post::filter(Post::title.eq("foo")).select(Post::title),
        ["L356", "L357", "L358", "L359"],
    )
    .await;
}

#[tokio::test]
async fn adapter__test_select_methods_passing_a_association_relation() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let author = ij::Author::new()
        .set(ij::Author::name, "john")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ij::Post::new()
        .set(ij::Post::author_id, author.id)
        .set(ij::Post::title, "foo")
        .set(ij::Post::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    select_methods(
        &tx,
        author
            .related(ij::Author::posts)
            .filter(ij::Post::title.eq("foo"))
            .select(ij::Post::title),
        ["L347", "L348", "L349", "L350"],
    )
    .await;
}

const CONSTRAINT: &str = "SQLite3::ConstraintException";

#[tokio::test]
async fn adapter__test_uniqueness_violations_are_translated_to_specific_exception() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO subscribers(nick) VALUES('me')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let r = raw::execute("INSERT INTO subscribers(nick) VALUES('me')")
        .run()
        .on(&tx)
        .await;
    check_err("L242", &r);
    check("L246", &cause(CONSTRAINT, r.as_ref().unwrap_err()));
}

#[tokio::test]
async fn adapter__test_not_null_violations_are_translated_to_specific_exception() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Post.create`: no title, and the column is NOT NULL.
    let r = PostWithoutRules::new().create().on(&tx).await;
    check_err("L250", &r);
    check("L254", &cause(CONSTRAINT, r.as_ref().unwrap_err()));
}

#[tokio::test]
async fn adapter__test_foreign_key_violations_are_translated_to_specific_exception_with_validate_false(
) {
    let cx = Cx::new(&["fk_test_has_pk"]).await;
    let tx = cx.tx().await;
    use loco_orm_conformance::models::FkTestHasFk;
    let r = FkTestHasFk::new()
        .set(FkTestHasFk::fk_id, 1_231_231_231)
        .skip_validation()
        .create()
        .on(&tx)
        .await;
    check_err("L394", &r);
    check("L400", &cause(CONSTRAINT, r.as_ref().unwrap_err()));
}

#[tokio::test]
async fn adapter__test_foreign_key_violations_on_insert_are_translated_to_specific_exception() {
    let cx = Cx::new(&["fk_test_has_pk"]).await;
    let tx = cx.tx().await;
    let r = raw::execute("INSERT INTO fk_test_has_fk (fk_id) VALUES (0)")
        .run()
        .on(&tx)
        .await;
    check_err("L404", &r);
    check("L408", &cause(CONSTRAINT, r.as_ref().unwrap_err()));
}

#[tokio::test]
async fn adapter__test_foreign_key_violations_on_delete_are_translated_to_specific_exception() {
    let cx = Cx::new(&["fk_test_has_pk"]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO fk_test_has_fk (fk_id) VALUES (1)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let r = raw::execute("DELETE FROM fk_test_has_pk WHERE pk_id = 1")
        .run()
        .on(&tx)
        .await;
    check_err("L414", &r);
    check("L418", &cause(CONSTRAINT, r.as_ref().unwrap_err()));
}

/// The two `select_all_insert_update_delete` rows: insert, update, select, delete, select with one bound id.
async fn insert_update_select_delete(db: &impl loco_orm::Primary, keys: [&str; 5]) {
    let p = |sql: &str| loco_orm::raw::portable_sql(sql, db.dialect());
    let id = raw::insert(&p("INSERT INTO events(id) VALUES (?)"))
        .bind(1_i64)
        .returning("id")
        .run()
        .on(db)
        .await
        .unwrap();
    check(keys[0], &id.unwrap());
    let updated = raw::execute(&p("UPDATE events SET title = 'foo' WHERE id = ?"))
        .bind(1_i64)
        .run()
        .on(db)
        .await
        .unwrap();
    check(keys[1], &i64::try_from(updated).unwrap());
    let result = raw::select_all(&p("SELECT * FROM events WHERE id = ?"))
        .bind(1_i64)
        .run()
        .on(db)
        .await
        .unwrap();
    let first = result.first().map(|r| {
        let int = |c: Option<&Cast>| match c {
            Some(Cast::Int(n)) => json!(n),
            Some(Cast::Text(t)) => json!(t),
            _ => Value::Null,
        };
        json!({ "id": int(r.get("id")), "title": int(r.get("title")) })
    });
    check(keys[2], &first.unwrap());
    let deleted = raw::execute(&p("DELETE FROM events WHERE id = ?"))
        .bind(1_i64)
        .run()
        .on(db)
        .await
        .unwrap();
    check(keys[3], &i64::try_from(deleted).unwrap());
    let result = raw::select_all(&p("SELECT * FROM events WHERE id = ?"))
        .bind(1_i64)
        .run()
        .on(db)
        .await
        .unwrap();
    check(keys[4], &result.first().map(|_| 1_i64));
}

#[tokio::test]
async fn adapter__test_select_all_insert_update_delete_with_casted_binds() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    insert_update_select_delete(&tx, ["L307", "L310", "L313", "L316", "L319"]).await;
}

#[tokio::test]
async fn adapter__test_select_all_insert_update_delete_with_binds() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    insert_update_select_delete(&tx, ["L327", "L330", "L333", "L336", "L339"]).await;
}

#[tokio::test]
async fn adapter__test_value_limit_violations_are_translated_to_specific_exception() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    use loco_orm_conformance::models::Event;
    let r = Event::new()
        .set(Event::title, "abcdefgh")
        .create()
        .on(&tx)
        .await;
    check_err("L259", &r);
    check(
        "L263",
        &cause("PG::StringDataRightTruncation", r.as_ref().unwrap_err()),
    );
}

#[tokio::test]
async fn adapter__test_numeric_value_out_of_ranges_are_translated_to_specific_exception() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let r = raw::execute("INSERT INTO books(author_id) VALUES (9223372036854775808)")
        .run()
        .on(&tx)
        .await;
    check_err("L267", &r);
    check(
        "L271",
        &cause("PG::NumericValueOutOfRange", r.as_ref().unwrap_err()),
    );
}

/// The `allow_retry` of every non-`SCHEMA` statement `f` sent (Rails `capture_notifications("sql.active_record")`).
async fn retry_flags(db: &loco_orm::Db, f: impl std::future::Future<Output = ()>) -> Vec<bool> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |e| {
        if e.name().as_deref() != Some("SCHEMA") {
            log.lock().unwrap().push(e.allow_retry());
        }
    });
    f.await;

    seen.lock().unwrap().clone()
}

/// A SQL function that is not an aggregate (`ABS`) is not retryable.
#[tokio::test]
async fn adapter__test_queries_containing_sql_functions_do_not_allow_retries() {
    let cx = Cx::new(&["posts"]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let db = cx.db();
    let flags = Box::pin(retry_flags(db, async {
        Post::filter(loco_orm::sql::abs(Post::tags_count).eq(2))
            .first()
            .on(db)
            .await
            .unwrap();
    }))
    .await;
    check("L805", &n(flags.len()));
    check("L808", &flags.iter().any(|f| *f));
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

use loco_orm::Retry;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const fn lost() -> loco_orm::Error {
    loco_orm::Error::ConnectionLost {
        phase: loco_orm::error::Phase::BeforeSend,
    }
}

/// Raises `ConnectionFailed` on the first attempt (after sleeping `pause`), succeeds after.
async fn flaky(db: &loco_orm::Db, retry: Option<Retry>, pause: Duration) -> loco_orm::Result<()> {
    let attempts = AtomicU32::new(0);
    db.with_raw_connection(retry, || async {
        if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
            tokio::time::sleep(pause).await;
            return Err(lost());
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn adapter__test_can_reconnect_and_retry_queries_under_limit_when_retry_deadline_is_set() {
    let cx = Cx::new(&[]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let r = flaky(
        cx.db(),
        Some(Retry::times(1).deadline(Duration::from_millis(100))),
        Duration::ZERO,
    )
    .await;
    check_completes(r.is_ok());
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

#[tokio::test]
async fn adapter__test_does_not_reconnect_and_retry_queries_when_retries_are_disabled() {
    let cx = Cx::new(&[]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let r = flaky(cx.db(), None, Duration::ZERO).await;
    check_err("L875", &r);
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

#[tokio::test]
async fn adapter__test_does_not_reconnect_and_retry_queries_that_exceed_retry_deadline() {
    let cx = Cx::new(&[]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let r = flaky(
        cx.db(),
        Some(Retry::times(1).deadline(Duration::from_millis(100))),
        Duration::from_millis(200),
    )
    .await;
    check_err("L887", &r);
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

#[tokio::test]
async fn adapter__test_advisory_locks_enabled() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check("L1009", &cx.db().advisory_locks_enabled());
    let url = std::env::var("ORM_PG_URL").unwrap();
    let off = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(url.clone()).advisory_locks(false),
    )
    .await
    .unwrap();
    check("L1016", &off.advisory_locks_enabled());
    let on = loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(url).advisory_locks(true))
        .await
        .unwrap();
    check("L1022", &on.advisory_locks_enabled());
}

/// Rails' `Post`: nothing in the model requires a title, so its absence reaches the database.
#[loco_orm::model(table_name = "posts")]
pub struct PostWithoutRules {
    pub id: loco_orm::Id<PostWithoutRules>,
    pub title: Option<String>,
    pub body: Option<String>,
}

#[loco_orm::model(table_name = "authors")]
#[has_many(books: AuthorBook, foreign_key = author_id)]
pub struct AuthorWithBooks {
    pub id: loco_orm::Id<AuthorWithBooks>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
loco_orm_conformance::ser_model!(AuthorWithBooks);

#[loco_orm::model(table_name = "books")]
pub struct AuthorBook {
    pub id: loco_orm::Id<AuthorBook, i32>,
    pub author_id: Option<loco_orm::Id<AuthorWithBooks>>,
    pub name: Option<String>,
}

/// Rails' `capture_notifications("sql.active_record")` minus `SCHEMA`: the nine reads of an idempotent session.
#[tokio::test]
async fn adapter__test_idempotent_select_queries_allow_retries() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let hooked = cx.db().clone();
    let tx = cx.tx().await;
    let db = &tx;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    hooked.on_statement(move |e| {
        if e.name().as_deref() != Some("SCHEMA") {
            log.lock().unwrap().push(e.allow_retry());
        }
    });
    let a = AuthorWithBooks::query().first().on(db).await.unwrap();
    check("L741", &a.clone().unwrap());
    let p = Post::filter(Post::id.in_list([loco_orm::Id::new(1), loco_orm::Id::new(2)]))
        .first()
        .on(db)
        .await
        .unwrap();
    check("L742", &p.unwrap());
    let p = Post::filter(raw::condition("id IN (1,2)").retryable())
        .first()
        .on(db)
        .await
        .unwrap();
    check("L743", &p.unwrap());
    let p = Post::find(loco_orm::Id::new(1)).on(db).await.unwrap();
    check("L744", &p);
    let p = Post::filter(Post::title.eq("Welcome to the weblog"))
        .first()
        .on(db)
        .await
        .unwrap();
    check("L745", &p.unwrap());
    check("L746", &Post::query().exists().on(db).await.unwrap());
    a.unwrap()
        .related(AuthorWithBooks::books)
        .all()
        .on(db)
        .await
        .unwrap();
    AuthorWithBooks::query()
        .joins(AuthorWithBooks::books)
        .group(loco_orm::sql::unqualified_column::<String>("status"))
        .select(loco_orm::sql::unqualified_column::<String>("status"))
        .all()
        .on(db)
        .await
        .unwrap();
    loco_orm_conformance::models::Author::query()
        .group(loco_orm_conformance::models::Author::name)
        .select((
            loco_orm_conformance::models::Author::name,
            loco_orm::sql::count(),
        ))
        .all()
        .on(db)
        .await
        .unwrap();
    let flags = seen.lock().unwrap().clone();
    check("L752", &n(flags.len()));
    for f in flags {
        check("L755", &f);
    }
    drop(tx);
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

/// The same nine idempotent statements under `enable_query_cache!`: every miss is retryable.
#[tokio::test]
async fn adapter__test_query_cacheable_idempotent_select_queries_allow_retries() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let hooked = cx.db().clone();
    let tx = cx.tx().await;
    let cached = loco_orm::Cached::new(&tx);
    let db = &cached;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    hooked.on_statement(move |e| {
        if e.name().as_deref() != Some("SCHEMA") {
            log.lock().unwrap().push(e.allow_retry());
        }
    });
    let a = AuthorWithBooks::query().first().on(db).await.unwrap();
    check("L763", &a.clone().unwrap());
    let p = Post::filter(Post::id.in_list([loco_orm::Id::new(1), loco_orm::Id::new(2)]))
        .first()
        .on(db)
        .await
        .unwrap();
    check("L764", &p.unwrap());
    let p = Post::filter(raw::condition("id IN (1,2)").retryable())
        .first()
        .on(db)
        .await
        .unwrap();
    check("L765", &p.unwrap());
    let p = Post::find(loco_orm::Id::new(1)).on(db).await.unwrap();
    check("L766", &p);
    let p = Post::filter(Post::title.eq("Welcome to the weblog"))
        .first()
        .on(db)
        .await
        .unwrap();
    check("L767", &p.unwrap());
    check("L768", &Post::query().exists().on(db).await.unwrap());
    a.unwrap()
        .related(AuthorWithBooks::books)
        .all()
        .on(db)
        .await
        .unwrap();
    AuthorWithBooks::query()
        .joins(AuthorWithBooks::books)
        .group(loco_orm::sql::unqualified_column::<String>("status"))
        .select(loco_orm::sql::unqualified_column::<String>("status"))
        .all()
        .on(db)
        .await
        .unwrap();
    loco_orm_conformance::models::Author::query()
        .group(loco_orm_conformance::models::Author::name)
        .select((
            loco_orm_conformance::models::Author::name,
            loco_orm::sql::count(),
        ))
        .all()
        .on(db)
        .await
        .unwrap();
    let flags = seen.lock().unwrap().clone();
    check("L774", &n(flags.len()));
    for f in flags {
        check("L777", &f);
    }
    drop(tx);
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

/// A raw SQL condition or select list is not retryable (`Post.where("1 = 1")`, `Post.select("title AS custom_title")`).
#[tokio::test]
async fn adapter__test_queries_containing_sql_fragments_do_not_allow_retries() {
    let cx = Cx::new(&["posts"]).await;
    connected(&cx.db().acquire().await.unwrap()).await;
    let hooked = cx.db().clone();
    let tx = cx.tx().await;
    let db = &tx;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    hooked.on_statement(move |e| {
        if e.name().as_deref() != Some("SCHEMA") {
            log.lock().unwrap().push(e.allow_retry());
        }
    });
    Post::filter(raw::condition("1 = 1"))
        .all()
        .on(db)
        .await
        .unwrap();
    Post::query()
        .select(loco_orm::sql::raw_expr::<String>("title AS custom_title"))
        .first()
        .on(db)
        .await
        .unwrap();
    loco_orm_conformance::models::Book::filter(
        raw::condition("updated_at < ?").bind(chrono::Utc::now()),
    )
    .first()
    .on(db)
    .await
    .unwrap();
    let flags = seen.lock().unwrap().clone();
    check("L790", &n(flags.len()));
    for f in flags {
        check("L793", &f);
    }
    drop(tx);
    reconnected(&cx.db().acquire().await.unwrap()).await;
}

/// Rails `remote_disconnect`: end the server backend of `conn` from another connection.
async fn remote_disconnect(db: &loco_orm::Db, conn: &loco_orm::Connection) {
    let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(conn)
        .await
        .unwrap()
        .0;
    raw::query::<(bool,)>("SELECT pg_terminate_backend($1)")
        .bind(pid)
        .one()
        .on(db)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn adapter__test_querying_after_a_failed_non_retryable_query_restores_and_succeeds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts", "authors", "author_addresses"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    Post::query().first().on(&conn).await.unwrap();
    remote_disconnect(db, &conn).await;
    let r = raw::execute("INSERT INTO posts(title, body) VALUES ('foo', 'bar')")
        .run()
        .on(&conn)
        .await;
    check_err("L731", &r);
    let post = Post::query().first().on(&conn).await.unwrap();
    check("L735", &post.unwrap());
    check("L736", &conn.is_active().await);
    reconnected(&conn).await;
}

/// `execute("SELECT 1", allow_retry: true)` after the server killed the connection: the statement runs on a new one.
#[tokio::test]
async fn adapter__test_execute_is_retryable() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    let initial = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(&conn)
        .await
        .unwrap()
        .0;
    remote_disconnect(db, &conn).await;
    let attempts = AtomicU32::new(0);
    db.with_raw_connection(Some(Retry::times(1)), || async {
        attempts.fetch_add(1, Ordering::SeqCst);
        raw::execute("SELECT 1").run().on(&conn).await
    })
    .await
    .unwrap();
    let retried = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(&conn)
        .await
        .unwrap()
        .0;
    // `assert_not_equal initial_connection_id, connection_id_from_server`: Rails records the new id; a process id is volatile.
    // The first attempt met the dead connection, the second ran.
    let twice = attempts.load(Ordering::SeqCst) == 2;
    check_held("L908", &["refute_equal"], twice && retried != initial);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_type_to_sql_returns_a_string_for_unmapped_types() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let sql = loco_orm::migrate::type_to_sql(
        &loco_orm::migrate::ColType::Raw("special_db_type".to_owned()),
        tx.dialect(),
    );
    check("L363", &sql.expect("type_to_sql"));
}

// A row that was `na(R13)` (unit XN, D3303): a `sql.active_record` subscriber that raises.
#[tokio::test]
async fn adapter__test_exceptions_from_notifications_are_not_translated() {
    let cx = Cx::new(&[]).await;
    let original = "This StandardError shouldn't get translated";
    cx.db()
        .on_statement_fallible(move |_| Err(Error::Configuration(original.to_owned())));
    let result = raw::execute("SELECT 1").run().on(cx.db()).await;
    check_err("L278", &result);
    check_err("L281", &result);
}
