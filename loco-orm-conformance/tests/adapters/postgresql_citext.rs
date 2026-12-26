//! `adapters/postgresql/citext_test.rb` (D2911): the `citext` column type.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::Citext;
use loco_orm::prelude::*;
use loco_orm::reflect::PgKind;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;
use serde_json::{json, Value};

#[model(table_name = "citexts")]
pub struct CitextRow {
    pub id: Id<CitextRow>,
    pub cival: Option<Citext>,
}

/// The same column under a case-insensitive uniqueness rule.
#[model(table_name = "citexts")]
pub struct UniqueCitextRow {
    pub id: Id<UniqueCitextRow>,
    #[validate(uniqueness(case_insensitive))]
    pub cival: Option<Citext>,
}

/// The extension is database-wide, so the tests of this file take turns with it.
static EXTENSION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Whether the database had `citext` installed (in `public`, for the other tests) before the test.
struct Table {
    m: Mig,
    was_installed: bool,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl std::ops::Deref for Table {
    type Target = Mig;
    fn deref(&self) -> &Mig {
        &self.m
    }
}

impl Table {
    /// The end of the test: put `citext` back where the other tests expect it.
    async fn restore(self) {
        let _ = self
            .m
            .execute("DROP EXTENSION IF EXISTS citext CASCADE")
            .await;
        if self.was_installed {
            self.m
                .execute("CREATE EXTENSION IF NOT EXISTS citext SCHEMA public")
                .await
                .unwrap_or_else(|e| panic!("restore citext: {e}"));
        }
    }
}

/// `setup`: `enable_extension!("citext")` and `create_table("citexts") { |t| t.citext "cival" }`.
///
/// The scratch schema is the whole search path, so `citext` has to be installed in it: an
/// installation in `public` is dropped first and put back by [`Table::restore`].
async fn with_table() -> Table {
    let turn = EXTENSION.lock().await;
    let mut m = Mig::new().await;
    let was_installed = m
        .db()
        .schema()
        .extension_enabled("citext")
        .await
        .unwrap_or(false);
    m.execute("DROP EXTENSION IF EXISTS citext CASCADE")
        .await
        .unwrap_or_else(|e| panic!("setup: {e}"));
    m.apply(|s| {
        s.enable_extension("citext");
        s.create_table("citexts", |t| {
            t.id();
            t.citext("cival").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    Table {
        m,
        was_installed,
        _turn: turn,
    }
}

/// `column.type`: the symbol Rails names a column's type by.
fn sym(c: &loco_orm::reflect::DbColumn) -> Value {
    match c.pg_kind() {
        Some(PgKind::Citext) => json!({"__sym": "citext"}),
        other => panic!("not citext: {other:?} ({})", c.sql_type),
    }
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_citext_enabled() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    check(
        "L28",
        &m.db().schema().extension_enabled("citext").await.unwrap(),
    );
    m.restore().await;
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let c = m
        .db()
        .schema()
        .column("citexts", "cival")
        .await
        .unwrap()
        .unwrap();
    check("L33", &sym(&c));
    check("L34", &c.sql_type);
    // `assert_not_predicate column, :array?` and `type.binary?`
    check("L35", &!c.array);
    check(
        "L38",
        &!matches!(c.ty, loco_orm::reflect::DbColumnType::Blob),
    );
    m.restore().await;
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_change_table_supports_json() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.m.apply(|s| {
        s.change_table("citexts", |t| {
            t.citext("username").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let c = m
        .db()
        .schema()
        .column("citexts", "username")
        .await
        .unwrap()
        .unwrap();
    check("L48", &sym(&c));
    m.restore().await;
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_write() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    CitextRow::new()
        .set(CitextRow::cival, Some(Citext::new("Some CI Text")))
        .create()
        .on(m.db())
        .await
        .unwrap();
    let first = CitextRow::query()
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L60", &first.cival.as_ref().map(Citext::as_str));
    let updated = first
        .change()
        .set(CitextRow::cival, Some(Citext::new("Some NEW CI Text")))
        .update()
        .on(m.db())
        .await
        .unwrap();
    let again = CitextRow::find(updated.id).on(m.db()).await.unwrap();
    check("L65", &again.cival.as_ref().map(Citext::as_str));
    m.restore().await;
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_select_case_insensitive() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    loco_orm::raw::execute("insert into citexts (cival) values('Cased Text')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let x = CitextRow::filter(CitextRow::cival.eq(Citext::new("cased text")))
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L71", &x.cival.as_ref().map(Citext::as_str));
    m.restore().await;
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn adapters__postgresql__citext__test_case_insensitiveness() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // `case_insensitive_comparison(attr, nil)` is the comparison of a case-insensitive uniqueness rule: over a citext column
    // it has no `lower(..)`, for no value (as Rails asks) and for a text.
    m.db().on_statement(loco_orm_conformance::sql::record);
    let mut sent = String::new();
    for cival in [None, Some(Citext::from("Some CI Text"))] {
        let draft = UniqueCitextRow::new().set(UniqueCitextRow::cival, cival);
        let (valid, sql) = capture(draft.validate_with().on(m.db())).await;
        valid.unwrap_or_else(|e| panic!("valid: {e}"));
        for statement in &sql.statements {
            sent.push_str(statement);
            sent.push('\n');
        }
    }
    let asked = sent.contains(r#""citexts"."cival" IS NULL"#) && sent.contains(r#""cival" = "#);
    check_match(
        "L77",
        if asked { &sent } else { "lower: no query" },
        "(?i)lower",
    );
    m.restore().await;
}
