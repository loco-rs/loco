//! `migration_test.rb`.
//!
//! Rails' `MigrationContext` / `Migrator` over a directory of migration files is a
//! `Migrator` over `Migrations` built from closures (`mig::Step`); `current_version`
//! and `needs_migration?` are read from `Migrator::current_version` / `status`. The
//! `people` fixture table is created by the first migration of each test.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::migrate::{Change, MigrationState, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// The `people` fixture table.
fn people() -> Step {
    Step::new(|s| {
        s.create_table("people", |t| {
            t.id();
            t.string("first_name").null();
        });
    })
}

/// `add_column "people", "last_name", :string`.
fn add_last_name() -> Step {
    Step::new(|s| {
        s.add_column("people", "last_name", |c| {
            c.string().null();
        });
    })
}

/// `remove_column "people", "last_name"`.
fn remove_last_name() -> Step {
    Step::new(|s| s.remove_column("people", "last_name"))
}

/// `migrator.needs_migration?`: some migration is not applied.
async fn needs_migration(migrator: &Migrator<'_>) -> bool {
    migrator
        .status()
        .await
        .unwrap_or_else(|e| panic!("status: {e}"))
        .iter()
        .any(|s| s.state == MigrationState::Pending)
}

/// `migrator.current_version`: 0 when nothing is applied.
async fn current_version(migrator: &Migrator<'_>) -> i64 {
    migrator
        .current_version()
        .await
        .unwrap_or_else(|e| panic!("current_version: {e}"))
        .unwrap_or(0)
}

/// `valid/` (three migrations).
fn valid() -> Migrations {
    Migrations::new()
        .add(1, "valid_people_have_last_names", people())
        .add(
            2,
            "we_need_reminders",
            Step::new(|s| {
                s.create_table("reminders", |t| {
                    t.id();
                    t.text("content").null();
                });
            }),
        )
        .add(
            3,
            "innocent_jointable",
            Step::new(|s| {
                s.create_table("people_reminders", |t| {
                    t.big_integer("reminder_id").null();
                    t.big_integer("person_id").null();
                });
            }),
        )
}

async fn names(m: &mut Mig, table: &str) -> Vec<String> {
    m.catalog().column_names(table).await
}

async fn context_checks(key: [&str; 5]) {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), valid());
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate up: {e}"));
    check(key[0], &current_version(&migrator).await);
    check(key[1], &needs_migration(&migrator).await);

    migrator
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("migrate down: {e}"));
    check(key[2], &current_version(&migrator).await);
    check(key[3], &needs_migration(&migrator).await);

    // `@schema_migration.create_version(3)`.
    let now = if m.dialect() == Dialect::Sqlite {
        "CURRENT_TIMESTAMP"
    } else {
        "now()"
    };
    raw::execute(&format!(
        "INSERT INTO schema_migrations (version, name, applied_at) VALUES (3, 'x', {now})"
    ))
    .run(m.db())
    .await
    .unwrap_or_else(|e| panic!("create_version: {e}"));
    check(key[4], &needs_migration(&migrator).await);
}

#[tokio::test]
async fn migration__test_migration_context_with_default_schema_migration() {
    context_checks(["L91", "L92", "L95", "L96", "L99"]).await;
}

#[tokio::test]
async fn migration__test_migrator_versions() {
    context_checks(["L111", "L112", "L115", "L116", "L119"]).await;
}

#[tokio::test]
async fn migration__test_name_collision_across_dbs() {
    let mut m = Mig::new().await;
    let migrations = Migrations::new().add(1, "people", people()).add(
        2,
        "valid_people_have_last_names",
        add_last_name(),
    );
    Migrator::new(m.db(), migrations)
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate up: {e}"));
    // `assert_column Person, :last_name`.
    check(
        "L127",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_migration_detection_without_schema_migration_table() {
    let m = Mig::new().await;
    // The scratch database has no `schema_migrations` table yet.
    let migrator = Migrator::new(m.db(), valid());
    check("L136", &needs_migration(&migrator).await);
}

#[tokio::test]
async fn migration__test_any_migrations() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), valid());
    let any = !migrator.status().await.unwrap_or_default().is_empty();
    check("L144", &any);
    let empty = Migrator::new(m.db(), Migrations::new());
    let any = !empty.status().await.unwrap_or_default().is_empty();
    // `refute_predicate migrator_empty.migrations, :any?` records the outcome.
    check("L148", &!any);
}

