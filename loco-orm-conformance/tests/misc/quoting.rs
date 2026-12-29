//! `quoting_test.rb`, `reserved_word_test.rb`, `mixin_test.rb`, `statement_invalid_test.rb`,
//! `modules_test.rb`, `core_test.rb` (D255).
//!
//! `quoting_test` asserts the strings of Rails' abstract `Quoting` module (`quoted_true` is
//! `"TRUE"`, `quote_string("\\")` is `"\\\\"`). loco-orm has no such module: values are binds,
//! and the inline text of a literal is the dialect's own (`1` for a boolean on SQLite), so
//! its port rows are `na` (reported); only the probes that Rust rejects at compile time
//! (`tests/ui/misc_quoting__*.rs`) belong here.
use loco_orm::Model;
use loco_orm_conformance::ar::assoc::bm_b::{
    InModule, Mixin, ModAccount, ModClient, ModContact, ModDeveloper, ModFirm, ModProject,
    RwDistinct, RwGroup, RwSelect, RwValues, ShopCollection, ShopProduct, UnstampedMixin,
};
use loco_orm_conformance::ar::assoc::sr;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{
    check_holds, check_instants, check_quoted_instant, check_relation_sql, check_today, known_gap,
    unchecked, Dialect, Dialect as TestDialect, Instants,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use loco_orm_conformance::sql::capture;

// ---- quoting_test.rb ----------------------------------------------------------------------
//
// Rails asserts the strings of the abstract `Quoting` module. loco-orm writes a value into SQL
// in one place, `render::ddl::literal`, and shows it through `Select::to_sql_inline`, so each
// row renders its value as the one expression of `SELECT <value> FROM "topics"` and cuts the
// literal out. The abstract `quote_column_name` / `quote_table_name` raise `NotImplementedError`
// and are `na` in the manifest.

/// `quote(value)`: the literal loco-orm writes for `value` on this run's dialect.
fn quoted<T: loco_orm::types::SqlType>(db: &loco_orm::Db, value: T) -> String {
    let sql = loco_orm_conformance::models::Topic::query()
        .select(loco_orm::sql::val(value))
        .to_sql_inline(db.dialect())
        .unwrap_or_else(|e| panic!("to_sql_inline: {e}"));
    sql.strip_prefix("SELECT ")
        .and_then(|s| s.strip_suffix(" FROM \"topics\""))
        .unwrap_or(&sql)
        .to_owned()
}

/// `quoted_date(value)`: the literal without its quotes. SQLite writes Rails' text; PostgreSQL writes an instant with its
/// microseconds and the offset `+00`, which are taken off only when they are exactly those.
fn stamp_text(db: &loco_orm::Db, literal: &str, micros: bool) -> String {
    let bare = literal
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
        .unwrap_or(literal);
    let extra = if micros { "+00" } else { ".000000+00" };
    match db.dialect() {
        loco_orm::Dialect::Postgres => bare.strip_suffix(extra).unwrap_or(literal).to_owned(),
        _ => bare.to_owned(),
    }
}

/// A recorded time of day as an instant of today.
fn today_at(time: &str) -> loco_orm::Timestamp {
    let time = chrono::NaiveTime::parse_from_str(time, "%H:%M:%S").unwrap_or_default();
    chrono::Utc::now().date_naive().and_time(time).and_utc()
}

/// A literal without its two quotes, nothing cut.
fn bare(literal: &str) -> String {
    literal
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
        .unwrap_or(literal)
        .to_owned()
}

#[tokio::test]
async fn quoting__test_quote_nil() {
    let cx = Cx::new(&[]).await;
    // `quote(nil)`: a typed NULL expression, written as the literal `NULL`.
    let sql = loco_orm_conformance::models::Topic::query()
        .select(loco_orm::sql::null::<i64>())
        .to_sql_inline(cx.db().dialect())
        .unwrap_or_else(|e| panic!("to_sql_inline: {e}"));
    let literal = sql
        .strip_prefix("SELECT ")
        .and_then(|s| s.strip_suffix(" FROM \"topics\""))
        .unwrap_or(&sql);
    check("L138", literal);
}

#[tokio::test]
async fn quoting__test_quote_float() {
    let cx = Cx::new(&[]).await;
    check("L151", &quoted(cx.db(), 1.2_f64));
}

#[tokio::test]
async fn quoting__test_quote_integer() {
    let cx = Cx::new(&[]).await;
    check("L156", &quoted(cx.db(), 1_i32));
}

#[tokio::test]
async fn quoting__test_quote_bignum() {
    // `1 << 100` is past the 96 bits of `Decimal`: an `i128` binds as a wide `numeric` (D404).
    let cx = Cx::new(&[]).await;
    check("L161", &quoted(cx.db(), 1_i128 << 100));
}

#[tokio::test]
async fn quoting__test_quote_bigdecimal() {
    // `BigDecimal(1 << 100)` quotes as `to_s("F")`, `..376.0`. A `Numeric` is its decimal text and an integral one is
    // written without the `.0`, as the integer of the test above is.
    if known_gap(TestDialect::Sqlite, "integral-decimal-literal")
        || known_gap(TestDialect::Postgres, "integral-decimal-literal")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let big = loco_orm::types::Numeric::parse(&(1_i128 << 100).to_string())
        .unwrap_or_else(|e| panic!("{e}"));
    check("L166", &quoted(cx.db(), big));
}

#[tokio::test]
async fn quoting__test_quoted_date() {
    let cx = Cx::new(&[]).await;
    // `Date.today.to_fs(:db)`: the trace holds the day it was recorded, so it is today's date.
    let today = cx.db().now().date_naive();
    check_today("L56", &bare(&quoted(cx.db(), today)), today);
}

#[tokio::test]
async fn quoting__test_quoted_timestamp_utc() {
    let cx = Cx::new(&[]).await;
    // The recorded instant (`t.getutc.to_fs(:db)`) is written back through loco-orm's quoting.
    let db = cx.db();
    check_quoted_instant("L62", |rec| {
        let t = chrono::NaiveDateTime::parse_from_str(rec, "%Y-%m-%d %H:%M:%S")
            .unwrap_or_default()
            .and_utc();
        stamp_text(db, &quoted(db, t), false)
    });
}

#[tokio::test]
async fn quoting__test_quoted_time_utc() {
    let _cx = Cx::new(&[]).await;
    check_quoted_instant("L80", |rec| {
        loco_orm::raw::quoting::quoted_time(&today_at(rec), loco_orm::exec::DefaultTimezone::Utc)
    });
}

#[tokio::test]
async fn quoting__test_quoted_time_dst_utc() {
    // `Time.new(2000, 7, 1, 0, 0, 0, "+04:30")`: the time of day of the instant in UTC, whatever the zone of the process.
    let _cx = Cx::in_zone(&[], "America/New_York").await;
    let offset = chrono::FixedOffset::east_opt(4 * 3600 + 1800).unwrap_or_else(|| panic!("offset"));
    let t = chrono::TimeZone::with_ymd_and_hms(&offset, 2000, 7, 1, 0, 0, 0)
        .single()
        .unwrap_or_else(|| panic!("time"));
    check(
        "L103",
        &loco_orm::raw::quoting::quoted_time(&t, loco_orm::exec::DefaultTimezone::Utc),
    );
}

#[tokio::test]
async fn quoting__test_quoted_datetime_utc() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    // An instant given with another offset is written in UTC.
    let kabul = chrono::FixedOffset::east_opt(4 * 3600 + 1800).unwrap_or_else(|| panic!("offset"));
    check_quoted_instant("L124", |rec| {
        let t = chrono::NaiveDateTime::parse_from_str(rec, "%Y-%m-%d %H:%M:%S")
            .unwrap_or_default()
            .and_utc()
            .with_timezone(&kabul);
        stamp_text(db, &quoted(db, t.to_utc()), false)
    });
}

