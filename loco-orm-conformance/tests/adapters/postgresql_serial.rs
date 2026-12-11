//! `adapters/postgresql/serial_test.rb`, the column rows (`pg-serial`). The schema-dump rows
//! are ported with `Db::dump_schema` over the one table.
use loco_orm::reflect::{DbColumn, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn column(m: &Mig, table: &str, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `@connection.create_table "postgresql_serials"` / `"postgresql_big_serials"`.
async fn serials(big: bool) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        let (table, seq) = if big {
            (
                "postgresql_big_serials",
                "nextval('postgresql_big_serials_id_seq')",
            )
        } else {
            ("postgresql_serials", "nextval('postgresql_serials_id_seq')")
        };
        s.create_table(table, |t| {
            t.id();
            if big {
                t.bigserial("seq");
                t.big_integer("serials_id").null().default_sql(seq);
            } else {
                t.serial("seq");
                t.integer("serials_id").null().default_sql(seq);
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__serial__test_serial_column() {
    if rails_skipped() {
        return;
    }
    let m = serials(false).await;
    let c = column(&m, "postgresql_serials", "seq").await;
    check("L25", &Sym::new(rails_type(c.ty)));
    check("L26", &c.sql_type);
    check("L27", &c.serial);
}

#[tokio::test]
async fn adapters__postgresql__serial__test_not_serial_column() {
    if rails_skipped() {
        return;
    }
    let m = serials(false).await;
    let c = column(&m, "postgresql_serials", "serials_id").await;
    check("L32", &Sym::new(rails_type(c.ty)));
    check("L33", &c.sql_type);
    check("L34", &!c.serial);
}

#[tokio::test]
async fn adapters__postgresql__serial__test_bigserial_column() {
    if rails_skipped() {
        return;
    }
    let m = serials(true).await;
    let c = column(&m, "postgresql_big_serials", "seq").await;
    check("L67", &Sym::new(rails_type(c.ty)));
    check("L68", &c.sql_type);
    check("L69", &c.serial);
}

#[tokio::test]
async fn adapters__postgresql__serial__test_not_bigserial_column() {
    if rails_skipped() {
        return;
    }
    let m = serials(true).await;
    let c = column(&m, "postgresql_big_serials", "serials_id").await;
    check("L74", &Sym::new(rails_type(c.ty)));
    check("L75", &c.sql_type);
    check("L76", &!c.serial);
}

/// `columns.each { |column| assert_equal :integer, column.type; assert_predicate column, :serial? }`
/// over `table`, whose every column is a serial one (the `id` is a `bigserial` too).
async fn every_column_is_serial(m: &Mig, table: &str, type_line: &str, serial_line: &str) {
    let columns = m
        .db()
        .schema()
        .columns(table)
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"));
    for (i, c) in columns.iter().enumerate() {
        check(&format!("{type_line}#{i}"), &Sym::new(rails_type(c.ty)));
        check(&format!("{serial_line}#{i}"), &c.serial);
    }
}

#[tokio::test]
async fn adapters__postgresql__serial__test_serial_columns() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force("foo_bar", |t| {
            t.serial("baz_id");
        });
        s.create_table_force("foo", |t| {
            t.serial("bar_id");
            t.bigserial("bar_baz_id");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    every_column_is_serial(&m, "foo", "L113", "L114").await;
}

#[tokio::test]
async fn adapters__postgresql__serial__test_serial_columns_2() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force(
            "long_table_name_to_test_sequence_name_detection_for_serial_cols",
            |t| {
                t.serial("seq");
                t.bigserial("bigseq");
            },
        );
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    every_column_is_serial(
        &m,
        "long_table_name_to_test_sequence_name_detection_for_serial_cols",
        "L144",
        "L145",
    )
    .await;
}

/// `dump_table_schema table`.
async fn dump_table(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let m = serials(false).await;
    check_match(
        "L39",
        &dump_table(&m, "postgresql_serials").await,
        r#"t\.serial\("seq"\);"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_not_serial() {
    if rails_skipped() {
        return;
    }
    let m = serials(false).await;
    check_match(
        "L44",
        &dump_table(&m, "postgresql_serials").await,
        r#"t\.integer\("serials_id"\)\.null\(\)\.default_sql\("nextval\('postgresql_serials_id_seq'::regclass\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_shorthand_2() {
    if rails_skipped() {
        return;
    }
    let m = serials(true).await;
    check_match(
        "L81",
        &dump_table(&m, "postgresql_big_serials").await,
        r#"t\.bigserial\("seq"\);"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_not_bigserial() {
    if rails_skipped() {
        return;
    }
    let m = serials(true).await;
    check_match(
        "L86",
        &dump_table(&m, "postgresql_big_serials").await,
        r#"t\.big_integer\("serials_id"\)\.null\(\)\.default_sql\("nextval\('postgresql_big_serials_id_seq'::regclass\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_collided_sequence_name() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force("foo_bar", |t| {
            t.serial("baz_id");
        });
        s.create_table_force("foo", |t| {
            t.serial("bar_id");
            t.bigserial("bar_baz_id");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let out = dump_table(&m, "foo").await;
    check_match("L120", &out, r#"t\.serial\("bar_id"\);"#);
    check_match("L121", &out, r#"t\.bigserial\("bar_baz_id"\);"#);
}

#[tokio::test]
async fn adapters__postgresql__serial__test_schema_dump_with_long_table_name() {
    if rails_skipped() {
        return;
    }
    let table = "long_table_name_to_test_sequence_name_detection_for_serial_cols";
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force(
            "long_table_name_to_test_sequence_name_detection_for_serial_cols",
            |t| {
                t.serial("seq");
                t.bigserial("bigseq");
            },
        );
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let out = dump_table(&m, table).await;
    check_match(
        "L151",
        &out,
        r#"create_table\("long_table_name_to_test_sequence_name_detection_for_serial_cols""#,
    );
    check_match("L152", &out, r#"t\.serial\("seq"\);"#);
    check_match("L153", &out, r#"t\.bigserial\("bigseq"\);"#);
}
