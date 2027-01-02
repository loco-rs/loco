//! Schema calls only PostgreSQL has.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{set_create_unlogged_tables, ColType, Compat, DatetimeType};
use loco_orm::{raw, CreateOptions, Error};

use super::common::{pg, F};
use super::{alone, down, number, run, text, up};

/// `Migration[6.1]` wrote `timestamp` whatever `datetime_type` said; later releases follow the setting.
#[tokio::test]
async fn datetime_type_is_for_new_migrations_only() {
    let Some(db) = pg("own_mg_datetime").await else {
        return;
    };
    up(&db, 1, |s| {
        s.datetime_type(DatetimeType::Timestamptz);
        s.create_table("new", |t| {
            t.datetime("at");
        });
        s.compat(Compat::V6_1);
        s.create_table("old", |t| {
            t.datetime("at");
        });
    })
    .await
    .unwrap();
    for (table, want) in [
        ("new", "timestamp(6) with time zone"),
        ("old", "timestamp without time zone"),
    ] {
        let sql = format!(
            "SELECT format_type(atttypid, atttypmod) FROM pg_attribute \
             WHERE attrelid = 'own_mg_datetime.{table}'::regclass AND attname = 'at'"
        );
        assert_eq!(text(&db, &sql).await.as_deref(), Some(want), "{table}");
    }
}

#[tokio::test]
async fn tables_can_be_made_unlogged() {
    let Some(db) = pg("own_mg_unlogged").await else {
        return;
    };
    if !alone("OWN_MG_UNLOGGED", "1") {
        return;
    }
    set_create_unlogged_tables(true);
    up(&db, 1, |s| {
        s.create_table("things", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    let sql = "SELECT relpersistence::text FROM pg_class WHERE oid = 'things'::regclass";
    assert_eq!(text(&db, sql).await.as_deref(), Some("u"));
}

#[tokio::test]
async fn a_unique_constraint_goes_by_its_name() {
    let Some(db) = pg("own_mg_unique").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("books", |t| {
            t.string("title");
        });
        s.change_table("books", |t| {
            t.unique_constraint("title").name("one_title");
        });
    })
    .await
    .unwrap();
    up(&db, 2, |s| {
        s.change_table("books", |t| t.remove_unique_constraint_named("one_title"));
    })
    .await
    .unwrap();
    run(&db, "INSERT INTO books (title) VALUES ('a'), ('a')").await;
}

#[tokio::test]
async fn an_index_named_in_another_schema_than_its_table_is_refused() {
    let Some(db) = pg("own_mg_index").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("own_mg_index.books", |t| {
            t.string("title");
            t.index("title").name("by_title");
        });
    })
    .await
    .unwrap();
    let refused = up(&db, 2, |s| {
        s.remove_index("own_mg_index.books", "title")
            .name("public.by_title");
    });
    let refused = refused.await.unwrap_err().to_string();
    assert!(
        refused.contains("Index schema 'public' does not match table schema 'own_mg_index'"),
        "{refused}"
    );
    up(&db, 3, |s| {
        s.remove_index("own_mg_index.books", "title")
            .name("own_mg_index.by_title");
    })
    .await
    .unwrap();
    assert_eq!(
        text(&db, "SELECT to_regclass('by_title')::text").await,
        None
    );
}

/// `schema."things.table"`: a part in quotes is one name, dots and all.
#[tokio::test]
async fn a_table_name_may_hold_a_quoted_dot() {
    let Some(db) = pg("own_mg_quoted").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("own_mg_quoted.\"things.table\"", |t| {
            t.string("title");
        });
        s.add_index("own_mg_quoted.\"things.table\"", ["title"])
            .name("by_title");
        s.rename_column("own_mg_quoted.\"things.table\"", "title", "name");
    })
    .await
    .unwrap();
    run(&db, "INSERT INTO \"things.table\" (name) VALUES ('a')").await;
}

#[tokio::test]
async fn a_range_type_is_made_and_dropped() {
    let Some(db) = pg("own_mg_range").await else {
        return;
    };
    let change = |s: &mut Schema| {
        s.create_range_type("floats", ColType::Double, Some("float8mi"), None);
    };
    up(&db, 1, change).await.unwrap();
    let inside = "SELECT (0.5::float8 <@ floats(0, 1))::text";
    assert_eq!(text(&db, inside).await.as_deref(), Some("true"));
    down(&db, 1, change).await.unwrap();
    assert_eq!(text(&db, "SELECT to_regtype('floats')::text").await, None);
}

