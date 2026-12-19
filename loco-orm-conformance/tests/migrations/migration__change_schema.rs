//! `migration/change_schema_test.rb`.
//!
//! Each test changes the schema of a scratch database (`mig::Mig`); Rails'
//! `connection.columns(:testings)` is the raw catalog read in `catalog.rs`.
//! loco-orm columns are NOT NULL unless `.null()` (Rails' are nullable), and
//! `create_table` adds no implicit `id` (§10.2): the ports spell out both.
use crate::migration__column_attributes::declared_type;
use loco_orm::migrate::DefaultValue;
use loco_orm::migrate::PrimaryKeyPrefix;
use loco_orm::raw;
use loco_orm_conformance::catalog::Column;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::mig::Sym;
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
    // L258 `assert_nothing_raised` records add_column's return value, which has
    // no loco-orm counterpart; the add must simply succeed.
    m.apply(|s| {
        s.add_column("testings", "bar", |c| {
            c.string().default("default");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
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
            t.bigint("eight_int").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let eight = declared_type(&mut m, "testings", "eight_int").await;
    if m.dialect() == Dialect::Sqlite {
        // `assert_equal "bigint", eight.sql_type`.
        check("L110", &eight);
    } else {
        // `eight.type` is `:integer` and `eight.limit` its byte width.
        let (kind, limit) = match eight.as_deref() {
            Some("bigint") => ("integer", Some(8)),
            Some("integer") => ("integer", Some(4)),
            Some("smallint") => ("integer", Some(2)),
            Some(other) => (other, None),
            None => ("", None),
        };
        check("L112", &loco_orm_conformance::mig::Sym::new(kind));
        check("L113", &limit);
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
    // L132 `foo.limit`: the declared type is `varchar(255)`.
    let foo = declared_type(&mut m, "testings", "foo").await;
    check("L132", &foo.and_then(|t| limit_of(&t)));
    if m.dialect() == Dialect::Postgres {
        check("L140", &sql_type("default_int"));
        check("L141", &sql_type("one_int"));
        check("L142", &sql_type("four_int"));
        check("L143", &sql_type("eight_int"));
    }
}

/// The `(n)` of a declared type such as `varchar(255)`.
fn limit_of(sql_type: &str) -> Option<i64> {
    let inner = sql_type.split_once('(')?.1.split_once(')')?.0;
    inner.parse().ok()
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
    let foo = declared_type(&mut m, "testings", "foo").await;
    check("L87", &foo.map(|t| t.ends_with("[]")));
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
    let foo = declared_type(&mut m, "testings", "foo").await;
    check("L98", &foo.map(|t| t.ends_with("[]")));
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_postgresql_datetime_type() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.datetime("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `assert_equal :datetime, column.type` (L292), on every adapter.
    let foo = declared_type(&mut m, "testings", "foo").await;
    let sql = foo.clone().unwrap_or_default().to_lowercase();
    let ty = Sym::new(if sql.contains("timestamp") || sql.contains("datetime") {
        "datetime"
    } else {
        "other"
    });
    check("L292", &ty);
    // `if current_adapter?(:PostgreSQLAdapter) .. else ..` (L294-L300).
    match Dialect::current() {
        Dialect::Postgres => check("L295", &foo),
        Dialect::Sqlite => check("L299", &foo),
    }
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
    // `assert_nothing_raised`: the insert must simply succeed.
    m.execute("insert into testings (title) values ('tester')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));

    // Change the default and keep NOT NULL.
    m.apply(|s| s.change_column_default("testings", "wealth", 99, 100))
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
    // L179 compares Rails' message text.
    check_err("L173", &r);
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
    // L189 compares Rails' message text.
    check_err("L183", &r);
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
    // L200 compares Rails' message text.
    check_err("L193", &r);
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

/// `column.sql_type` of `testings.foo`, checked on the adapter branch Rails took
/// (`pg` / `sqlite` are the two branches' lines).
async fn check_foo_type(m: &mut Mig, pg: &str, sqlite: &str) {
    let declared = declared_type(m, "testings", "foo").await;
    match Dialect::current() {
        Dialect::Postgres => check(pg, &declared),
        Dialect::Sqlite => check(sqlite, &declared),
    }
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_timestamp_type() {
    let mut m = Mig::new().await;
    // `t.column :foo, :timestamp`: PostgreSQL's timestamp without a precision, and
    // an alias of `:datetime` elsewhere.
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            if Dialect::current() == Dialect::Postgres {
                t.datetime("foo").null().precision(None);
            } else {
                t.datetime("foo").null();
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // L274 (`column.type`) is Rails' cast type for the SQL type checked here.
    check_foo_type(&mut m, "L277", "L281").await;
}

#[tokio::test]
async fn migration__change_schema__test_change_column_with_timestamp_type() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.datetime("foo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `change_column :testings, :foo, :timestamp`: PostgreSQL's timestamp without
    // a precision, and an alias of `:datetime` elsewhere.
    m.apply(|s| {
        s.change_column("testings", "foo", |c| {
            if Dialect::current() == Dialect::Postgres {
                c.datetime().null().precision(None);
            } else {
                c.datetime().null();
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    // L327 (`column.type`) is Rails' cast type for the SQL type checked here.
    check_foo_type(&mut m, "L330", "L334").await;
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
    // `change_table { |t| t.column_exists?(:foo) }` is `connection.column_exists?(table, :foo)`;
    // loco-orm's change_table only records operations, so the question goes to `db.schema()`.
    let m = testings(|t| {
        t.id();
        t.string("foo").null();
    })
    .await;
    check(
        "L458",
        &column_exists(m.db(), "testings", "foo", &Want::default()).await,
    );
    check(
        "L459",
        &column_exists(m.db(), "testings", "bar", &Want::default()).await,
    );
}

#[tokio::test]
async fn migration__change_schema__test_add_column_with_datetime_in_timestamptz_mode() {
    if rails_skipped() {
        return;
    }
    // `with_postgresql_datetime_type(:timestamptz)`: loco-orm's `timestamp` is the zoned type.
    let m = testings(|t| {
        t.id();
        t.timestamp("foo").null();
    })
    .await;
    use loco_orm::reflect::Reflect;
    let col = m
        .db()
        .schema()
        .column("testings", "foo")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    check(
        "L312",
        &col.as_ref().map(|c| {
            loco_orm_conformance::mig::Sym::new(loco_orm_conformance::ar::assoc::s2::rails_type(
                c.ty,
            ))
        }),
    );
    check("L313", &col.map(|c| c.sql_type));
}

// ---- `drop_table(.., if_exists: true)` (D229) ------------------------------------------

/// The `names` the catalog has no table for: what `assert_nothing_raised { drop_table(..,
/// if_exists: true) }` records on SQLite (the names it was given); PostgreSQL records an
/// opaque `PG::Result`.
/// `assert_nothing_raised { .. }`: SQLite's recorded value is the block's own result, PostgreSQL's is `true`.
fn check_if_pg(key: &str, m: &mut Mig, value: Vec<serde_json::Value>) {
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
    check_if_pg("L481", &mut m, gone);
}

#[tokio::test]
async fn migration__change_schema__test_drop_tables_if_exists_nothing_raised() {
    let mut m = Mig::new().await;
    m.apply(|s| s.drop_tables_if_exists(["nonexistent", "nonexistent_sobrinho"]))
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    let gone = absent(&mut m, &["nonexistent", "nonexistent_sobrinho"]).await;
    check_if_pg("L485", &mut m, gone);
}