#[tokio::test]
async fn quoting__test_quoted_datetime_local() {
    // The recorder's process zone is UTC, where the local wall time of an instant is the instant's own.
    let cx = Cx::in_zone(&[], "UTC").await;
    let db = cx.db();
    check_quoted_instant("L133", |rec| {
        let t = chrono::NaiveDateTime::parse_from_str(rec, "%Y-%m-%d %H:%M:%S")
            .unwrap_or_default()
            .and_utc();
        bare(&quoted_local(db, t))
    });
}

#[tokio::test]
async fn quoting__test_type_cast_date() {
    use loco_orm::types::Bind;
    let cx = Cx::new(&[]).await;
    // Rails casts a date to its text. Here the driver takes the date itself, so what is checked is that `type_cast`
    // leaves the value whose text is Rails' (today's, as the trace holds the recording day).
    let dialect = cx.db().dialect();
    let today = cx.db().now().date_naive();
    let cast = loco_orm::raw::quoting::type_cast(Bind::Date(today), dialect);
    let text = loco_orm::raw::quoting::quote(&cast, dialect).unwrap_or_else(|e| panic!("{e}"));
    check_today("L221", &bare(&text), today);
}

#[tokio::test]
async fn quoting__test_type_cast_time() {
    use loco_orm::types::Bind;
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    // As the date above: the driver takes the instant, and its text is Rails'.
    check_quoted_instant("L231", |rec| {
        let t = chrono::NaiveDateTime::parse_from_str(rec, "%Y-%m-%d %H:%M:%S%.f")
            .unwrap_or_default()
            .and_utc();
        let cast = loco_orm::raw::quoting::type_cast(Bind::Timestamp(t), db.dialect());
        let text = loco_orm::raw::quoting::quote(&cast, db.dialect());
        stamp_text(db, &text.unwrap_or_else(|e| panic!("{e}")), true)
    });
}

