//! `adapters/postgresql/postgresql_adapter_test.rb`: `exec_query` and `exec_insert` rows
//! (unit XN, D3300). `exec_query` is `raw::select_all`; `exec_insert` of the adapter built with
//! `insert_returning: false` is `raw::insert(..).read_back(table, pk)`, which reads the id from
//! the connection's sequence after the insert. `columns_for_distinct` (9 rows) and
//! `test_reports_when_behavior_report` are Rails-internal helpers with no counterpart.
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

async fn with_example_table(cx: &Cx) {
    raw::execute(
        "CREATE TABLE ex (id serial primary key, number integer, data character varying(255))",
    )
    .run(cx.db())
    .await
    .unwrap();
}

/// `postgresql_specific_schema.rb`: a parent whose insert trigger moves the row to a child table
/// and returns NULL, so `INSERT .. RETURNING` on the parent answers nothing.
async fn partitioned_parent(cx: &Cx) {
    for sql in [
        "CREATE TABLE postgresql_partitioned_table_parent (id SERIAL PRIMARY KEY, number integer)",
        "CREATE TABLE postgresql_partitioned_table () INHERITS (postgresql_partitioned_table_parent)",
        "CREATE OR REPLACE FUNCTION partitioned_insert_trigger() RETURNS TRIGGER AS $$ BEGIN INSERT INTO postgresql_partitioned_table VALUES (NEW.*); RETURN NULL; END; $$ LANGUAGE plpgsql",
        "CREATE TRIGGER insert_partitioning_trigger BEFORE INSERT ON postgresql_partitioned_table_parent FOR EACH ROW EXECUTE PROCEDURE partitioned_insert_trigger()",
    ] {
        raw::execute(sql).run(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_exec_no_binds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    with_example_table(&cx).await;
    let result = raw::select_all("SELECT id, data FROM ex")
        .run(cx.db())
        .await
        .unwrap();
    check("L356", &result.len());
    check("L357", &result.columns().len());
    check("L358", &result.columns().to_vec());
    raw::execute("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run(cx.db())
        .await
        .unwrap();
    let result = raw::select_all("SELECT id, data FROM ex")
        .run(cx.db())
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
        .run(cx.db())
        .await
        .unwrap();
    let result = raw::select_all("SELECT id, data FROM ex WHERE id = $1")
        .bind(1_i64)
        .run(cx.db())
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
        .run(cx.db())
        .await
        .unwrap();
    // `QueryAttribute.new("id", "1-fuu", Type::Integer.new)` casts the string to 1 (Ruby's
    // `"1-fuu".to_i`) before it is bound: the cast is the caller's here.
    let id: i64 = "1-fuu"
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    let result = raw::select_all("SELECT id, data FROM ex WHERE id = $1")
        .bind(id)
        .run(cx.db())
        .await
        .unwrap();
    check("L393", &result.len());
    check("L394", &result.columns().len());
    check("L396", &result.rows().to_vec());
}

macro_rules! insert_row {
    ($name:ident, $line:literal, $sql:literal) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            let cx = Cx::isolated(&[]).await;
            partitioned_parent(&cx).await;
            let id = raw::insert($sql)
                .read_back("postgresql_partitioned_table_parent", "id")
                .run(cx.db())
                .await
                .unwrap();
            // `assert_equal expect.to_i, result.rows.first.first`: the new row's id.
            check($line, &id.unwrap_or_default());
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
