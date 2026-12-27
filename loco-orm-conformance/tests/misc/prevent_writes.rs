//! `adapter_prevent_writes_test`, `sqlite3_adapter_prevent_writes_test`,
//! `base_prevent_writes_test` and the `preventing_writes?` rows of `connection_swapping_nested_test`
//! (unit XE, D2400). `ActiveRecord::Base.while_preventing_writes { .. }` is a
//! `db.preventing_writes()` guard (a value that carries the flag, not a thread-local), so each
//! Rails block is the statements issued through the guard. `ReadOnlyError` is `Error::ReadOnly`.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::models::Bird;
use loco_orm_conformance::oracle::{check_held, check_match};
use loco_orm_conformance::prelude::*;

/// The tests share one PostgreSQL database and the `subscribers` / `birds` tables in it (Rails runs
/// each in a transaction it rolls back): one at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const SUBSCRIBER: &str = "INSERT INTO subscribers(nick) VALUES ('138853948594')";

/// The database persists between tests on PostgreSQL (Rails runs each in a transaction it rolls
/// back): start from an empty table.
async fn clean(db: &Db) {
    for t in ["subscribers", "birds"] {
        raw::execute(&format!("DELETE FROM {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn seed(db: &Db) {
    clean(db).await;
    raw::execute(SUBSCRIBER).run().on(db).await.unwrap();
}

async fn refused(key: &str, db: &Db, sql: &str) {
    let g = db.preventing_writes();
    check_err(key, &raw::execute(sql).run().on(&g).await);
}

async fn rows_through_guard(db: &Db, sql: &str) -> i64 {
    let g = db.preventing_writes();
    let result = raw::select_all(sql).run().on(&g).await.unwrap();
    i64::try_from(result.rows().len()).unwrap()
}

#[tokio::test]
async fn adapter_prevent_writes__test_preventing_writes_predicate() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    let db = cx.db();
    // `refute_predicate` records whether the assertion held.
    check("L17", &!db.is_preventing_writes());
    {
        let g = db.preventing_writes();
        check("L20", &g.is_preventing_writes());
    }
    check("L23", &!db.is_preventing_writes());
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused("L28", cx.db(), SUBSCRIBER).await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_update_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    refused(
        "L38",
        cx.db(),
        "UPDATE subscribers SET nick = '9989' WHERE nick = '138853948594'",
    )
    .await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_a_delete_query_is_called_while_preventing_writes()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    refused(
        "L48",
        cx.db(),
        "DELETE FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_doesnt_error_when_a_select_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(
        cx.db(),
        "SELECT subscribers.* FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
    check("L80", &n);
}

#[tokio::test]
async fn adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_a_cte_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(
        cx.db(),
        "WITH matching_subscribers AS (SELECT subscribers.* FROM subscribers WHERE nick = '138853948594')\nSELECT * FROM matching_subscribers\n",
    )
    .await;
    check("L93", &n);
}

#[tokio::test]
async fn adapter_prevent_writes__test_doesnt_error_when_a_select_query_starting_with_a_slash_star_comment_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(
        cx.db(),
        "/* some comment */ SELECT subscribers.* FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
    check("L103", &n);
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_prefixed_by_a_slash_star_comment_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused("L109", cx.db(), &format!("/* some comment */ {SUBSCRIBER}")).await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_doesnt_error_when_a_select_query_starting_with_double_dash_comments_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(cx.db(), "-- some comment\n-- comment about INSERT\nSELECT subscribers.* FROM subscribers WHERE nick = '138853948594'").await;
    check("L120", &n);
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_prefixed_by_a_double_dash_comment_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused("L126", cx.db(), &format!("-- some comment\n{SUBSCRIBER}")).await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_prefixed_by_a_multiline_double_dash_comment_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    let db = cx.db();
    let sql = format!("{}{SUBSCRIBER}", "-- comment\n".repeat(50));
    let guard = db.preventing_writes();
    let started = std::time::Instant::now();
    let refused = raw::execute(&sql).run().on(&guard).await;
    let took = started.elapsed();
    // `Timeout.timeout(0.1)`: a slow parse is another error.
    let refused = if took < std::time::Duration::from_millis(100) {
        refused
    } else {
        Err(Error::Configuration(format!("Timeout::Error: {took:?}")))
    };
    check_err("L134", &refused);
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_prefixed_by_a_slash_star_comment_containing_read_command_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused("L144", cx.db(), &format!("/* SELECT */ {SUBSCRIBER}")).await;
}

#[tokio::test]
async fn adapter_prevent_writes__test_errors_when_an_insert_query_prefixed_by_a_double_dash_comment_containing_read_command_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused("L152", cx.db(), &format!("-- SELECT\n{SUBSCRIBER}")).await;
}

// ---- sqlite3_adapter_prevent_writes_test --------------------------------------------------

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_an_insert_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused(
        "L20",
        cx.db(),
        "INSERT INTO subscribers(nick) VALUES ('138853948594')",
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_an_update_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    refused(
        "L32",
        cx.db(),
        "UPDATE subscribers SET nick = '9989' WHERE nick = '138853948594'",
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_a_delete_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    refused(
        "L44",
        cx.db(),
        "DELETE FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_a_replace_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    refused(
        "L56",
        cx.db(),
        "REPLACE INTO subscribers(nick) VALUES ('138853948594')",
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_doesnt_error_when_a_select_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(
        cx.db(),
        "SELECT subscribers.nick FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
    check("L68", &n);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_leading_chars_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    seed(cx.db()).await;
    let n = rows_through_guard(
        cx.db(),
        "/*action:index*/  SELECT subscribers.nick FROM subscribers WHERE nick = '138853948594'",
    )
    .await;
    check("L78", &n);
}

// ---- base_prevent_writes_test -------------------------------------------------------------

#[tokio::test]
async fn base_prevent_writes__test_creating_a_record_raises_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    let g = cx.db().preventing_writes();
    let out = Bird::new().set(Bird::name, "Bluejay").create().on(&g).await;
    check_err("L10", &out);
    check_match(
        "L14",
        &out.err().map(|e| e.to_string()).unwrap_or_default(),
        r"\AWrite query attempted while in readonly mode: INSERT ",
    );
}

#[tokio::test]
async fn base_prevent_writes__test_updating_a_record_raises_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    clean(cx.db()).await;
    let bird = Bird::new()
        .set(Bird::name, "Bluejay")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let g = cx.db().preventing_writes();
    let out = bird.change().set(Bird::name, "Robin").update().on(&g).await;
    check_err("L22", &out);
    check_match(
        "L26",
        &out.err().map(|e| e.to_string()).unwrap_or_default(),
        r"\AWrite query attempted while in readonly mode: UPDATE ",
    );
}

#[tokio::test]
async fn base_prevent_writes__test_deleting_a_record_raises_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    clean(cx.db()).await;
    let bird = Bird::new()
        .set(Bird::name, "Bluejay")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let g = cx.db().preventing_writes();
    let out = bird.destroy().on(&g).await;
    check_err("L34", &out);
    check("L38", &out.as_ref().err().map(ToString::to_string));
}

#[tokio::test]
async fn base_prevent_writes__test_selecting_a_record_does_not_raise_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    clean(cx.db()).await;
    // `Bird.create! name: "Bluejay"`, with the key Rails' fresh sequence gave it.
    raw::execute("INSERT INTO birds (id, name) VALUES (1, 'Bluejay')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let g = cx.db().preventing_writes();
    let found = Bird::query()
        .filter(Bird::name.eq("Bluejay"))
        .last()
        .on(&g)
        .await;
    check("L46", &found);
}

/// `Professor < ARUnit2Model`: `establish_connection :arunit2`.
#[model(table_name = "professors", database = "arunit2")]
pub struct SecondProfessor {
    pub id: Id<SecondProfessor>,
    pub name: String,
}

#[tokio::test]
async fn base_prevent_writes__test_preventing_writes_applies_to_all_connections_in_block() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::with_second(&[]).await;
    let _serial = SERIAL.lock().await;
    let (primary, second) = (Base("ActiveRecord::Base"), Base("arunit2"));
    let registry = Registry::new()
        .connect(primary, ShardKey::DEFAULT, cx.db().clone())
        .connect(second, ShardKey::DEFAULT, cx.db2().clone());
    // One scope for the connections of both databases.
    let scope = Scope::new().preventing_writes(true);
    let base = registry.route(primary, &scope).unwrap().pool_id();
    let unit2 = registry.route(second, &scope).unwrap().pool_id();
    let bird = Bird::routed(&registry, &scope).unwrap();
    let professor = SecondProfessor::routed(&registry, &scope).unwrap();
    check_held(
        "L70/0:assert_equal",
        &["assert_equal"],
        base == bird.pool_id(),
    );
    check_held(
        "L70/2:refute_equal",
        &["refute_equal"],
        unit2 != bird.pool_id(),
    );
    let first = Bird::new()
        .set(Bird::name, "Bluejay")
        .create()
        .on(&bird)
        .await;
    // `assert_raises ActiveRecord::ReadOnlyError` (an exception recorded as opaque), then the message's start.
    check_held(
        "L70",
        &["assert_raises"],
        matches!(first, Err(loco_orm::Error::ReadOnly { .. })),
    );
    check_match(
        "L76",
        &first
            .as_ref()
            .err()
            .map(ToString::to_string)
            .unwrap_or_default(),
        r"\AWrite query attempted while in readonly mode: INSERT ",
    );
    check_held(
        "L80/0:refute_equal",
        &["refute_equal"],
        base != professor.pool_id(),
    );
    check_held(
        "L80/3:assert_equal",
        &["assert_equal"],
        unit2 == professor.pool_id(),
    );
    let second = SecondProfessor::new()
        .set(SecondProfessor::name, "Professor Bluejay")
        .create()
        .on(&professor)
        .await;
    check_held(
        "L80",
        &["assert_raises"],
        matches!(second, Err(loco_orm::Error::ReadOnly { .. })),
    );
    check_match(
        "L86",
        &second
            .as_ref()
            .err()
            .map(ToString::to_string)
            .unwrap_or_default(),
        r"\AWrite query attempted while in readonly mode: INSERT ",
    );
}