// The rows that were `na(R04)` (unit XN, D3302): `type_cast` of a value of each plain kind. A
// symbol is text here; `nil` is a typed NULL.
fn bind_i64(b: &loco_orm::types::Bind) -> i64 {
    match b {
        loco_orm::types::Bind::I64(v) => *v,
        other => panic!("not an integer: {other:?}"),
    }
}

fn bind_f64(b: &loco_orm::types::Bind) -> f64 {
    match b {
        loco_orm::types::Bind::F64(v) => *v,
        other => panic!("not a float: {other:?}"),
    }
}

#[tokio::test]
async fn quoting__test_type_cast_symbol() {
    use loco_orm::types::Bind;
    let cx = Cx::new(&[]).await;
    match loco_orm::raw::quoting::type_cast(Bind::Text("foo".into()), cx.db().dialect()) {
        Bind::Text(text) => check("L211", &text),
        other => panic!("not text: {other:?}"),
    }
}

#[tokio::test]
async fn quoting__test_type_cast_numeric() {
    use loco_orm::types::Bind;
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    check(
        "L235",
        &bind_i64(&loco_orm::raw::quoting::type_cast(Bind::I64(10), dialect)),
    );
    check(
        "L236",
        &bind_f64(&loco_orm::raw::quoting::type_cast(Bind::F64(2.2), dialect)),
    );
}

#[tokio::test]
async fn quoting__test_type_cast_nil() {
    use loco_orm::types::Bind;
    let cx = Cx::new(&[]).await;
    let cast = loco_orm::raw::quoting::type_cast(
        Bind::Null(loco_orm::types::LogicalType::Text),
        cx.db().dialect(),
    );
    // `assert_nil`: the answer is nothing when the bind is NULL.
    check("L240", &(!matches!(cast, Bind::Null(_))).then_some(true));
}

// ---- mixin_test.rb ---------------------------------------------------------------------------

const MIXIN_FIXTURES: &[&str] = &["mixins"];

/// `travel_to Time.now`: the clock every stamp of the test reads.
fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

fn stamp(at: Option<NaiveDateTime>) -> NaiveDateTime {
    at.unwrap_or_default()
}

// `Mixin.new` before `save` (L18, L19, L34, L35, L55) is the draft: `attribute` reads what it holds.

