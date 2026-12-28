//! `adapters/postgresql/virtual_column_test.rb` (`generated-columns`): a generated column is
//! read, never written, reflects as virtual, can be added by `change_table`, and does not make
//! a regular column of another table skip inserts. The rows for PostgreSQL 18's
//! `stored: false` columns are defined only when the server is 18 or later: they were recorded on
//! PostgreSQL 18 (D3770) and run on that server (`Mig::pg18`, `ORM_PG18_URL`, D3771).
use loco_orm::migrate::Schema;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::{DbColumn, Reflect};
use loco_orm_conformance::mig::{rails_column, Mig};
use loco_orm_conformance::oracle::{
    check_held, check_holds, check_passes, pg18_missing, rails_skipped, Dialect,
};
use loco_orm_conformance::prelude::*;

#[model(table_name = "virtual_columns")]
pub struct VirtualColumn {
    pub id: i64,
    pub name: Option<String>,
    pub column1: Option<i32>,
    #[column(generated)]
    pub upper_name: Option<String>,
    #[column(generated)]
    pub name_length: Option<i32>,
}

/// `VirtualColumn` after `reset_column_information`, with the column `test_change_table` adds.
#[model(table_name = "virtual_columns")]
pub struct WithLowerName {
    pub id: i64,
    #[column(generated)]
    pub lower_name: Option<String>,
}

/// The same with the column `test_change_table_as_stored_false` adds.
#[model(table_name = "virtual_columns")]
pub struct WithReversedName {
    pub id: i64,
    #[column(generated)]
    pub reversed_name: Option<String>,
}

/// The same with the column `test_change_table_without_stored_option` adds.
#[model(table_name = "virtual_columns")]
pub struct WithAsciiName {
    pub id: i64,
    #[column(generated)]
    pub ascii_name: Option<String>,
}

#[model(table_name = "regular_columns")]
pub struct RegularColumn {
    pub id: i64,
    pub name: Option<String>,
}

/// `setup` (the PostgreSQL 16 shape: every virtual column is stored).
fn create(s: &mut Schema) {
    create_shape(s, false);
}

/// `setup`; on PostgreSQL 18 (`pg18`) it adds `column3` (`stored: false`) and `column4` (no
/// `stored:`), both `VIRTUAL`.
fn create_shape(s: &mut Schema, pg18: bool) {
    s.create_table("virtual_columns", |t| {
        t.id();
        t.string("name").null();
        t.string("upper_name").null().generated("UPPER(name)");
        t.integer("name_length").null().generated("LENGTH(name)");
        t.integer("name_octet_length")
            .null()
            .generated("OCTET_LENGTH(name)");
        t.integer("column1").null();
        t.integer("column2").null().generated("column1 + 1");
        if pg18 {
            t.integer("column3").null().virtual_as("column1 + 2");
            t.integer("column4").null().virtual_as("column1 + 3");
        }
    });
}

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(create)
        .await
        .unwrap_or_else(|e| panic!("setup: {e}"));
    VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("VirtualColumn.create: {e}"));
    m
}

/// `setup` on the PostgreSQL 18 server.
async fn setup_pg18() -> Mig {
    let mut m = Mig::pg18().await;
    m.apply(|s| create_shape(s, true))
        .await
        .unwrap_or_else(|e| panic!("setup: {e}"));
    VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("VirtualColumn.create: {e}"));
    m
}

/// `change_table :virtual_columns { t.virtual name, type: :string, as: sql[, stored: false] }`,
/// then Rails' three assertions: the column is virtual, not stored, and reads `expected`.
async fn change_table_virtual<M>(
    name: &'static str,
    sql: &'static str,
    keys: [&str; 3],
    read: impl FnOnce(M) -> Option<String>,
) where
    M: Model,
    M::DefaultLoads: loco_orm::load::LoadSet<M, Output = M>,
{
    let mut m = setup_pg18().await;
    m.apply(move |s| {
        s.change_table("virtual_columns", |t| {
            t.string(name).null().virtual_as(sql);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let col = column(&m, "virtual_columns", name).await;
    // `assert_predicate column, :virtual?`
    check(keys[0], &col.generated.is_some());
    // `assert_not_predicate column, :virtual_stored?`: PostgreSQL's `attgenerated` is `v`.
    check_passes(keys[1], col.generated_virtual);
    let taken = M::query().take().on(m.db()).await.unwrap();
    check(keys[2], &read(taken.unwrap()));
}

async fn column(m: &Mig, table: &str, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_virtual_column_with_full_inserts() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `partial_inserts = false`: every writable column is named, the generated ones are not.
    let made = VirtualColumn::new()
        .set(VirtualColumn::name, Some("Rails".to_owned()))
        .set(VirtualColumn::column1, None)
        .create()
        .on(m.db())
        .await;
    check_holds("L34", made.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_virtual_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check(
        "L48",
        &column(&m, "virtual_columns", "upper_name")
            .await
            .generated
            .is_some(),
    );
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L49", &taken.unwrap().upper_name);
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_stored_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check(
        "L54",
        &column(&m, "virtual_columns", "name_length")
            .await
            .generated
            .is_some(),
    );
    // `virtual_stored?` is asserted only on PostgreSQL 18 or later.
    let taken = VirtualColumn::query().take().on(m.db()).await.unwrap();
    check("L56", &taken.unwrap().name_length);
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_change_table() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table("virtual_columns", |t| {
            t.string("lower_name").null().generated("LOWER(name)");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    check(
        "L65",
        &column(&m, "virtual_columns", "lower_name")
            .await
            .generated
            .is_some(),
    );
    let taken = WithLowerName::query().take().on(m.db()).await.unwrap();
    check("L67", &taken.unwrap().lower_name);
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_non_persisted_column() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    // PostgreSQL before 18 has no VIRTUAL generated columns: the migration is refused.
    let r = m
        .apply(|s| {
            s.change_table("virtual_columns", |t| {
                t.string("invalid_definition")
                    .null()
                    .virtual_as("LOWER(name)");
            });
        })
        .await;
    check_err("L100", &r);
    let message = "PostgreSQL versions before 18 do not support VIRTUAL (not persisted) generated columns.\nSpecify 'stored: true' option for 'invalid_definition'\n";
    check_held(
        "L100#0",
        &["assert_raises"],
        r.unwrap_err().to_string().contains(message),
    );
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_virtual_column_does_not_deduplicate_with_regular_column(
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
    check("L138", &virtual_col.generated.is_some());
    // `assert_not_predicate regular_col, :virtual?`
    check("L139", &regular_col.generated.is_none());
    // `assert_not_equal regular_col, virtual_col`.
    // An equal pair reads as no column at all.
    let (regular, second) = (
        rails_column(Dialect::Postgres, &regular_col),
        rails_column(Dialect::Postgres, &virtual_col),
    );
    check("L140", &(regular != second).then_some(second));
    // The regular column is not excluded from inserts.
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
    check("L145", &record.name);
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_build_fixture_sql() {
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
        "L122",
        &i64::try_from(fixtures.labels::<VirtualColumn>().len()).unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_change_table_as_stored_false() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    change_table_virtual(
        "reversed_name",
        "REVERSE(name)",
        ["L77", "L78", "L79"],
        |row: WithReversedName| row.reversed_name,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_change_table_without_stored_option() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    // No `stored:` option: on PostgreSQL 18 Rails writes `VIRTUAL`, as `stored: false` does.
    change_table_virtual(
        "ascii_name",
        "ASCII(name)",
        ["L88", "L89", "L90"],
        |row: WithAsciiName| row.ascii_name,
    )
    .await;
}
