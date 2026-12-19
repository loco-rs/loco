//! Schema-qualified rows of Rails' `postgresql/schema_test.rb` (D723): a model on a
//! schema-qualified table with a capitalised name and a dotted name, create/update/destroy
//! through it, one unqualified model run under two search paths, and a statement prepared
//! before and after a schema change. The index/foreign-key/rename/join-table operations are
//! `m2_features::schema_qualified_migration_operations_on_postgres`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Dialect};

#[model(table_name = "ea23_q.Things")]
pub struct Capital {
    pub id: Id<Capital>,
    pub name: String,
}

#[model(table_name = "ea23_q.\"things.table\"")]
pub struct Dotted {
    pub id: Id<Dotted>,
    pub name: String,
}

#[model(table_name = "things")]
pub struct Plain {
    pub id: Id<Plain>,
    pub name: String,
}

#[tokio::test]
async fn schema_qualified_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("ea_pg_schema_qualified: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let admin = Db::connect(&url).await?;
    for sql in [
        "DROP SCHEMA IF EXISTS ea23_q CASCADE",
        "DROP SCHEMA IF EXISTS ea23_one CASCADE",
        "DROP SCHEMA IF EXISTS ea23_two CASCADE",
        "CREATE SCHEMA ea23_q",
        r#"CREATE TABLE ea23_q."Things" (id bigserial PRIMARY KEY, name text NOT NULL)"#,
        r#"CREATE TABLE ea23_q."things.table" (id bigserial PRIMARY KEY, name text NOT NULL)"#,
        "CREATE SCHEMA ea23_one",
        "CREATE SCHEMA ea23_two",
        "CREATE TABLE ea23_one.things (id bigserial PRIMARY KEY, name text NOT NULL)",
        "CREATE TABLE ea23_two.things (id bigserial PRIMARY KEY, name text NOT NULL)",
    ] {
        raw::execute(sql).run().on(&admin).await?;
    }

    // test_with_schema_prefixed_capitalized_table_name / test_proper_encoding_of_table_name
    let sql = Capital::query().to_sql(Dialect::Postgres)?;
    assert!(sql.contains(r#"FROM "ea23_q"."Things""#), "{sql}");
    let sql = Dotted::query().to_sql(Dialect::Postgres)?;
    assert!(sql.contains(r#"FROM "ea23_q"."things.table""#), "{sql}");

    // test_Active_Record_basics: create, update, destroy through a qualified model.
    let c = Capital::new()
        .set(Capital::name, "one")
        .create()
        .on(&admin)
        .await?;
    assert_eq!(Capital::find(c.id).on(&admin).await?.name, "one");
    let id = c.id;
    c.change()
        .set(Capital::name, "two")
        .update()
        .on(&admin)
        .await?;
    assert_eq!(Capital::find(id).on(&admin).await?.name, "two");
    let d = Dotted::new()
        .set(Dotted::name, "dot")
        .create()
        .on(&admin)
        .await?;
    assert_eq!(Dotted::find(d.id).on(&admin).await?.name, "dot");
    Capital::query()
        .filter(Capital::id.eq(id))
        .delete_all()
        .on(&admin)
        .await?;
    assert_eq!(Capital::query().count().on(&admin).await?, 0);

    // test_prepared_statements_with_multiple_schemas: the same unqualified model under two
    // search paths reads its own table.
    for s in ["ea23_one", "ea23_two"] {
        let db =
            Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&[s])).await?;
        Plain::new()
            .set(Plain::name, format!("inside {s}"))
            .create()
            .on(&db)
            .await?;
    }
    for s in ["ea23_one", "ea23_two"] {
        let db =
            Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&[s])).await?;
        assert_eq!(Plain::query().count().on(&db).await?, 1, "{s}");
        assert_eq!(
            Plain::query().sole().on(&db).await?.name,
            format!("inside {s}")
        );
    }

    // test_raise_wrapped_exception_on_bad_prepare: invalid SQL is an error value.
    let bad = raw::query::<(i64,)>("select * from ea23_one.things where id = ?")
        .bind(1_i64)
        .all()
        .on(&admin)
        .await;
    assert!(bad.is_err());

    // test_schema_change_with_prepared_stmt: the same text before and after ALTER TABLE.
    let q = || raw::query::<(i64,)>("select id from ea23_one.things where id = $1").bind(1_i64);
    q().all().on(&admin).await?;
    raw::execute("alter table ea23_one.things add column zomg int")
        .run()
        .on(&admin)
        .await?;
    q().all().on(&admin).await?;
    let star = || raw::query::<(i64,)>("select * from ea23_two.things where id = $1").bind(1_i64);
    star().all().on(&admin).await?;
    raw::execute("alter table ea23_two.things add column zomg int")
        .run()
        .on(&admin)
        .await?;
    star().all().on(&admin).await?;

    for s in ["ea23_q", "ea23_one", "ea23_two"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {s} CASCADE"))
            .run()
            .on(&admin)
            .await?;
    }
    Ok(())
}