#[tokio::test]
async fn mixin__test_update() {
    let cx = Cx::at(MIXIN_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let new = Mixin::new();
    check("L18", &new.attribute(Mixin::updated_at));
    check("L19", &new.attribute(Mixin::created_at));
    let created = new.create().on(&tx).await;
    let stamped = Mixin::find(created.unwrap().id).on(&tx).await.unwrap();
    let time_now = now().naive_utc();
    check_instants("L21", Instants::Equal, time_now, stamp(stamped.updated_at));
    check_instants("L22", Instants::Equal, time_now, stamp(stamped.created_at));
}

#[tokio::test]
async fn mixin__test_create() {
    let cx = Cx::at(MIXIN_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let created = Mixin::new().create().on(&tx).await;
    let obj = Mixin::find(created.unwrap().id).on(&tx).await.unwrap();
    let time_now = now().naive_utc();
    check_instants("L27", Instants::Equal, time_now, stamp(obj.updated_at));
    check_instants("L28", Instants::Equal, time_now, stamp(obj.created_at));
}

#[tokio::test]
async fn mixin__test_many_updates() {
    // `travel_to Time.now` then `travel 5.minutes`: the clock stands still at the start, so
    // each stamp is checked against it (L37, L38) and, after the travel, against start + 5 min (L46).
    let cx = Cx::frozen_travelling(MIXIN_FIXTURES).await;
    let tx = cx.tx().await;
    let start = cx.db().now().naive_utc();
    let new = Mixin::new();
    check("L34", &new.attribute(Mixin::updated_at));
    check("L35", &new.attribute(Mixin::created_at));
    let created = new.create().on(&tx).await;
    let stamped = Mixin::find(created.unwrap().id).on(&tx).await.unwrap();
    check_instants("L37", Instants::Equal, start, stamp(stamped.updated_at));
    check_instants("L38", Instants::Equal, start, stamp(stamped.created_at));
    let old_updated_at = stamp(stamped.updated_at);
    cx.travel(chrono::Duration::minutes(5));
    // `stamped.lft_will_change!; stamped.save`
    let saved = stamped
        .change()
        .will_change(Mixin::lft)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = Mixin::find(saved.id).on(&tx).await.unwrap();
    check_instants(
        "L46",
        Instants::Equal,
        start + chrono::Duration::minutes(5),
        stamp(after.updated_at),
    );
    check_instants(
        "L47",
        Instants::Equal,
        old_updated_at,
        stamp(after.created_at),
    );
}

#[tokio::test]
async fn mixin__test_create_turned_off() {
    let cx = Cx::at(MIXIN_FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `Mixin.record_timestamps = false`: the model that leaves its stamps alone.
    let new = UnstampedMixin::new();
    check("L55", &new.attribute(UnstampedMixin::updated_at));
    let created = new.create().on(&tx).await;
    let mixin = UnstampedMixin::find(created.unwrap().id)
        .on(&tx)
        .await
        .unwrap();
    // The statement is Rails' `INSERT .. DEFAULT VALUES RETURNING "id"` followed by loco-orm's
    // own `RETURNING` of every column: no closed-list equivalence covers that tail, so the SQL
    // of L57 is not compared here; the value is.
    check("L57", &mixin.updated_at);
}

// ---- reserved_word_test.rb ------------------------------------------------------------------

/// `setup`: `select`, `distinct`, `distinct_select`, `group` and `values` (keyed by `as`).
async fn reserved() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("select", |t| {
            t.id();
        });
        s.create_table("distinct", |t| {
            t.id();
        });
        s.create_table("distinct_select", |t| {
            t.bigint("distinct_id").null().index();
            t.bigint("select_id").null().index();
        });
        s.create_table("group", |t| {
            t.id();
            t.string("order").null();
            t.bigint("select_id").null().index();
        });
        s.create_table("values", |t| {
            t.bigint("as");
            t.primary_key(["as"]);
            t.bigint("group_id").null().index();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `create_test_fixtures`: the `fixtures/reserved_words/*.yml` rows of each named table.
async fn reserved_fixtures(m: &Mig, names: &[&str]) {
    for name in names {
        let sql = match *name {
            "select" => r#"INSERT INTO "select" (id) VALUES (1), (2), (3)"#,
            "distinct" => r#"INSERT INTO "distinct" (id) VALUES (1), (2)"#,
            "distinct_select" => {
                r#"INSERT INTO "distinct_select" (distinct_id, select_id) VALUES (1, 1), (1, 2), (2, 3)"#
            }
            "group" => {
                r#"INSERT INTO "group" (id, select_id, "order") VALUES (1, 1, 'x'), (2, 2, 'y'), (3, 2, 'z')"#
            }
            "values" => r#"INSERT INTO "values" ("as", group_id) VALUES (1, 2), (2, 1)"#,
            other => panic!("no reserved-word fixture {other}"),
        };
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("fixture {name}: {e}"));
    }
}

#[tokio::test]
async fn reserved_word__test_create_tables() {
    let mut m = reserved().await;
    let before = m.db().schema().table_exists("order").await.unwrap();
    check("L57", &before);
    m.apply(|s| {
        s.create_table("order", |t| {
            t.id();
            t.string("group").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let after = m.db().schema().table_exists("order").await.unwrap();
    check("L63", &after);
}

#[tokio::test]
async fn reserved_word__test_rename_tables() {
    let mut m = reserved().await;
    // `assert_nothing_raised { rename_table(:group, :order) }`: Rails records the adapter's
    // list of `IndexDefinition`s as an opaque value, so the assertion is "nothing raised".
    let renamed = m.apply(|s| s.rename_table("group", "order")).await;
    check_holds("L67", renamed.is_ok());
}

#[tokio::test]
async fn reserved_word__test_change_columns() {
    let mut m = reserved().await;
    // Each of the three `assert_nothing_raised` blocks (L71, L72, L73) is one step that must
    // succeed on the reserved names `group` / `order` / `values`.
    let default = m
        .apply(|s| {
            s.change_column_default(
                "group",
                "order",
                loco_orm::migrate::DefaultValue::none(),
                "whatever",
            );
        })
        .await;
    check_holds("L71", default.is_ok());
    let column = m
        .apply(|s| {
            s.change_column("group", "order", |c| {
                c.text().null();
            });
        })
        .await;
    check_holds("L72", column.is_ok());
    let renamed = m
        .apply(|s| s.rename_column("group", "order", "values"))
        .await;
    check_holds("L73", renamed.is_ok());
}

#[tokio::test]
async fn reserved_word__test_introspect() {
    let m = reserved().await;
    let mut columns: Vec<String> = m
        .db()
        .schema()
        .columns("group")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    columns.sort();
    check("L77", &columns);
    let mut indexes: Vec<String> = m
        .db()
        .schema()
        .indexes("group")
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    indexes.sort();
    check("L78", &indexes);
}

#[tokio::test]
async fn reserved_word__test_activerecord_model() {
    let m = reserved().await;
    let db = m.db();
    let x = RwGroup::new()
        .set(RwGroup::order_, "x")
        .create()
        .on(db)
        .await
        .unwrap();
    let x = x
        .change()
        .set(RwGroup::order_, "y")
        .update()
        .on(db)
        .await
        .unwrap();
    let by_order = RwGroup::query()
        .filter(RwGroup::order_.eq("y"))
        .order(RwGroup::id)
        .first()
        .on(db)
        .await
        .unwrap();
    check("L87", &by_order);
    let by_id = RwGroup::find(x.id).on(db).await.unwrap();
    check("L88", &by_id);
}

#[tokio::test]
async fn reserved_word__test_delete_all_with_subselect() {
    let m = reserved().await;
    reserved_fixtures(&m, &["values"]).await;
    let db = m.db();
    let deleted = RwValues::query()
        .order(RwValues::as_)
        .limit(1)
        .offset(1)
        .delete_all()
        .on(db)
        .await;
    check("L93", &deleted);
    check_err("L94", &RwValues::find(2).on(db).await);
    check("L95", &RwValues::find(1).on(db).await.ok());
}

#[tokio::test]
async fn reserved_word__test_has_one_associations() {
    let m = reserved().await;
    reserved_fixtures(&m, &["group", "values"]).await;
    let db = m.db();
    let group = RwGroup::find(Id::new(1)).on(db).await.unwrap();
    let v = group
        .related(RwGroup::values_row)
        .first()
        .on(db)
        .await
        .unwrap();
    check("L101", &v.map(|v| v.as_));
}

#[tokio::test]
async fn reserved_word__test_belongs_to_associations() {
    let m = reserved().await;
    reserved_fixtures(&m, &["select", "group"]).await;
    let db = m.db();
    let select = RwSelect::find(Id::new(2)).on(db).await.unwrap();
    let gs = select
        .related(RwSelect::groups)
        .order(RwGroup::id)
        .all()
        .on(db)
        .await
        .unwrap();
    check("L107", &gs.len());
    let ids: Vec<_> = gs.iter().map(|g| g.id).collect();
    check("L108", &ids);
}

#[tokio::test]
async fn reserved_word__test_has_and_belongs_to_many() {
    let m = reserved().await;
    reserved_fixtures(&m, &["select", "distinct", "distinct_select"]).await;
    let db = m.db();
    let distinct = RwDistinct::find(Id::new(1)).on(db).await.unwrap();
    let s = distinct
        .related(RwDistinct::selects)
        .order(RwSelect::id)
        .all()
        .on(db)
        .await
        .unwrap();
    check("L114", &s.len());
    let ids: Vec<_> = s.iter().map(|s| s.id).collect();
    check("L115", &ids);
}

#[tokio::test]
async fn reserved_word__test_calculations_work_with_reserved_words() {
    let m = reserved().await;
    reserved_fixtures(&m, &["group"]).await;
    let count = RwGroup::query().count().on(m.db()).await;
    check("L125", &count);
}

#[tokio::test]
async fn reserved_word__test_associations_work_with_reserved_words() {
    let m = reserved().await;
    reserved_fixtures(&m, &["select", "group"]).await;
    let db = m.db();
    let selects = RwSelect::query()
        .includes(RwSelect::groups)
        .order(RwSelect::id)
        .all()
        .on(db)
        .await
        .unwrap();
    // `assert_no_queries { selects.each { |select| select.groups } }`
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |e| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(e.sql().to_owned());
    });
    let read: usize = selects.iter().map(|s| s.groups().len()).sum();
    let statements = std::mem::take(
        &mut *seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    // Only a read of the fixtures' groups proves anything: an empty read is reported as a statement.
    let sent = if read > 0 {
        statements.len()
    } else {
        statements.len() + 1
    };
    check("L131", &sent);
}

// ---- statement_invalid_test.rb ----------------------------------------------------------------

#[tokio::test]
async fn statement_invalid__test_message_contains_no_sql() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    // `Book.lease_connection.send(:log, sql, Book.name) { raise MockDatabaseError }`: a statement
    // whose execution fails at the database.
    let failed = loco_orm::raw::query::<(i64,)>(
        "SELECT id FROM books_that_do_not_exist WHERE author_id = 96 AND cover = 'hard'",
    )
    .all()
    .on(&tx)
    .await;
    check_err("L22", &failed);
    let message = failed.err().map(|e| e.to_string()).unwrap_or_default();
    check("L29", &message.contains("SELECT"));
}

#[tokio::test]
async fn statement_invalid__test_statement_and_binds_are_set_on_select() {
    use loco_orm_conformance::schema::b::Book;
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    // Rails raises `StatementInvalid` from inside `log(sql, ...)` and reads `error.sql` back: the
    // statement here fails at the database (the table is gone), after the same `Book` select.
    loco_orm::raw::execute("DROP TABLE books")
        .run()
        .on(&tx)
        .await
        .ok();
    let (failed, sent) = loco_orm_conformance::sql::capture(
        Book::query()
            .filter(Book::author_id.eq(96))
            .filter(Book::cover.eq("hard"))
            .all()
            .on(&tx),
    )
    .await;
    check_err("L35", &failed);
    // `assert_equal error.sql, sql`: the text the error carries is the statement that ran.
    let error = failed.err();
    let carried = error
        .as_ref()
        .and_then(|e| e.statement().map(str::to_owned));
    let error_binds = error.as_ref().and_then(|e| e.binds()).map(<[_]>::to_vec);
    let error_sql = loco_orm_conformance::sql::Sql {
        statements: carried.into_iter().collect(),
        binds: sent.binds.clone(),
    };
    check_relation_sql("L42", &error_sql);
    // `assert_equal error.binds, binds`: the author and the cover, as the statement that ran was given them.
    check_held(
        "L43",
        &["assert_equal"],
        sent.binds.len() == 1
            && sent.binds[0].len() == 2
            && error_binds.as_ref() == sent.binds.first(),
    );
}

// ---- modules_test.rb ---------------------------------------------------------------------------

const MODULES_FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "projects",
    "developers",
    "collections",
    "products",
    "variants",
];

/// `assert_kind_of MyApplication::Business::Firm, record`: the class the stored `type` names.
fn business(stored: &str) -> InModule {
    InModule("MyApplication::Business", stored.to_owned())
}

#[tokio::test]
async fn modules__test_module_spanning_associations() {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    let firm = ModFirm::query()
        .order(ModFirm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm
        .related(ModFirm::clients)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L35", &(clients == 0));
    check("L36", &ModFirm::TABLE.find("::"));
}

#[tokio::test]
async fn modules__test_module_spanning_has_and_belongs_to_many_associations() {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    let project = ModProject::query()
        .order(ModProject::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let john = ModDeveloper::new()
        .set(ModDeveloper::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(ModProject::developers)
        .push(&john)
        .on(&tx)
        .await
        .unwrap();
    let last = project
        .related(ModProject::developers)
        .order(ModDeveloper::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L42", &last.and_then(|d| d.name));
}

/// The modules of `company_in_module.rb`: three classes named `Firm`, each found by its own path.
mod my_application {
    pub mod business {
        use loco_orm::prelude::*;

        #[db_enum]
        pub enum CompanyClass {
            #[stored("Firm")]
            Firm,
        }

        /// `Firm < Company`
        #[model(table_name = "companies", sti(column = class, kinds = [CompanyClass::Firm]))]
        pub struct Firm {
            #[primary_key]
            pub id: i64,
            #[column(name = "type")]
            pub class: CompanyClass,
            pub name: Option<String>,
        }
    }

    pub mod billing {
        use loco_orm::prelude::*;

        #[model(table_name = "companies")]
        pub struct Firm {
            #[primary_key]
            pub id: i64,
            pub name: Option<String>,
        }

        pub mod nested {
            use loco_orm::prelude::*;

            #[model(table_name = "companies")]
            pub struct Firm {
                #[primary_key]
                pub id: i64,
                pub name: Option<String>,
            }
        }

        /// `accounts`, by its name.
        #[model]
        #[belongs_to(firm: super::business::Firm, foreign_key = firm_id)]
        #[belongs_to(qualified_billing_firm: crate::quoting::my_application::billing::Firm, foreign_key = firm_id)]
        #[belongs_to(unqualified_billing_firm: Firm, foreign_key = firm_id)]
        #[belongs_to(nested_qualified_billing_firm: crate::quoting::my_application::billing::nested::Firm, foreign_key = firm_id)]
        #[belongs_to(nested_unqualified_billing_firm: nested::Firm, foreign_key = firm_id)]
        pub struct Account {
            pub id: Id<Account>,
            pub firm_id: Option<i64>,
        }
    }
}

/// The class of a loaded record, as its Rust path names it (`billing::nested::Firm`).
fn class_of<M>(record: Option<&M>) -> Option<InModule> {
    record?;
    let path = std::any::type_name::<M>();
    let (module, name) = path.split_once("my_application::")?.1.rsplit_once("::")?;
    let module = match module {
        "business" => "MyApplication::Business",
        "billing" => "MyApplication::Billing",
        "billing::nested" => "MyApplication::Billing::Nested",
        _ => return None,
    };
    Some(InModule(module, name.to_owned()))
}

#[tokio::test]
async fn modules__test_associations_spanning_cross_modules() {
    use my_application::billing::Account;
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    // `MyApplication::Billing::Account.all.merge!(order: "id").first`, then one read per association.
    let account = Account::query()
        .order(Account::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    macro_rules! read {
        ($key:literal, $relation:ident) => {
            let firm = account.related(Account::$relation).first().on(&tx).await;
            check($key, &class_of(firm.unwrap().as_ref()));
        };
    }
    read!("L47", firm);
    read!("L48", qualified_billing_firm);
    read!("L49", unqualified_billing_firm);
    read!("L50", nested_qualified_billing_firm);
    read!("L51", nested_unqualified_billing_firm);
}

#[tokio::test]
async fn modules__test_find_account_and_include_company() {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    // `Billing::Account.all.merge!(includes: :firm).find(1)`: `firm` is the one of the module `Business`.
    use my_application::billing::Account;
    let account = Account::query()
        .includes(Account::firm)
        .find(1)
        .on(&tx)
        .await
        .unwrap();
    check("L56", &class_of(account.firm()));
}

#[tokio::test]
async fn modules__test_table_name() {
    let _cx = Cx::new(&[]).await;
    // The model says no `table_name`.
    check("L60", &<my_application::billing::Account as Model>::TABLE);
    // A model has no parent class whose table, or whose name, it could take: both say their `table_name`.
    unchecked(
        "L61",
        &["assert_equal"],
        "Rails takes the table of `Client` from its parent class `Company`; a model has none",
    );
    unchecked(
        "L62",
        &["assert_equal"],
        "Rails puts the parent class `Company` of the enclosing `Client` in the name; a model has none",
    );
}

#[tokio::test]
async fn modules__test_assign_ids() {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    let firm = ModFirm::query()
        .order(ModFirm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first_client = ModClient::query()
        .order(ModClient::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids = [first_client.id];
    firm.assoc(ModFirm::clients)
        .set_ids(ids)
        .on(&tx)
        .await
        .unwrap();
    check("L68", &ids);
}

#[tokio::test]
async fn modules__test_eager_loading_in_modules() {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    // Rails' first read is `references(:accounts).merge!(includes: { firm: :account },
    // where: "accounts.id IS NOT NULL")`: the condition on the nested table makes it one joined statement.
    let (joined, sql) = capture(
        ModClient::query()
            .eager_load(ModClient::firm.eager_load(ModFirm::account))
            .filter(raw::condition("accounts.id IS NOT NULL"))
            .filter(ModClient::id.eq(Id::new(3)))
            .first()
            .on(&tx),
    )
    .await;
    let joined = joined.unwrap().filter(|_| sql.statements.len() == 1);
    let preloaded = ModClient::query()
        .includes(ModClient::firm.includes(ModFirm::account))
        .filter(ModClient::id.eq(Id::new(3)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    // `assert_nothing_raised` returns both clients.
    check(
        "L77",
        &vec![
            joined.as_ref().map(|c| Ser::ser(&**c)),
            preloaded.as_ref().map(|c| Ser::ser(&**c)),
        ],
    );
    // `assert_no_queries { assert_not_nil(client.firm.account) }`: the loaded accessors, read
    // for each of the two clients. A firm without an account is reported as a statement.
    let sent = unqueried(cx.db(), || {
        joined
            .as_ref()
            .and_then(|c| c.firm())
            .and_then(|f| f.account())
            .is_some()
    });
    check("L83", &sent);
    let sent = unqueried(cx.db(), || {
        preloaded
            .as_ref()
            .and_then(|c| c.firm())
            .and_then(|f| f.account())
            .is_some()
    });
    check("L83#1", &sent);
}

/// `assert_no_queries { .. }` around a read of loaded accessors: the number of statements sent
/// meanwhile, counted; a read that found nothing counts one more (an empty read proves nothing).
fn unqueried(db: &loco_orm::Db, read: impl FnOnce() -> bool) -> usize {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |e| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(e.sql().to_owned());
    });
    let found = read();
    let statements = std::mem::take(
        &mut *seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    if found {
        statements.len()
    } else {
        statements.len() + 1
    }
}

/// Why the nested model's own name is not checked: it would only read back the prefix or suffix it repeats.
const NESTED_MODULE: &str =
    "Rails takes the prefix or suffix from the enclosing module; here every model says its own";

#[tokio::test]
async fn modules__test_module_table_name_prefix() {
    let _cx = Cx::new(&[]).await;
    check("L90", &<sr::prefixed::Company as Model>::TABLE);
    unchecked("L91", &["assert_equal"], NESTED_MODULE);
    check("L92", &<sr::prefixed::Firm as Model>::TABLE);
}

#[tokio::test]
async fn modules__test_module_table_name_prefix_with_global_prefix() {
    let _cx = Cx::new(&[]).await;
    // A table name is fixed when the model is compiled and there is no `prefix` for every model at once. A module's
    // own prefix is checked; the global one and which of the two wins are the known gap.
    check("L109", &<sr::prefixed::Company as Model>::TABLE);
    check("L110", &<sr::prefixed::nested::Company as Model>::TABLE);
    check("L111", &<sr::prefixed::Firm as Model>::TABLE);
    let _ = known_gap(TestDialect::current(), "global-table-name-prefix");
}

#[tokio::test]
async fn modules__test_module_table_name_suffix() {
    let _cx = Cx::new(&[]).await;
    check("L118", &<sr::suffixed::Company as Model>::TABLE);
    unchecked("L119", &["assert_equal"], NESTED_MODULE);
    check("L120", &<sr::suffixed::Firm as Model>::TABLE);
}

#[tokio::test]
async fn modules__test_module_table_name_suffix_with_global_suffix() {
    let _cx = Cx::new(&[]).await;
    // A table name is fixed when the model is compiled and there is no `suffix` for every model at once. A module's
    // own suffix is checked; the global one and which of the two wins are the known gap.
    check("L137", &<sr::suffixed::Company as Model>::TABLE);
    check("L138", &<sr::suffixed::nested::Company as Model>::TABLE);
    check("L139", &<sr::suffixed::Firm as Model>::TABLE);
    let _ = known_gap(TestDialect::current(), "global-table-name-prefix");
}

#[tokio::test]
async fn modules__test_nested_models_should_not_raise_exception_when_using_delete_all_dependency_on_association(
) {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    // `Shop::Collection.first` and its `has_many :products, dependent: :nullify`.
    let collection = ShopCollection::query()
        .order(ShopCollection::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let products = collection
        .related(ShopCollection::products)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L158", &(products == 0));
    let shown = collection.clone();
    let destroyed = collection.destroy().on(&tx).await.map(|()| shown);
    check("L159", &destroyed);
}

#[tokio::test]
async fn modules__test_nested_models_should_not_raise_exception_when_using_nullify_dependency_on_association(
) {
    let cx = Cx::new(MODULES_FIXTURES).await;
    let tx = cx.tx().await;
    let product = ShopProduct::query()
        .order(ShopProduct::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let variants = product
        .related(ShopProduct::variants)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L169", &(variants == 0));
    let shown = product.clone();
    let destroyed = product.destroy().on(&tx).await.map(|()| shown);
    check("L170", &destroyed);
}

#[tokio::test]
async fn reserved_word__test_activerecord_introspection() {
    let m = reserved().await;
    check(
        "L119",
        &m.db().schema().table_exists(RwGroup::TABLE).await.unwrap(),
    );
    // `Group.columns.map(&:name)`: the columns of the live table, which are the ones the model declares.
    let live = m.db().schema().columns(RwGroup::TABLE).await.unwrap();
    let mut live: Vec<&str> = live.iter().map(|c| c.name.as_str()).collect();
    let mut declared: Vec<&str> = <RwGroup as Model>::COLUMNS.iter().map(|c| c.name).collect();
    let read = live.clone();
    live.sort_unstable();
    declared.sort_unstable();
    check("L120", &(live == declared).then_some(read));
}

// ---- `default_timezone = :local` (D3024): `Cx::in_zone` sets the process zone; `quote_with_timezone` writes a
// timestamp as the wall time of that zone (Rails `quoted_date` of `t.getlocal`).

fn quoted_local(db: &loco_orm::Db, t: loco_orm::Timestamp) -> String {
    loco_orm::raw::quoting::quote_with_timezone(
        &loco_orm::types::Bind::Timestamp(t),
        db.dialect(),
        loco_orm::exec::DefaultTimezone::Local,
    )
    .unwrap_or_else(|e| panic!("quote: {e}"))
}

#[tokio::test]
async fn quoting__test_quoted_timestamp_local() {
    let cx = Cx::in_zone(&[], "UTC").await;
    let db = cx.db();
    // The recorder's process zone is UTC: `t.getlocal.to_fs(:db)` is the wall time of the recorded instant.
    check_quoted_instant("L69", |rec| {
        let t = chrono::NaiveDateTime::parse_from_str(rec, "%Y-%m-%d %H:%M:%S")
            .unwrap_or_default()
            .and_utc();
        bare(&quoted_local(db, t))
    });
}

#[tokio::test]
async fn quoting__test_quoted_time_local() {
    // The recorder's process zone is UTC.
    let _cx = Cx::in_zone(&[], "UTC").await;
    check_quoted_instant("L91", |rec| {
        loco_orm::raw::quoting::quoted_time(&today_at(rec), loco_orm::exec::DefaultTimezone::Local)
    });
}

#[tokio::test]
async fn quoting__test_quoted_time_dst_local() {
    // Rails puts the instant on 2000-01-01 before it asks the zone, so a July time is shown at the winter offset
    // (14:30, not 15:30).
    let _cx = Cx::in_zone(&[], "America/New_York").await;
    let offset = chrono::FixedOffset::east_opt(4 * 3600 + 1800).unwrap_or_else(|| panic!("offset"));
    let t = chrono::TimeZone::with_ymd_and_hms(&offset, 2000, 7, 1, 0, 0, 0)
        .single()
        .unwrap_or_else(|| panic!("time"));
    check(
        "L116",
        &loco_orm::raw::quoting::quoted_time(&t, loco_orm::exec::DefaultTimezone::Local),
    );
}

#[tokio::test]
async fn quoting__test_quote_string() {
    let _cx = Cx::new(&[]).await;
    // `quote_string(..)` of the abstract `Quoting` (backslash and delimiter doubled, no surrounding quotes).
    check("L48", &loco_orm::raw::quoting::abstract_quote_string("'"));
    check("L49", &loco_orm::raw::quoting::abstract_quote_string("\\"));
    check(
        "L50",
        &loco_orm::raw::quoting::abstract_quote_string("hi'i"),
    );
    check(
        "L51",
        &loco_orm::raw::quoting::abstract_quote_string("hi\\i"),
    );
}

#[tokio::test]
async fn quoting__test_quote_string_no_column() {
    let _cx = Cx::new(&[]).await;
    // `quote('lo\\l')` of the abstract `Quoting`: a string literal with the backslash doubled.
    check(
        "L189",
        &loco_orm::raw::quoting::abstract_quote_text("lo\\l"),
    );
}