#[tokio::test]
async fn a_schema_is_renamed_with_its_tables() {
    let Some(db) = pg("own_mg_rename").await else {
        return;
    };
    for schema in ["own_mg_before", "own_mg_after"] {
        run(&db, &format!("DROP SCHEMA IF EXISTS {schema} CASCADE")).await;
    }
    run(&db, "CREATE SCHEMA own_mg_before").await;
    run(&db, "CREATE TABLE own_mg_before.things (id integer)").await;
    let change = |s: &mut Schema| s.rename_schema("own_mg_before", "own_mg_after");
    up(&db, 1, change).await.unwrap();
    assert_eq!(
        number(&db, "SELECT count(*) FROM own_mg_after.things").await,
        0
    );
    down(&db, 1, change).await.unwrap();
    assert_eq!(
        number(&db, "SELECT count(*) FROM own_mg_before.things").await,
        0
    );
    run(&db, "DROP SCHEMA own_mg_before CASCADE").await;
}

#[tokio::test]
async fn a_migration_can_set_the_search_path() {
    let Some(db) = pg("own_mg_path").await else {
        return;
    };
    run(&db, "DROP SCHEMA IF EXISTS own_mg_path_2 CASCADE").await;
    run(&db, "CREATE SCHEMA own_mg_path_2").await;
    up(&db, 1, |s| {
        s.set_schema_search_path(&["own_mg_path_2", "own_mg_path"]);
        s.create_table("things", |t| {
            t.id();
        });
        s.set_schema_search_path(&["own_mg_path"]);
    })
    .await
    .unwrap();
    assert_eq!(
        number(&db, "SELECT count(*) FROM own_mg_path_2.things").await,
        0
    );
    run(&db, "DROP SCHEMA own_mg_path_2 CASCADE").await;
}

/// A rollback undoes each operation under the path it ran under, and no migration inherits one.
#[tokio::test]
async fn a_rollback_follows_the_search_path() {
    fn table(s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
        });
    }
    let Some((db, _)) = super::common::pg_database("own_mg_path_back").await else {
        return;
    };
    let all = Migrations::new()
        .add(
            1,
            "schemas",
            F(|s| {
                s.create_schema("a");
                s.create_schema("b");
            }),
        )
        .add(2, "public", F(table))
        .add(
            3,
            "others",
            F(|s| {
                s.set_schema_search_path(&["a", "public"]);
                table(s);
                s.set_schema_search_path(&["b", "public"]);
                table(s);
            }),
        )
        .add(
            4,
            "after",
            F(|s| {
                s.change_table("things", |t| {
                    t.integer("extra").null();
                });
            }),
        );
    let schemas = "SELECT string_agg(schemaname, ',' ORDER BY schemaname)::text \
                   FROM pg_tables WHERE tablename = 'things'";
    let migrator = Migrator::new(&db, all);
    for _ in 0..2 {
        migrator.up().await.unwrap();
        assert_eq!(text(&db, schemas).await.unwrap(), "a,b,public");
        run(&db, "INSERT INTO public.things (extra) VALUES (1)").await;
        migrator.down(2).await.unwrap();
        assert_eq!(text(&db, schemas).await.unwrap(), "public");
        assert_eq!(number(&db, "SELECT count(*) FROM public.things").await, 1);
        run(&db, "DELETE FROM public.things").await;
    }
}

/// Before PostgreSQL 18 a virtual column is refused in Rails' words, before a statement is sent.
#[tokio::test]
async fn a_virtual_column_needs_postgresql_18() {
    let Some(db) = pg("own_mg_virtual").await else {
        return;
    };
    let made = up(&db, 1, |s| {
        s.create_table("people", |t| {
            t.string("name");
            t.string("upper_name").virtual_as("upper(name)");
        });
    });
    let made = made.await;
    if number(&db, "SELECT current_setting('server_version_num')::bigint").await >= 180_000 {
        made.unwrap();
        return;
    }
    match made.unwrap_err() {
        Error::Configuration(text) => assert_eq!(
            text,
            "PostgreSQL versions before 18 do not support VIRTUAL (not persisted) generated columns.\n\
             Specify 'stored: true' option for 'upper_name'\n"
        ),
        other => panic!("{other:?}"),
    }
    assert!(raw::execute("SELECT * FROM people")
        .run()
        .on(&db)
        .await
        .is_err());
}

#[test]
fn a_database_is_created_with_its_options() {
    let options = loco_orm::CreateDatabase::new().encoding("latin1");
    assert_eq!(
        options.sql("app"),
        r#"CREATE DATABASE "app" ENCODING = 'latin1'"#
    );
}