#[tokio::test]
async fn migration__test_migration_version() {
    let m = Mig::new().await;
    let migrations = Migrations::new().add(
        20_131_219_224_947,
        "migration_version_check",
        Step::new(|_| {}),
    );
    let migrator = Migrator::new(m.db(), migrations);
    check("L153", &current_version(&migrator).await);
    migrator
        .up_to(20_131_219_224_947)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    check("L155", &current_version(&migrator).await);
}

#[tokio::test]
async fn migration__test_create_table_raises_if_already_exists() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let r = m
        .apply(|s| {
            s.create_table("testings", |t| {
                t.string("foo").null();
            });
        })
        .await;
    check_err("L164", &r);
}

#[tokio::test]
async fn migration__test_remove_column_with_if_not_exists_not_set() {
    let mut m = Mig::new().await;
    let migrations = |up_to_c: bool| {
        let base = Migrations::new()
            .add(1, "people", people())
            .add(100, "a", add_last_name())
            .add(101, "b", remove_last_name());
        if up_to_c {
            base.add(102, "c", remove_last_name())
        } else {
            base
        }
    };
    Migrator::new(m.db(), migrations(false))
        .up_to(100)
        .await
        .unwrap_or_else(|e| panic!("migration_a: {e}"));
    check(
        "L271",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
    Migrator::new(m.db(), migrations(false))
        .up_to(101)
        .await
        .unwrap_or_else(|e| panic!("migration_b: {e}"));
    check(
        "L274",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    let r = Migrator::new(m.db(), migrations(true)).up_to(102).await;
    // SQLite does not raise (`assert_nothing_raised`); PostgreSQL does.
    if m.dialect() == Dialect::Postgres {
        check_err("L283", &r);
    } else {
        r.unwrap_or_else(|e| panic!("migration_c: {e}"));
    }
}

#[tokio::test]
async fn migration__test_add_column_with_if_not_exists_not_set() {
    let mut m = Mig::new().await;
    let migrations = Migrations::new()
        .add(1, "people", people())
        .add(100, "a", add_last_name())
        .add(101, "b", add_last_name());
    Migrator::new(m.db(), migrations.clone())
        .up_to(100)
        .await
        .unwrap_or_else(|e| panic!("migration_a: {e}"));
    check(
        "L354",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
    let r = Migrator::new(m.db(), migrations).up_to(101).await;
    check_err("L356", &r);
}

/// Rails' `MockMigration`: remembers which direction ran.
struct Mock {
    went_up: Arc<AtomicBool>,
    went_down: Arc<AtomicBool>,
}

impl Change for Mock {
    fn up(&self, _s: &mut Schema) {
        self.went_up.store(true, Ordering::SeqCst);
    }

    fn down(&self, _s: &mut Schema) {
        self.went_down.store(true, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn migration__test_instance_based_migration_up() {
    let m = Mig::new().await;
    let (up, down) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let mock = Mock {
        went_up: up.clone(),
        went_down: down.clone(),
    };
    check("L580", &up.load(Ordering::SeqCst));
    check("L581", &down.load(Ordering::SeqCst));
    Migrator::new(m.db(), Migrations::new().add(1, "mock", mock))
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate :up: {e}"));
    check("L584", &up.load(Ordering::SeqCst));
    check("L585", &down.load(Ordering::SeqCst));
}

#[tokio::test]
async fn migration__test_instance_based_migration_down() {
    let m = Mig::new().await;
    let (up, down) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let migrator = Migrator::new(
        m.db(),
        Migrations::new().add(
            1,
            "mock",
            Mock {
                went_up: up.clone(),
                went_down: down.clone(),
            },
        ),
    );
    // `migrate :down` runs `down` of a migration Rails does not track; the runner
    // reverts only an applied one, so apply it first and forget that it went up.
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("setup up: {e}"));
    up.store(false, Ordering::SeqCst);
    check("L590", &up.load(Ordering::SeqCst));
    check("L591", &down.load(Ordering::SeqCst));
    migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("migrate :down: {e}"));
    check("L594", &up.load(Ordering::SeqCst));
    check("L595", &down.load(Ordering::SeqCst));
}

/// `add_column "people", "last_name"` followed by `raise "Something broke"`.
fn breaks_after_add() -> Step {
    Step::new(|s| {
        s.add_column("people", "last_name", |c| {
            c.string().null();
        });
        s.execute("SELECT broken FROM no_such_table");
    })
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_exception_and_rollback() {
    let mut m = Mig::new().await;
    Migrator::new(m.db(), Migrations::new().add(1, "people", people()))
        .up()
        .await
        .unwrap_or_else(|e| panic!("people: {e}"));
    check(
        "L600",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    let migrations =
        Migrations::new()
            .add(1, "people", people())
            .add(100, "broken", breaks_after_add());
    let r = Migrator::new(m.db(), migrations).up().await;
    check_err("L612", &r);
    check(
        "L616",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_exception_and_rollback_using_run() {
    let mut m = Mig::new().await;
    Migrator::new(m.db(), Migrations::new().add(1, "people", people()))
        .up()
        .await
        .unwrap_or_else(|e| panic!("people: {e}"));
    check(
        "L621",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    // `migrator.run`: the one migration, by version.
    let migrations =
        Migrations::new()
            .add(1, "people", people())
            .add(100, "broken", breaks_after_add());
    let r = Migrator::new(m.db(), migrations).up_to(100).await;
    check_err("L633", &r);
    check(
        "L637",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

/// `disable_ddl_transaction!`, then the same broken migration.
struct WithoutTransaction;

impl Change for WithoutTransaction {
    fn change(&self, s: &mut Schema) {
        breaks_after_add_into(s);
    }

    fn transactional(&self) -> bool {
        false
    }
}

fn breaks_after_add_into(s: &mut Schema) {
    s.add_column("people", "last_name", |c| {
        c.string().null();
    });
    s.execute("SELECT broken FROM no_such_table");
}

#[tokio::test]
async fn migration__test_migration_without_transaction() {
    let mut m = Mig::new().await;
    Migrator::new(m.db(), Migrations::new().add(1, "people", people()))
        .up()
        .await
        .unwrap_or_else(|e| panic!("people: {e}"));
    check(
        "L642",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    let migrations =
        Migrations::new()
            .add(1, "people", people())
            .add(101, "broken", WithoutTransaction);
    let r = Migrator::new(m.db(), migrations).up().await;
    check_err("L655", &r);
    check(
        "L658",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_create_table_with_binary_column() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("binary_testings", |t| {
            t.binary("data");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let data = m.catalog().column("binary_testings", "data").await;
    check("L921", &data.and_then(|c| c.default));
}

#[tokio::test]
async fn migration__test_out_of_range_integer_limit_should_raise() {
    // PostgreSQL only (Rails records no SQLite run); loco-orm rejects `limit` on
    // non-string columns on every dialect.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `limit:` applies to string and char columns only.
    let r = m
        .apply(|s| {
            s.create_table("test_integer_limits", |t| {
                t.integer("bigone").limit(10);
            });
        })
        .await;
    check_err("L981", &r);
}

#[tokio::test]
async fn migration__test_out_of_range_text_limit_should_raise() {
    // PostgreSQL only (Rails records no SQLite run); loco-orm rejects `limit` on
    // non-string columns on every dialect.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("test_text_limits", |t| {
                t.text("bigtext").limit(u32::MAX);
            });
        })
        .await;
    check_err("L993", &r);
}

#[tokio::test]
async fn migration__test_out_of_range_binary_limit_should_raise() {
    // PostgreSQL only (Rails records no SQLite run); loco-orm rejects `limit` on
    // non-string columns on every dialect.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("test_binary_limits", |t| {
                t.binary("bigbinary").limit(u32::MAX);
            });
        })
        .await;
    check_err("L1005", &r);
}

/// `assert_nothing_raised { remove_index .. }` records the (empty) result of the
/// drop: the same shape holds here exactly when no index is left on the table.
async fn empty_result(m: &mut Mig, table: &str) -> serde_json::Value {
    let left: Vec<String> = m
        .catalog()
        .indexes(table)
        .await
        .into_iter()
        .map(|i| i.name)
        .collect();
    serde_json::json!({ "__result": { "columns": [], "rows": left } })
}

#[tokio::test]
async fn migration__test_drop_index_from_table_named_values() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("values", |t| {
            t.id();
            t.integer("value").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_index("values", "value");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.remove_index("values", "value");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check("L1197", &empty_result(&mut m, "values").await);
}

#[tokio::test]
async fn migration__test_drop_index_by_name() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("values", |t| {
            t.id();
            t.integer("value").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_index("values", "value").name("a_different_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.remove_index("values", "value").name("a_different_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check("L1213", &empty_result(&mut m, "values").await);
}

/// Hold the migrator's advisory lock from another session, then run `migrate`.
async fn with_another_process_holding_lock(key: &str, last: &str, end: &str) {
    // PostgreSQL only: SQLite has no advisory locks.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    Migrator::new(m.db(), Migrations::new().add(1, "people", people()))
        .up()
        .await
        .unwrap_or_else(|e| panic!("people: {e}"));
    check(
        key,
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    let holder = m
        .db()
        .acquire()
        .await
        .unwrap_or_else(|e| panic!("acquire: {e}"));
    raw::execute(
        "SELECT pg_advisory_lock(hashtext(current_database() || '.' || current_schema() || '.schema_migrations'))",
    )
    .run(&holder)
    .await
    .unwrap_or_else(|e| panic!("lock: {e}"));
    let migrations =
        Migrations::new()
            .add(1, "people", people())
            .add(100, "add_last_name", add_last_name());
    let r = Migrator::new(m.db(), migrations)
        .lock_timeout(Duration::from_millis(300))
        .up()
        .await;
    check_err(last, &r);
    drop(holder);
    check(
        end,
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_unavailable_lock() {
    with_another_process_holding_lock("L1061", "L1074", "L1077").await;
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_unavailable_lock_using_run() {
    with_another_process_holding_lock("L1082", "L1095", "L1098").await;
}

#[tokio::test]
async fn migration__test_with_advisory_lock_closes_connection() {
    // PostgreSQL only.
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    // Idle sessions whose last statement took the migrator lock.
    let idle = || async {
        raw::query::<(String,)>(
            "SELECT query FROM pg_stat_activity WHERE datname = current_database() \
             AND state = 'idle' AND query LIKE '%pg_advisory%'",
        )
        .all(m.db())
        .await
        .unwrap_or_else(|e| panic!("pg_stat_activity: {e}"))
    };
    let before = idle().await;
    Migrator::new(
        m.db(),
        Migrations::new().add(100, "noop", Step::new(|_| {})),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let after = idle().await;
    // `assert_no_changes`: records nothing when the value is unchanged.
    check("L1121", &(before != after).then_some(true));
}

#[tokio::test]
async fn migration__test_create_table_raises_for_long_table_names() {
    // On PostgreSQL the short name is `<scratch schema>.<63 a>`: a schema-qualified table name,
    // whose parts are each held to the limit.
    let mut m = Mig::new().await;
    // `connection.table_name_length`.
    let name_limit = loco_orm::migrate::identifier_limit(m.db().dialect());
    let long_name = "a".repeat(name_limit + 1);
    let short_name = if m.dialect() == Dialect::Postgres {
        format!("mig_p{}.{}", std::process::id(), "a".repeat(name_limit))
    } else {
        "a".repeat(name_limit)
    };
    // The short name first: `Mig` replays its steps, and the refused one would be
    // replayed with it.
    let name = short_name.clone();
    m.apply(move |s| {
        s.create_table(&name, |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L205", &m.catalog().table_exists(&short_name).await);
    let r = m
        .apply(move |s| {
            s.create_table(&long_name, |t| {
                t.id();
            });
        })
        .await;
    // L202 compares Rails' message text.
    check_err("L199", &r);
}

// ---- unit DT (D235): a logger on the database ----------------------------------------------------

/// `ActiveRecord::Base.logger = ::Logger.new($stdout)`: the check runs with a statement hook
/// that writes every statement it sees (the typed logger of SPEC §7.8).
#[tokio::test]
async fn migration__test_check_pending_with_stdlib_logger() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let lines = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    m.db().on_statement(move |event| {
        if let Ok(mut out) = sink.lock() {
            out.push(event.sql().to_owned());
        }
    });
    let migrator = Migrator::new(m.db(), Migrations::new());
    // `assert_nothing_raised { CheckPending.new(Proc.new { }).call({}) }`
    let raised = migrator.check_pending().await.err().map(|e| e.to_string());
    check("L1845", &raised);
}
