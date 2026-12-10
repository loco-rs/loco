//! `adapters/sqlite3/sqlite3_adapter_test.rb`, the schema-reflection rows (R10 was wrong: `db.schema()` is the
//! reader, D120). Rails' `with_example_table` creates `ex` (and a second table) on the scratch database and drops it
//! after. Recorded on SQLite only (`rails_skipped`). Queue 205, D2514.
use loco_orm::reflect::{DbColumn, DbDefault, DbIndex};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const EX: &str = "id integer PRIMARY KEY AUTOINCREMENT, number integer";

async fn table(m: &Mig, name: &str, definition: &str) {
    m.execute(&format!("CREATE TABLE {name} ({definition})"))
        .await
        .unwrap_or_else(|e| panic!("create {name}: {e}"));
}

async fn columns(m: &Mig, name: &str) -> Vec<DbColumn> {
    m.db().schema().columns(name).await.unwrap()
}

/// `@conn.primary_key("ex")`: the single key column, `None` for none.
async fn primary_key(m: &Mig, name: &str) -> Option<String> {
    m.db()
        .schema()
        .primary_key(name)
        .await
        .unwrap()
        .into_iter()
        .next()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_primary_key_returns_nil_for_no_pk() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(&m, "ex", "id int, data string").await;
    check("L124", &primary_key(&m, "ex").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_tables() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(&m, "ex", EX).await;
    check("L596", &m.db().schema().tables().await.unwrap());
    table(&m, "people", EX).await;
    let mut tables = m.db().schema().tables().await.unwrap();
    tables.sort();
    check("L598", &tables);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_columns() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(&m, "ex", EX).await;
    let mut cols = columns(&m, "ex").await;
    cols.sort_by(|a, b| a.name.cmp(&b.name));
    check("L627", &cols.len());
    check(
        "L628",
        &cols.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
    );
    check(
        "L629",
        &cols
            .iter()
            .map(|c| c.default.clone().map(default_text))
            .collect::<Vec<_>>(),
    );
    check("L630", &cols.iter().map(|c| c.null).collect::<Vec<_>>());
}

fn default_text(d: DbDefault) -> String {
    match d {
        DbDefault::Literal(s) | DbDefault::Expression(s) => s,
    }
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_columns_with_default() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(
        &m,
        "ex",
        "id integer PRIMARY KEY AUTOINCREMENT, number integer default 10",
    )
    .await;
    let column = columns(&m, "ex")
        .await
        .into_iter()
        .find(|c| c.name == "number")
        .unwrap();
    check("L639", &column.default.map(default_text));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_columns_with_not_null() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(
        &m,
        "ex",
        "id integer PRIMARY KEY AUTOINCREMENT, number integer not null",
    )
    .await;
    let column = columns(&m, "ex")
        .await
        .into_iter()
        .find(|c| c.name == "number")
        .unwrap();
    check("L646", &column.null);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_no_indexes() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(
        &m,
        "items",
        "id integer PRIMARY KEY AUTOINCREMENT, name varchar(255)",
    )
    .await;
    check(
        "L667",
        &m.db()
            .schema()
            .indexes("items")
            .await
            .unwrap()
            .into_iter()
            .map(|i| i.name)
            .collect::<Vec<_>>(),
    );
}

async fn index(m: &Mig, name: &str) -> DbIndex {
    m.db()
        .schema()
        .indexes("ex")
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no index {name}"))
}

/// The key as Rails prints it: plain columns, or the expression text.
fn key_text(i: &DbIndex) -> String {
    if i.expressions.is_empty() {
        i.columns.join(", ")
    } else {
        i.expressions.join(", ")
    }
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    table(&m, "ex", EX).await;
    m.apply(|s| {
        s.add_index("ex", "id").name("fun").unique();
    })
    .await
    .unwrap();
    let i = index(&m, "fun").await;
    check("L675", &i.table);
    check("L676", &i.unique);
    check("L677", &i.columns);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_non_unique_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    table(&m, "ex", EX).await;
    m.apply(|s| {
        s.add_index("ex", "id").name("fun");
    })
    .await
    .unwrap();
    check("L695", &index(&m, "fun").await.unique);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_compound_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    table(&m, "ex", EX).await;
    m.apply(|s| {
        s.add_index("ex", ["id", "number"]).name("fun");
    })
    .await
    .unwrap();
    let mut cols = index(&m, "fun").await.columns;
    cols.sort();
    check("L703", &cols);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(&m, "ex", EX).await;
    check("L815", &primary_key(&m, "ex").await);
    table(
        &m,
        "foos",
        "internet integer PRIMARY KEY AUTOINCREMENT, number integer not null",
    )
    .await;
    check("L817", &primary_key(&m, "foos").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_no_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(&m, "ex", "number integer not null").await;
    check("L824", &primary_key(&m, "ex").await);
}

/// Rails' `rowid` column flag: an `INTEGER PRIMARY KEY` is the table's rowid alias (any case, with or without
/// `AUTOINCREMENT`); `int`, and one column of a composite key, are not. loco-orm's `auto_increment` is that flag.
async fn rowid(m: &Mig, definition: &str, column: &str, table_name: &str) -> bool {
    table(m, table_name, definition).await;
    columns(m, table_name)
        .await
        .into_iter()
        .find(|c| c.name == column)
        .unwrap()
        .auto_increment
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_rowid_column() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L1117",
        &rowid(&m, "id_uppercase INTEGER PRIMARY KEY", "id_uppercase", "ex").await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_lowercase_rowid_column() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L1123",
        &rowid(&m, "id_lowercase integer PRIMARY KEY", "id_lowercase", "ex").await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_non_integer_column_returns_false_for_rowid() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L1129",
        &rowid(&m, "id_int_short int PRIMARY KEY", "id_int_short", "ex").await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_mixed_case_integer_column_returns_true_for_rowid()
{
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L1135",
        &rowid(
            &m,
            "id_mixed_case InTeGeR PRIMARY KEY",
            "id_mixed_case",
            "ex",
        )
        .await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_rowid_column_with_autoincrement_returns_true_for_rowid(
) {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    check(
        "L1141",
        &rowid(
            &m,
            "id_autoincrement integer PRIMARY KEY AUTOINCREMENT",
            "id_autoincrement",
            "ex",
        )
        .await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_integer_cpk_column_returns_false_for_rowid() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    table(
        &m,
        "cpk_table",
        "id integer, shop_id integer, PRIMARY KEY (shop_id, id)",
    )
    .await;
    check(
        "L1147",
        &columns(&m, "cpk_table")
            .await
            .iter()
            .any(|c| c.auto_increment),
    );
}
