//! `adapters/postgresql/schema_authorization_test.rb` (D2925): two roles, each with its own schema holding a
//! `schema_things` table; one connection switches between them with `SET SESSION AUTHORIZATION` and the
//! `'$user',public` search path.
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_err, check_held, check_unordered, rails_skipped};
use loco_orm_conformance::prelude::*;

const USERS: [&str; 2] = ["rails_pg_schema_user1", "rails_pg_schema_user2"];

/// `class SchemaThing < ActiveRecord::Base`.
#[model(table_name = "schema_things")]
struct SchemaThing {
    id: Id<SchemaThing>,
    name: Option<String>,
}

/// Drop whatever an earlier run left of the roles and their schemas.
async fn drop_roles(conn: &loco_orm::Connection) {
    conn.set_session_auth(None).await.unwrap();
    for u in USERS {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {u} CASCADE"))
            .run()
            .on(conn)
            .await
            .unwrap();
        raw::execute(&format!("DROP USER IF EXISTS {u}"))
            .run()
            .on(conn)
            .await
            .unwrap();
    }
}

/// Rails' `setup`.
async fn setup(conn: &loco_orm::Connection) {
    drop_roles(conn).await;
    raw::execute("SET search_path TO '$user',public")
        .run()
        .on(conn)
        .await
        .unwrap();
    for u in USERS {
        raw::execute(&format!("CREATE USER {u}"))
            .run()
            .on(conn)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA AUTHORIZATION {u}"))
            .run()
            .on(conn)
            .await
            .unwrap();
        conn.set_session_auth(Some(u)).await.unwrap();
        raw::execute(
            "CREATE TABLE schema_things (id serial primary key, name character varying(50))",
        )
        .run()
        .on(conn)
        .await
        .unwrap();
        raw::execute(&format!("INSERT INTO schema_things (name) VALUES ('{u}')"))
            .run()
            .on(conn)
            .await
            .unwrap();
        conn.set_session_auth(None).await.unwrap();
    }
}

/// Rails' `teardown`.
async fn teardown(conn: &loco_orm::Connection) {
    raw::execute("RESET search_path")
        .run()
        .on(conn)
        .await
        .unwrap();
    drop_roles(conn).await;
}

async fn name_of(conn: &loco_orm::Connection, sql: &str, bind: Option<i64>) -> String {
    let q = raw::query::<(String,)>(sql);
    match bind {
        Some(id) => q.bind(id).one().on(conn).await.unwrap().0,
        None => q.one().on(conn).await.unwrap().0,
    }
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_schema_invisible() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    conn.set_session_auth(None).await.unwrap();
    let r = raw::execute("SELECT * FROM schema_things")
        .run()
        .on(&conn)
        .await;
    check_err("L42", &r);
    teardown(&conn).await;
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_session_auth() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    conn.set_session_auth(None).await.unwrap();
    let r = raw::execute("SELECT * FROM schema_things")
        .run()
        .on(&conn)
        .await;
    check_err("L49", &r);
    teardown(&conn).await;
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_setting_auth_clears_stmt_cache() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    let mut seen = Vec::new();
    for u in USERS {
        conn.set_session_auth(Some(u)).await.unwrap();
        seen.push(name_of(&conn, "SELECT name FROM schema_things WHERE id = 1", None).await);
        conn.set_session_auth(None).await.unwrap();
    }
    check("L56", &seen);
    teardown(&conn).await;
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_auth_with_bind() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    let mut seen = Vec::new();
    for u in USERS {
        // `@connection.clear_cache!`
        cx.db().clear_statement_cache().await;
        conn.set_session_auth(Some(u)).await.unwrap();
        seen.push(
            name_of(
                &conn,
                "SELECT name FROM schema_things WHERE id = $1",
                Some(1),
            )
            .await,
        );
        conn.set_session_auth(None).await.unwrap();
    }
    check("L68", &seen);
    teardown(&conn).await;
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_sequence_schema_caching() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    let mut saved = Vec::new();
    for u in USERS {
        conn.set_session_auth(Some(u)).await.unwrap();
        // The sequence of this user's own table gives the id: `setup` stored row 1.
        let first = SchemaThing::new()
            .set(SchemaThing::name, Some("TEST1".to_owned()))
            .create()
            .on(&conn)
            .await;
        // `SchemaThing.new id: 5, name: "TEST2"`.
        let second = SchemaThing::new()
            .set(SchemaThing::id, Id::new(5))
            .set(SchemaThing::name, Some("TEST2".to_owned()))
            .create()
            .on(&conn)
            .await;
        let ids = [&first, &second].map(|r| r.as_ref().map(|t| *t.id.get()).ok());
        saved.push(ids == [Some(2), Some(5)]);
        conn.set_session_auth(None).await.unwrap();
    }
    check_held("L81", &["assert_nothing_raised"], saved == [true, true]);
    teardown(&conn).await;
}

/// The tables of Rails' second database (`arunit2`); the shared schema holds them beside the first database's.
const SECOND_DATABASE: [&str; 4] = ["colleges", "courses", "courses_professors", "professors"];

/// `@connection.tables`: Rails lists them in catalog order, so the comparison ignores order.
async fn tables_of_first_database(conn: &loco_orm::Connection) -> Vec<String> {
    conn.schema()
        .tables()
        .await
        .unwrap()
        .into_iter()
        .filter(|t| !SECOND_DATABASE.contains(&t.as_str()))
        .collect()
}

#[tokio::test]
async fn adapters__postgresql__schema_authorization__test_tables_in_current_schemas() {
    if rails_skipped() {
        return;
    }
    // The shared schema of the suite: the table list Rails recorded is that schema's.
    let cx = Cx::new(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    setup(&conn).await;
    check_unordered("L94", &tables_of_first_database(&conn).await);
    for u in USERS {
        conn.set_session_auth(Some(u)).await.unwrap();
        check_unordered("L97", &tables_of_first_database(&conn).await);
        conn.set_session_auth(None).await.unwrap();
    }
    teardown(&conn).await;
}
