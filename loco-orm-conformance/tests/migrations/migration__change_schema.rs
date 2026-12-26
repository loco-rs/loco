//! `migration/change_schema_test.rb`.
//!
//! Each test changes the schema of a scratch database (`mig::Mig`); Rails'
//! `connection.columns(:testings)` is the raw catalog read in `catalog.rs`.
//! loco-orm columns are NOT NULL unless `.null()` (Rails' are nullable), and
//! `create_table` adds no implicit `id` (§10.2): the ports spell out both.
use crate::migration__column_attributes::db_column;
use loco_orm::migrate::{DatetimeType, DefaultValue, PrimaryKeyPrefix};
use loco_orm::raw;
use loco_orm_conformance::catalog::Column;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__change_schema__test_create_table_adds_id() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let names = m.catalog().column_names("testings").await;
    check("L40", &names);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_defaults() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("one").null().default("hello");
            t.boolean("two").null().default(true);
            t.boolean("three").null().default(false);
            t.integer("four").null().default(1);
            t.text("five").null().default("hello");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let columns = m.catalog().columns("testings").await;
    let find = |name: &str| columns.iter().find(|c| c.name == name);
    check("L72", &find("one").and_then(|c| c.default.clone()));
    // `two.fetch_cast_type(connection).deserialize(two.default)`
    check("L73", &find("two").and_then(Column::default_bool));
    check("L74", &find("three").and_then(Column::default_bool));
    check("L75", &find("four").and_then(|c| c.default.clone()));
    check("L76", &find("five").and_then(|c| c.default.clone()));
}

#[tokio::test]
async fn migration__change_schema__test_add_column_not_null_with_default() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.execute("insert into testings (id, foo) values (1, 'hello')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let added = m
        .apply(|s| {
            s.add_column("testings", "bar", |c| {
                c.string().default("default");
            });
        })
        .await;
    check_holds("L258", added.is_ok());
    let r = m
        .execute("insert into testings (id, foo, bar) values (2, 'hello', NULL)")
        .await;
    check_err("L262", &r);
}

#[tokio::test]
async fn migration__change_schema__test_change_column_null() {
    let mut m = Mig::new().await;
    // `testing_table_with_only_foo_attribute`: `create_table :testings, id: false`.
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_column_null("testings", "foo", false);
    })
    .await
    .unwrap_or_else(|e| panic!("migrate(:up): {e}"));
    let foo = m.catalog().column("testings", "foo").await;
    check("L406", &foo.map(|c| c.null));
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("migrate(:down): {e}"));
    let foo = m.catalog().column("testings", "foo").await;
    check("L408", &foo.map(|c| c.null));
}