#[tokio::test]
async fn base_prevent_writes__test_current_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    let g = cx.db().preventing_writes();
    check("L92", &g.is_preventing_writes());
}

// ---- connection_swapping_nested_test (the `preventing_writes?` rows) -----------------------

const PRIMARY: Base = Base("primary");
const SECONDARY: Base = Base("secondary");

async fn registry(bases: &[Base]) -> Registry {
    let mut r = Registry::new();
    for b in bases {
        let db = Db::connect_with(loco_orm::ConnectOptions::new("sqlite::memory:"))
            .await
            .unwrap();
        r = r.connect(*b, ShardKey::DEFAULT, db);
    }
    r
}

fn prevented(r: &Registry, base: Base, scope: &Scope) -> bool {
    r.route(base, scope).unwrap().is_preventing_writes()
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_prevent_writes_can_be_changed_granularly(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let r = registry(&[Base::ROOT, PRIMARY, SECONDARY]).await;
    let writing = Scope::new().role(Role::Writing);
    check("L440", &!prevented(&r, Base::ROOT, &writing));
    check("L441", &!prevented(&r, PRIMARY, &writing));
    check("L442", &!prevented(&r, SECONDARY, &writing));
    let p_read = writing.on(&[PRIMARY]).role(Role::Reading);
    check("L446", &prevented(&r, PRIMARY, &p_read));
    check("L447", &!prevented(&r, SECONDARY, &p_read));
    let read_all = p_read.role(Role::Reading);
    check("L451", &prevented(&r, PRIMARY, &read_all));
    check("L452", &prevented(&r, SECONDARY, &read_all));
    let s_write = read_all.on(&[SECONDARY]).role(Role::Writing);
    check("L456", &prevented(&r, PRIMARY, &s_write));
    check("L457", &!prevented(&r, SECONDARY, &s_write));
    check("L461", &prevented(&r, PRIMARY, &read_all));
    check("L462", &prevented(&r, SECONDARY, &read_all));
    let all_write = p_read.role(Role::Writing);
    check("L467", &!prevented(&r, PRIMARY, &all_write));
    check("L468", &!prevented(&r, SECONDARY, &all_write));
    check("L471", &prevented(&r, PRIMARY, &p_read));
    check("L472", &!prevented(&r, SECONDARY, &p_read));
    check("L476", &!prevented(&r, PRIMARY, &writing));
    check("L477", &!prevented(&r, SECONDARY, &writing));
}

#[tokio::test]
async fn connection_adapters__connection_swapping_nested__test_application_record_prevent_writes_can_be_changed(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `ApplicationRecord` is a primary class: it connects under the name of `ActiveRecord::Base`.
    let app_record = Base::APPLICATION_RECORD;
    let r = registry(&[app_record]).await;
    let app = Scope::new().role(Role::Writing);
    check("L496", &!prevented(&r, Base::ROOT, &app));
    check("L497", &!prevented(&r, app_record, &app));
    check(
        "L500",
        &prevented(&r, app_record, &app.on(&[app_record]).role(Role::Reading)),
    );
    check(
        "L506",
        &prevented(
            &r,
            app_record,
            &app.on(&[app_record]).role_preventing(Role::Writing, true),
        ),
    );
}

// ---- the two `assert_queries_count(2)` rows -------------------------------------------------

#[tokio::test]
async fn base_prevent_writes__test_an_explain_query_does_not_raise_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    clean(cx.db()).await;
    Bird::new()
        .set(Bird::name, "Bluejay")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let g = cx.db().preventing_writes();
    let (out, queries) = loco_orm::query_assertions::capture_queries(async {
        Bird::query()
            .filter(Bird::name.eq("Bluejay"))
            .explain()
            .on(&g)
            .await
    })
    .on(cx.db())
    .await;
    out.unwrap();
    check("L54", &i64::try_from(queries.queries.len()).unwrap());
}

#[tokio::test]
async fn base_prevent_writes__test_an_empty_transaction_does_not_raise_if_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _serial = SERIAL.lock().await;
    // The transaction itself runs on an executor that prevents writes.
    let primary = Base("ActiveRecord::Base");
    let prevented = Registry::new()
        .connect(primary, ShardKey::DEFAULT, cx.db().clone())
        .route(primary, &Scope::new().preventing_writes(true))
        .unwrap();
    // `materialize_transactions` in the block: the `BEGIN` goes out although no statement follows.
    let _ = cx.db().raw_connection();
    let (out, queries) = loco_orm::query_assertions::capture_queries(async {
        prevented
            .transaction(async |_| Ok::<_, loco_orm::Error>(()))
            .await
    })
    .on(cx.db())
    .await;
    out.unwrap();
    check("L60", &i64::try_from(queries.all.len()).unwrap());
}