#[tokio::test]
async fn a_key_is_filled_by_a_sequence() {
    let Some(db) = pg("own_mg_key").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("things", |t| {
            t.id();
            t.string("name");
        });
    })
    .await
    .unwrap();
    for id in 1..=2 {
        let sql = "INSERT INTO things (name) VALUES ('a') RETURNING id";
        assert_eq!(number(&db, sql).await, id);
    }
    let sql = "SELECT pg_get_serial_sequence('things', 'id')";
    let sequence = text(&db, sql).await;
    assert_eq!(sequence.as_deref(), Some("own_mg_key.things_id_seq"));
}

/// The values stand inside a `$$` block, which one of them would end.
#[tokio::test]
async fn an_enum_value_may_hold_two_dollars() {
    let Some(db) = pg("own_mg_enum").await else {
        return;
    };
    up(&db, 1, |s| s.create_enum("price", ["cheap", "$$", "a$"]))
        .await
        .unwrap();
    let sql = "SELECT string_agg(enumlabel, ' ' ORDER BY enumsortorder) FROM pg_enum \
               WHERE enumtypid = 'price'::regtype";
    assert_eq!(text(&db, sql).await.as_deref(), Some("cheap $$ a$"));
}

#[tokio::test]
async fn a_materialized_view_is_dropped_and_made_again() {
    let Some(db) = pg("own_mg_matview").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_materialized_view("ones", "SELECT 1::int8 AS n");
    })
    .await
    .unwrap();
    assert_eq!(number(&db, "SELECT n FROM ones").await, 1);
    let change: fn(&mut Schema) = |s| s.drop_materialized_view("ones", "SELECT 1::int8 AS n");
    up(&db, 2, change).await.unwrap();
    let left = raw::execute("SELECT * FROM ones").run().on(&db).await;
    assert!(left.is_err(), "the view stayed");
    down(&db, 2, change).await.unwrap();
    assert_eq!(number(&db, "SELECT n FROM ones").await, 1);
}

/// `template1` has a locale of its own, so any other needs `template0`.
#[test]
fn a_database_of_another_locale_starts_from_template0() {
    let some = || Some("C".to_owned());
    let plain = CreateOptions::default();
    assert_eq!(plain.render(), "ENCODING='UTF8'");
    let options = |set: fn(&mut CreateOptions, Option<String>)| {
        let mut options = CreateOptions::default();
        set(&mut options, some());
        options.render()
    };
    for made in [
        options(|o, v| o.collation = v),
        options(|o, v| o.ctype = v),
        options(|o, v| o.locale = v),
        options(|o, v| o.locale_provider = v),
    ] {
        assert!(made.contains(r#"TEMPLATE="template0""#), "{made}");
    }
}

fn stays(s: &mut Schema) {
    s.execute("CREATE TABLE stays (during daterange)");
    s.add_exclusion_constraint("stays", "during WITH &&")
        .using("gist")
        .name("no_overlap");
}

#[tokio::test]
async fn an_exclusion_constraint_is_removed_by_its_name() {
    let Some(db) = pg("own_mg_exclusion").await else {
        return;
    };
    let count = "SELECT count(*) FROM pg_constraint \
         WHERE conname = 'no_overlap' AND conrelid = 'stays'::regclass";
    up(&db, 1, stays).await.unwrap();
    assert_eq!(number(&db, count).await, 1);
    let history = Migrations::new().add(1, "change", F(stays)).add(
        2,
        "remove",
        F(|s| s.remove_exclusion_constraint_named("stays", "no_overlap")),
    );
    Migrator::new(&db, history).up().await.unwrap();
    assert_eq!(number(&db, count).await, 0);
}

/// Names PostgreSQL knows as keywords work where they are written without quotes.
#[tokio::test]
async fn an_index_method_named_by_a_keyword() {
    let Some((db, _)) = super::common::pg_database("own_mg_method_keyword").await else {
        return;
    };
    for sql in [
        "CREATE ACCESS METHOD \"order\" TYPE INDEX HANDLER hashhandler",
        "CREATE OPERATOR CLASS \"group\" DEFAULT FOR TYPE text USING \"order\" AS \
         OPERATOR 1 =, FUNCTION 1 hashtext(text)",
    ] {
        loco_orm::raw::execute(sql).run().on(&db).await.unwrap();
    }
    let all = Migrations::new().add(
        1,
        "things",
        F(|s| {
            s.create_table("things", |t| {
                t.id();
                t.text("title");
            });
            s.add_index("things", ["title"]).using("order").name("one");
            s.add_index("things", ["title"])
                .using("\"order\"")
                .opclass("title", "group")
                .name("two");
        }),
    );
    let migrator = Migrator::new(&db, all);
    for _ in 0..2 {
        migrator.up().await.unwrap();
        migrator.down(1).await.unwrap();
    }
}
