//! `adapters/sqlite3/virtual_column_test.rb` (`generated-columns`): stored and virtual
//! generated columns on SQLite, read back, added by `change_table`, and a regular column of
//! another table not skipped on insert.
use loco_orm::migrate::Schema;
use loco_orm::prelude::*;
use loco_orm::reflect::{DbColumn, Reflect};
use loco_orm_conformance::mig::{rails_column, Mig};
use loco_orm_conformance::oracle::{check_holds, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

#[model(table_name = "virtual_columns")]
pub struct VirtualColumn {
    pub id: i64,
    pub name: Option<String>,
    pub column1: Option<i32>,
    #[column(generated)]
    pub upper_name: Option<String>,
    #[column(generated)]
    pub lower_name: Option<String>,
    #[column(generated)]
    pub octet_name: Option<i32>,
    #[column(generated)]
    pub mutated_name: Option<String>,
}

/// `VirtualColumn` after `reset_column_information`, with the column a `change_table` test adds.
#[model(table_name = "virtual_columns")]
pub struct WithDecrColumn1 {
    pub id: i64,
    #[column(generated)]
    pub decr_column1: Option<i32>,
}

#[model(table_name = "virtual_columns")]
pub struct WithIncrColumn1 {
    pub id: i64,
    #[column(generated)]
    pub incr_column1: Option<i32>,
}

#[model(table_name = "virtual_columns")]
pub struct WithSqrColumn1 {
    pub id: i64,
    #[column(generated)]
    pub sqr_column1: Option<i32>,
}

#[model(table_name = "regular_columns")]
pub struct RegularColumn {
    pub id: i64,
    pub name: Option<String>,
}

/// `setup`.
fn create(s: &mut Schema) {
    s.create_table("virtual_columns", |t| {
        t.id();
        t.string("name").null();
        t.string("upper_name").null().generated("UPPER(name)");
        t.string("lower_name").null().virtual_as("LOWER(name)");
        t.integer("octet_name").null().virtual_as("LENGTH(name)");
        t.string("mutated_name")
            .null()
            .virtual_as("REPLACE(name, 'l', 'L')");
        t.integer("column1").null();
    });
}

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(create)
        .await
        .unwrap_or_else(|e| panic!("setup: {e}"));
    VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .set(VirtualColumn::column1, Some(10))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("VirtualColumn.create: {e}"));
    m
}

async fn column(m: &Mig, table: &str, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `column.virtual?`.
const fn is_virtual(c: &DbColumn) -> bool {
    c.generated.is_some()
}

/// `column.virtual_stored?`: generated, and not computed on read.
const fn is_stored(c: &DbColumn) -> bool {
    c.generated.is_some() && !c.generated_virtual
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_virtual_column_with_full_inserts() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let made = VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .set(VirtualColumn::column1, None)
        .create()
        .on(m.db())
        .await;
    check_holds("L34", made.is_ok());
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_stored_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let c = column(&m, "virtual_columns", "upper_name").await;
    check("L43", &is_virtual(&c));
    check("L44", &is_stored(&c));
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L45", &taken.unwrap().upper_name);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_explicit_virtual_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let c = column(&m, "virtual_columns", "lower_name").await;
    check("L50", &is_virtual(&c));
    check("L51", &!is_stored(&c));
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L52", &taken.unwrap().lower_name);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_implicit_virtual_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let c = column(&m, "virtual_columns", "octet_name").await;
    check("L57", &is_virtual(&c));
    check("L58", &!is_stored(&c));
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L59", &taken.unwrap().octet_name);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_virtual_column_with_comma_in_definition() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let c = column(&m, "virtual_columns", "mutated_name").await;
    check("L64", &is_virtual(&c));
    check("L65", &!is_stored(&c));
    // `column.default_function`: the generated expression.
    check("L66", &c.generated);
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L67", &taken.unwrap().mutated_name);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_change_table_with_stored_generated_column() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("virtual_columns", |t| {
            t.integer("decr_column1").null().generated("column1 - 1");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let c = column(&m, "virtual_columns", "decr_column1").await;
    check("L76", &is_virtual(&c));
    check("L77", &is_stored(&c));
    let taken = WithDecrColumn1::query().take().on(m.db()).await.unwrap();
    check("L78", &taken.unwrap().decr_column1);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_change_table_with_explicit_virtual_generated_column(
) {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("virtual_columns", |t| {
            t.integer("incr_column1").null().virtual_as("column1 + 1");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let c = column(&m, "virtual_columns", "incr_column1").await;
    check("L87", &is_virtual(&c));
    check("L88", &!is_stored(&c));
    let taken = WithIncrColumn1::query().take().on(m.db()).await.unwrap();
    check("L89", &taken.unwrap().incr_column1);
}

#[tokio::test]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the parsed float is a small whole number"
)]
async fn adapters__sqlite3__virtual_column__test_change_table_with_implicit_virtual_generated_column(
) {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("virtual_columns", |t| {
            // Rails: `pow(column1, 2)`; the bundled SQLite is built without math functions.
            t.integer("sqr_column1")
                .null()
                .virtual_as("column1 * column1");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let c = column(&m, "virtual_columns", "sqr_column1").await;
    check("L98", &is_virtual(&c));
    check("L99", &!is_stored(&c));
    let taken = WithSqrColumn1::query().take().on(m.db()).await.unwrap();
    check("L100", &taken.unwrap().sqr_column1);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_virtual_column_does_not_deduplicate_with_regular_column(
) {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("regular_columns", |t| {
            t.id();
            t.string("name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create regular_columns: {e}"));
    let virtual_col = column(&m, "virtual_columns", "upper_name").await;
    let regular_col = column(&m, "regular_columns", "name").await;
    check("L126", &is_virtual(&virtual_col));
    check("L127", &!is_virtual(&regular_col));
    // An equal pair reads as no column at all.
    let (regular, second) = (
        rails_column(Dialect::Sqlite, &regular_col),
        rails_column(Dialect::Sqlite, &virtual_col),
    );
    check("L128", &(regular != second).then_some(second));
    let record = RegularColumn::new()
        .set(RegularColumn::name, Some("hello".to_owned()))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let record = record
        .reload()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L133", &record.name);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_build_fixture_sql() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `ActiveRecord::FixtureSet.create_fixtures(FIXTURES_ROOT, :virtual_columns).first`: the
    // generated columns are left to the database.
    let fixtures = loco_orm::fixtures::Fixtures::new()
        .table_file::<VirtualColumn>(
            loco_orm_conformance::oracle::root().join("tests/fixture_files/virtual_columns.yml"),
        )
        .unwrap();
    fixtures.load().on(m.db()).await.unwrap();
    check(
        "L110",
        &i64::try_from(fixtures.labels::<VirtualColumn>().len()).unwrap(),
    );
}

#[tokio::test]
async fn adapters__sqlite3__virtual_column__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["virtual_columns"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    loco_orm_conformance::oracle::check_match(
        "L105",
        &out,
        r#"t\.string\("upper_name"\)[^\n]*\.generated\("UPPER\(name\)"\);$"#,
    );
}