#[tokio::test]
async fn migration__change_schema__test_create_table_without_id() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let columns = m.catalog().columns("testings").await;
    check("L24", &columns.len());
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_primary_key_attribute() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_column("testings", "id", |c| {
            c.bigint().primary_key();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let columns = m.catalog().columns("testings").await;
    check("L31", &columns.len());
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_not_null_column() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let r = m.execute("insert into testings (foo) values (NULL)").await;
    check_err("L48", &r);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_primary_key_prefix_as_table_name_with_underscore(
) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.primary_key_prefix(PrimaryKeyPrefix::TableNameWithUnderscore);
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let names = m.catalog().column_names("testings").await;
    check("L159", &names);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_primary_key_prefix_as_table_name() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.primary_key_prefix(PrimaryKeyPrefix::TableName);
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let names = m.catalog().column_names("testings").await;
    check("L169", &names);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_force_cascade_drops_dependent_objects() {
    // Rails skips this on SQLite: "SQLite3 does not support DROP TABLE CASCADE syntax".
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("trains", |t| {
            t.id();
        });
        s.create_table("wagons", |t| {
            t.id();
            t.references("train_id", "trains").null().foreign_key(false);
        });
        s.add_foreign_key("wagons", "trains");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    // A table a foreign key points at cannot be re-created with `force: true`.
    let r = m
        .apply(|s| {
            s.create_table_force("trains", |t| {
                t.id();
            });
        })
        .await;
    check_err("L522", &r);
    m.apply(|s| {
        s.create_table_force_cascade("trains", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table force cascade: {e}"));
    let keys: Vec<String> = crate::catx::foreign_keys(&mut m, "wagons")
        .await
        .iter()
        .map(|k| k.to_table.clone())
        .collect();
    check("L528", &keys);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_bigint() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.bigint("eight_int").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let eight = db_column(&m, "testings", "eight_int").await;
    if m.dialect() == Dialect::Sqlite {
        check("L110", eight.rails_sql_type());
    } else {
        check("L112", &Sym::new(&eight.rails_type()));
        check("L113", &eight.limit);
    }
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_limits() {
    let mut m = Mig::new().await;
    // `limit: 1 | 4 | 8` on `:integer` are `smallint` / `integer` / `bigint`: loco-orm
    // spells the width as the column type (`limit` applies to string and char only).
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").limit(255).null();
            t.integer("default_int").null();
            t.small_integer("one_int").null();
            t.integer("four_int").null();
            t.bigint("eight_int").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let columns = m.catalog().columns("testings").await;
    let sql_type = |name: &str| {
        columns
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.sql_type.clone())
    };
    check("L132", &db_column(&m, "testings", "foo").await.limit);
    if m.dialect() == Dialect::Postgres {
        check("L140", &sql_type("default_int"));
        check("L141", &sql_type("one_int"));
        check("L142", &sql_type("four_int"));
        check("L143", &sql_type("eight_int"));
    }
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_timestamps_should_create_datetime_columns(
) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let created = m.catalog().column("testings", "created_at").await;
    let updated = m.catalog().column("testings", "updated_at").await;
    check("L212", &created.map(|c| c.null));
    check("L213", &updated.map(|c| c.null));
}

#[tokio::test]
async fn migration__change_schema__test_create_table_without_a_block() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L231", &m.catalog().table_exists("testings").await);
}

#[tokio::test]
async fn migration__change_schema__test_add_column_not_null_without_default() {
    // SQLite cannot add a NOT NULL column without a default (Rails skips it there).
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_column("testings", "bar", |c| {
            c.string();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let r = m
        .execute("insert into testings (foo, bar) values ('hello', NULL)")
        .await;
    check_err("L243", &r);
}

#[tokio::test]
async fn migration__change_schema__test_change_column_quotes_column_names() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("select").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_column("testings", "select", |c| {
            c.string().limit(10).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    m.execute("insert into testings (\"select\") values ('7 chars')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let n = raw::query::<(i64,)>("SELECT COUNT(*) FROM testings")
        .one()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("count: {e}"));
    check("L347", &n.0);
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_array() {
    // PostgreSQL only (`if current_adapter?(:PostgreSQLAdapter)`).
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_column("testings", "foo", |c| {
            c.array(|e| {
                e.string();
            })
            .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L87", &db_column(&m, "testings", "foo").await.array);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_array_column() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.array("foo", |e| {
                e.string();
            })
            .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L98", &db_column(&m, "testings", "foo").await.array);
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_postgresql_datetime_type() {
    let m = testings(|t| {
        t.id();
        t.datetime("foo").null();
    })
    .await;
    check_foo_type(&m, "L292", "L295", "L299").await;
}

#[tokio::test]
async fn migration__change_schema__test_keeping_default_and_notnull_constraints_on_change() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("title").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `person_klass.column_defaults[..]`: the integer value of the column default.
    let default_of = |c: Option<Column>| c.and_then(|c| c.default?.parse::<i64>().ok());

    m.apply(|s| {
        s.add_column("testings", "wealth", |c| {
            c.integer().not_null().default(99);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let wealth = m.catalog().column("testings", "wealth").await;
    check("L359", &default_of(wealth.clone()));
    check("L360", &wealth.map(|c| c.null));
    let inserted = m
        .execute("insert into testings (title) values ('tester')")
        .await;
    check_holds("L361", inserted.is_ok());

    // Change the default and keep NOT NULL.
    m.apply(|s| s.change_column_default_to("testings", "wealth", 100))
        .await
        .unwrap_or_else(|e| panic!("change_default: {e}"));
    let wealth = m.catalog().column("testings", "wealth").await;
    check("L366", &default_of(wealth.clone()));
    check("L367", &wealth.map(|c| c.null));

    // Rename keeps the default and NOT NULL.
    m.apply(|s| s.rename_column("testings", "wealth", "money"))
        .await
        .unwrap_or_else(|e| panic!("rename_column: {e}"));
    let old = m.catalog().column("testings", "wealth").await;
    check("L372", &old.map(|c| c.name));
    let money = m.catalog().column("testings", "money").await;
    check("L373", &default_of(money.clone()));
    check("L374", &money.map(|c| c.null));

    m.apply(|s| {
        s.change_column("testings", "money", |c| {
            c.integer().not_null().default(1000);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let money = m.catalog().column("testings", "money").await;
    check("L379", &default_of(money.clone()));
    check("L380", &money.map(|c| c.null));

    // Nullable, default cleared (`default: nil`).
    m.apply(|s| {
        s.change_column("testings", "money", |c| {
            c.integer().null().default(DefaultValue::none());
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let money = m.catalog().column("testings", "money").await;
    check("L385", &money.clone().and_then(|c| c.default));
    check("L386", &money.map(|c| c.null));

    // NOT NULL again, with NULL rows set to a value.
    m.execute("UPDATE testings SET money = NULL")
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    m.apply(|s| {
        s.change_column_null("testings", "money", false)
            .backfill(2000);
    })
    .await
    .unwrap_or_else(|e| panic!("change_null: {e}"));
    let money = m.catalog().column("testings", "money").await;
    check("L392", &money.clone().and_then(|c| c.default));
    check("L393", &money.map(|c| c.null));
    let first = raw::query::<(i64,)>("SELECT money FROM testings")
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    check("L394", &first.map(|r| r.0));
}

#[tokio::test]
async fn migration__change_schema__test_create_table_raises_when_redefining_primary_key_column() {
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("testings", |t| {
                t.id();
                t.string("id");
            });
        })
        .await;
    check_err("L173", &r);
    // The advice after the first sentence is Rails' `{ id: false }`, or loco-orm's own calls.
    check_held(
        "L179",
        &["assert_equal"],
        refusal(r).starts_with("you can't redefine the primary key column 'id' on 'testings'. "),
    );
}

#[tokio::test]
async fn migration__change_schema__test_create_table_raises_when_redefining_custom_primary_key_column(
) {
    let mut m = Mig::new().await;
    // `create_table :testings, primary_key: :testing_id`.
    let r = m
        .apply(|s| {
            s.create_table("testings", |t| {
                t.bigint("testing_id").primary_key();
                t.string("testing_id");
            });
        })
        .await;
    check_err("L183", &r);
    check_held(
        "L189",
        &["assert_equal"],
        refusal(r)
            .starts_with("you can't redefine the primary key column 'testing_id' on 'testings'. "),
    );
}

/// The text of the `Error::Configuration` (Rails' `ArgumentError`) in `r`, without the
/// `migration <version> <name>: ` the runner puts before it.
fn refusal<T: std::fmt::Debug>(r: loco_orm::Result<T>) -> String {
    match r {
        Err(loco_orm::Error::Configuration(text)) => text
            .split_once(": ")
            .map_or_else(|| text.clone(), |(_, why)| why.to_owned()),
        other => panic!("not a configuration error: {other:?}"),
    }
}

#[tokio::test]
async fn migration__change_schema__test_create_table_raises_when_defining_existing_column() {
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("testings", |t| {
                t.id();
                t.string("testing_column");
                t.integer("testing_column");
            });
        })
        .await;
    check_err("L193", &r);
    check("L200", &refusal(r));
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_timestamps_should_create_datetime_columns_with_options(
) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.timestamps().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let created = m.catalog().column("testings", "created_at").await;
    let updated = m.catalog().column("testings", "updated_at").await;
    check("L225", &created.is_some_and(|c| c.null));
    check("L226", &updated.is_some_and(|c| c.null));
}

/// `column.type` (at `ty`) and `column.sql_type` of `testings.foo`, the latter on the adapter
/// branch Rails took (`pg` / `sqlite` are the two branches' lines).
async fn check_foo_type(m: &Mig, ty: &str, pg: &str, sqlite: &str) {
    let column = db_column(m, "testings", "foo").await;
    check(ty, &Sym::new(&column.rails_type()));
    match Dialect::current() {
        Dialect::Postgres => check(pg, column.rails_sql_type()),
        Dialect::Sqlite => check(sqlite, column.rails_sql_type()),
    }
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_timestamp_type() {
    // `t.column :foo, :timestamp`: PostgreSQL's timestamp without a precision, and
    // an alias of `:datetime` elsewhere.
    let m = testings(|t| {
        t.id();
        if Dialect::current() == Dialect::Postgres {
            t.datetime("foo").null().precision(None);
        } else {
            t.datetime("foo").null();
        }
    })
    .await;
    check_foo_type(&m, "L274", "L277", "L281").await;
}

#[tokio::test]
async fn migration__change_schema__test_change_column_with_timestamp_type() {
    let mut m = testings(|t| {
        t.id();
        t.datetime("foo");
    })
    .await;
    // `change_column :testings, :foo, :timestamp`: PostgreSQL's timestamp without
    // a precision, and an alias of `:datetime` elsewhere.
    m.apply(|s| {
        s.change_column("testings", "foo", |c| {
            if Dialect::current() == Dialect::Postgres {
                c.datetime().precision(None);
            } else {
                c.datetime();
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    check_foo_type(&m, "L327", "L330", "L334").await;
}

// ---- `column_exists?` (D120): `db.schema().column(..)` -------------------------------

use loco_orm_conformance::ar::assoc::s2::{column_exists, Want};

async fn testings(
    build: impl Fn(&mut loco_orm::migrate::TableBuilder) + Send + Sync + 'static,
) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("testings", &build);
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn migration__change_schema__test_column_exists() {
    let m = testings(|t| {
        t.id();
        t.string("foo").null();
    })
    .await;
    check(
        "L418",
        &column_exists(m.db(), "testings", "foo", &Want::default()).await,
    );
    check(
        "L419",
        &column_exists(m.db(), "testings", "bar", &Want::default()).await,
    );
}

#[tokio::test]
async fn migration__change_schema__test_column_exists_with_type() {
    let m = testings(|t| {
        t.id();
        t.string("foo").null();
        t.decimal("bar", 8, 2).null();
    })
    .await;
    let ty = |ty| Want {
        ty: Some(ty),
        ..Want::default()
    };
    check(
        "L428",
        &column_exists(m.db(), "testings", "foo", &ty("string")).await,
    );
    check(
        "L429",
        &column_exists(m.db(), "testings", "foo", &ty("integer")).await,
    );
    check(
        "L431",
        &column_exists(m.db(), "testings", "bar", &ty("decimal")).await,
    );
    check(
        "L432",
        &column_exists(m.db(), "testings", "bar", &ty("integer")).await,
    );
}

#[tokio::test]
async fn migration__change_schema__test_column_exists_with_definition() {
    let m = testings(|t| {
        t.id();
        t.string("foo").null().limit(100);
        t.decimal("bar", 8, 2).null();
        t.integer("taggable_id");
        t.string("taggable_type").null().default("Photo");
    })
    .await;
    let db = m.db();
    let w = Want::default;
    check(
        "L443",
        &column_exists(
            db,
            "testings",
            "foo",
            &Want {
                ty: Some("string"),
                limit: Some(Some(100)),
                ..w()
            },
        )
        .await,
    );
    check(
        "L444",
        &column_exists(
            db,
            "testings",
            "foo",
            &Want {
                ty: Some("string"),
                limit: Some(None),
                ..w()
            },
        )
        .await,
    );
    check(
        "L445",
        &column_exists(
            db,
            "testings",
            "bar",
            &Want {
                ty: Some("decimal"),
                precision: Some(Some(8)),
                scale: Some(Some(2)),
                ..w()
            },
        )
        .await,
    );
    check(
        "L446",
        &column_exists(
            db,
            "testings",
            "bar",
            &Want {
                ty: Some("decimal"),
                precision: Some(None),
                scale: Some(None),
                ..w()
            },
        )
        .await,
    );
    check(
        "L447",
        &column_exists(
            db,
            "testings",
            "taggable_id",
            &Want {
                ty: Some("integer"),
                null: Some(false),
                ..w()
            },
        )
        .await,
    );
    check(
        "L448",
        &column_exists(
            db,
            "testings",
            "taggable_id",
            &Want {
                ty: Some("integer"),
                null: Some(true),
                ..w()
            },
        )
        .await,
    );
    check(
        "L449",
        &column_exists(
            db,
            "testings",
            "taggable_type",
            &Want {
                ty: Some("string"),
                default: Some(Some("Photo")),
                ..w()
            },
        )
        .await,
    );
    check(
        "L450",
        &column_exists(
            db,
            "testings",
            "taggable_type",
            &Want {
                ty: Some("string"),
                default: Some(None),
                ..w()
            },
        )
        .await,
    );
}

#[tokio::test]
async fn migration__change_schema__test_column_exists_on_table_with_no_options_parameter_supplied()
{
    let mut m = testings(|t| {
        t.id();
        t.string("foo").null();
    })
    .await;
    let asked = std::sync::Arc::new(std::sync::Mutex::new(None));
    let answer = asked.clone();
    m.apply(move |s| {
        s.change_table("testings", |t| {
            *answer.lock().unwrap() = Some((t.column_exists("foo"), t.column_exists("bar")));
        });
    })
    .await
    .unwrap();
    let (foo, bar) = asked.lock().unwrap().expect("the block ran");
    check("L458", &foo);
    check("L459", &bar);
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_datetime_in_timestamptz_mode() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `with_postgresql_datetime_type(:timestamptz)`.
    m.apply(|s| {
        s.datetime_type(DatetimeType::Timestamptz);
        s.create_table("testings", |t| {
            t.id();
            t.datetime("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let column = db_column(&m, "testings", "foo").await;
    check("L312", &Sym::new(&column.rails_type()));
    check("L313", column.rails_sql_type());
}

// ---- `drop_table(.., if_exists: true)` (D229) ------------------------------------------

/// The `names` the catalog has no table for: what `assert_nothing_raised { drop_table(..,
/// if_exists: true) }` records on SQLite (the names it was given); PostgreSQL records an
/// opaque `PG::Result`.
/// `assert_nothing_raised { .. }`: SQLite's recorded value is the block's own result, PostgreSQL's is `true`.
fn check_if_pg(key: &str, m: &Mig, value: &[serde_json::Value]) {
    if m.dialect() == loco_orm_conformance::oracle::Dialect::Postgres {
        check(key, &!value.is_empty());
    } else {
        check(key, &value);
    }
}

async fn absent(m: &mut Mig, names: &[&str]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for name in names {
        if !m.catalog().table_exists(name).await {
            out.push(loco_orm_conformance::mig::Sym::new(name).ser());
        }
    }
    out
}

#[tokio::test]
async fn migration__change_schema__test_drop_table_if_exists() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L465", &m.catalog().table_exists("testings").await);
    m.apply(|s| s.drop_table_if_exists("testings"))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check("L467", &m.catalog().table_exists("testings").await);
}

#[tokio::test]
async fn migration__change_schema__test_drop_tables_if_exists() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
        });
        s.create_table("sobrinho", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L473", &m.catalog().table_exists("testings").await);
    check("L474", &m.catalog().table_exists("sobrinho").await);
    m.apply(|s| s.drop_tables_if_exists(["testings", "sobrinho"]))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check("L476", &m.catalog().table_exists("testings").await);
    check("L477", &m.catalog().table_exists("sobrinho").await);
}

#[tokio::test]
async fn migration__change_schema__test_drop_table_if_exists_nothing_raised() {
    let mut m = Mig::new().await;
    m.apply(|s| s.drop_table_if_exists("nonexistent"))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    // SQLite records the block's value (the dropped name); PostgreSQL's is `true`.
    let gone = absent(&mut m, &["nonexistent"]).await;
    check_if_pg("L481", &m, &gone);
}

#[tokio::test]
async fn migration__change_schema__test_drop_tables_if_exists_nothing_raised() {
    let mut m = Mig::new().await;
    m.apply(|s| s.drop_tables_if_exists(["nonexistent", "nonexistent_sobrinho"]))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    let gone = absent(&mut m, &["nonexistent", "nonexistent_sobrinho"]).await;
    check_if_pg("L485", &m, &gone);
}
