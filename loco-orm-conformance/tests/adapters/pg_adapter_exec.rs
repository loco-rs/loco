//! `adapters/postgresql/postgresql_adapter_test.rb`: `exec_query` and `exec_insert` rows
//! (unit XN, D3300). `exec_query` is `raw::select_all`; `exec_insert` of the adapter built with
//! `insert_returning: false` is `raw::insert(..).read_back(table, pk)`, which reads the id from
//! the connection's sequence after the insert. `columns_for_distinct` (9 rows) and
//! `test_reports_when_behavior_report` are Rails-internal helpers with no counterpart.
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_held, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

async fn with_example_table(cx: &Cx) {
    raw::execute(
        "CREATE TABLE ex (id serial primary key, number integer, data character varying(255))",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_exec_no_binds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    with_example_table(&cx).await;
    let result = raw::select_all("SELECT id, data FROM ex")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L356", &result.len());
    check("L357", &result.columns().len());
    check("L358", &result.columns().to_vec());
    raw::execute("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let result = raw::select_all("SELECT id, data FROM ex")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L363", &result.len());
    check("L364", &result.columns().len());
    check("L366", &result.rows().to_vec());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_exec_with_binds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    with_example_table(&cx).await;
    raw::execute("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let result = raw::select_all("SELECT id, data FROM ex WHERE id = $1")
        .bind(1_i64)
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L378", &result.len());
    check("L379", &result.columns().len());
    check("L381", &result.rows().to_vec());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_exec_typecasts_bind_vals() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    with_example_table(&cx).await;
    raw::execute("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    // `QueryAttribute.new("id", "1-fuu", Type::Integer.new)` casts the string before it is bound.
    let id = loco_orm::types::cast::integer("1-fuu").unwrap();
    let result = raw::select_all("SELECT id, data FROM ex WHERE id = $1")
        .bind(id)
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L393", &result.len());
    check("L394", &result.columns().len());
    check("L396", &result.rows().to_vec());
}

// `read_back` takes the table and its key, no sequence, so the row that names one is the same call as the row that does not.
macro_rules! insert_row {
    ($name:ident, $line:literal, $sql:literal) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            let cx = Cx::isolated(&[]).await;
            // `postgresql_partitioned_table_parent` and its trigger come with the test schema.
            let id = raw::insert($sql)
                .read_back("postgresql_partitioned_table_parent", "id")
                .run()
                .on(cx.db())
                .await
                .unwrap();
            // `select max(id)`, which the trace masks.
            let expect: (i64,) =
                raw::query("select max(id)::bigint from postgresql_partitioned_table_parent")
                    .one()
                    .on(cx.db())
                    .await
                    .unwrap();
            check_held($line, &["assert_equal"], id == Some(expect.0));
        }
    };
}

insert_row!(
    adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled,
    "L215",
    "insert into postgresql_partitioned_table_parent (number) VALUES (1)"
);
insert_row!(
    adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled_and_no_sequence_name_given,
    "L223",
    "insert into postgresql_partitioned_table_parent (number) VALUES (1)"
);
insert_row!(
    adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_with_returning_disabled_and_no_sequence_name_given,
    "L231",
    "insert into postgresql_partitioned_table_parent DEFAULT VALUES"
);
insert_row!(
    adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_quoted_schema_with_returning_disabled_and_no_sequence_name_given,
    "L239",
    "insert into \"public\".\"postgresql_partitioned_table_parent\" DEFAULT VALUES"
);

// Rows that were `na(R04)` (unit XN, D3302): `decode_dates`. A date column read through a typed
// row is a `NaiveDate` (decoding enabled); `select_all` reads it as the text the server sent
// (decoding disabled).

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_date_decoding_enabled() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (date,): (chrono::NaiveDate,) =
        raw::query::<(chrono::NaiveDate,)>("select '2024-01-01'::date")
            .one()
            .on(cx.db())
            .await
            .unwrap();
    check("L856", &date.to_string());
    let why = "the row is read as a `chrono::NaiveDate`, by its type";
    unchecked("L857", &["assert_equal"], why);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_date_decoding_disabled() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let result = raw::select_all("select '2024-01-01'::date")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let value = result.rows()[0][0].clone();
    let (text, class) = match value {
        raw::Cast::Text(text) => (text, "String"),
        other => panic!("not text: {other:?}"),
    };
    check("L866", &text);
    check("L867", &serde_json::json!({ "__class": class }));
}

// A row that was `na(R14)` (unit XN, D3304): clearing the statement cache of a connection that is
// no longer alive does not raise (Rails: `StatementPool#clear` over an inactive `PG::Connection`).
#[tokio::test]
async fn adapters__postgresql__statement_pool__test_dealloc_does_not_raise_on_inactive_connection()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let other = cx.second_pool().await;
    raw::query::<(i32,)>("SELECT 1::int4")
        .one()
        .on(cx.db())
        .await
        .unwrap();
    let cached = !cx.db().prepared_statements().is_empty();
    // The server ends every session of the first pool: its idle connection is inactive.
    let killed = raw::query::<(bool,)>(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
         WHERE datname = current_database() AND pid <> pg_backend_pid()",
    )
    .all()
    .on(&other)
    .await
    .unwrap();
    let cleared = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        cx.db().clear_statement_cache(),
    )
    .await
    .is_ok();
    loco_orm_conformance::oracle::check_holds(
        "L46",
        cached
            && !killed.is_empty()
            && killed.iter().all(|row| row.0)
            && cleared
            && cx.db().prepared_statements().is_empty(),
    );
}

// `pg_connection.stub(:get_last_result, -> { raise "random error" })`: a query that is interrupted before its result is
// read (here: its future is dropped after the first poll, as a timeout does) must not leave a prepared statement behind
// that the next run of the same query collides with (`PG::DuplicatePstatement`).
#[tokio::test]
async fn adapters__postgresql__statement_pool__test_prepared_statements_do_not_get_stuck_on_query_interruption(
) {
    use loco_orm_conformance::schema::d::Developer;
    use std::future::Future as _;
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["developers"]).await;
    // The query is polled once (its statement is sent) and dropped while still waiting for the result.
    let interrupted = || async {
        let mut query = Box::pin(
            Developer::filter(Developer::name.eq("David"))
                .order(Developer::id.desc())
                .first()
                .on(cx.db())
                .into_future(),
        );
        let mut pending = false;
        std::future::poll_fn(|task| {
            pending = query.as_mut().poll(task).is_pending();
            std::task::Poll::Ready(())
        })
        .await;
        pending
    };
    // While another connection holds the table locked, the statement is sent and waits on the server: the query is
    // interrupted after the send for certain, whatever the speed of the server (a race otherwise).
    let holder = cx.db().acquire().await.unwrap();
    let (first, second) = holder
        .transaction(async |tx| {
            loco_orm::raw::execute("LOCK TABLE developers IN ACCESS EXCLUSIVE MODE")
                .run()
                .on(tx)
                .await?;
            let first = interrupted().await;
            let second = interrupted().await;
            Ok((first, second))
        })
        .await
        .unwrap();
    loco_orm_conformance::oracle::check_held("L52", &["assert_raises"], first);
    // without the fix the next run raises `prepared statement already exists`
    let again = Developer::filter(Developer::name.eq("David"))
        .order(Developer::id.desc())
        .first()
        .on(cx.db())
        .await;
    loco_orm_conformance::oracle::check_held("L57", &["assert_raises"], second && again.is_ok());
}
