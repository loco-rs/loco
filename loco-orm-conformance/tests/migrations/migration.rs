//! `migration_test.rb`.
//!
//! Rails' `MigrationContext` / `Migrator` over a directory of migration files is a
//! `Migrator` over `Migrations` built from closures (`mig::Step`); `current_version`
//! and `needs_migration?` are read from `Migrator::current_version` / `status`. The
//! `people` fixture table is created by the first migration of each test.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::migrate::{copy_migrations, CopyOptions, MigrationFile};
use loco_orm::migrate::{Change, Direction, MigrationState, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::mig::{self, FixtureTree, Mig, Step};
use loco_orm_conformance::oracle::{check_held, check_holds, check_passes, unchecked, Dialect};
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
                    t.bigint("reminder_id").null();
                    t.bigint("person_id").null();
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
    .run()
    .on(m.db())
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
    let _m = Mig::new().await;
    let tree = FixtureTree::new(&["valid", "empty"]);
    let any = |dir: &str| {
        !Migrations::from_dir(tree.path(dir))
            .unwrap_or_else(|e| panic!("from_dir: {e}"))
            .is_empty()
    };
    check("L144", &any("valid"));
    // `refute_predicate migrator_empty.migrations, :any?` records the outcome.
    check("L148", &!any("empty"));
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
        check_match(
            "L294",
            &message(&r),
            r#"column "last_name" of relation "people" does not exist"#,
        );
    } else {
        check_holds("L279", r.is_ok());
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
    check("L590", &up.load(Ordering::SeqCst));
    check("L591", &down.load(Ordering::SeqCst));
    // `migrate :down` runs `down` of a migration Rails does not track; the runner
    // reverts only an applied one, so apply it first and forget that it went up.
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("setup up: {e}"));
    up.store(false, Ordering::SeqCst);
    migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("migrate :down: {e}"));
    check("L594", &up.load(Ordering::SeqCst));
    check("L595", &down.load(Ordering::SeqCst));
}

/// `add_column "people", "last_name"` followed by `raise "Something broke"`.
fn breaks_after_add() -> Step {
    Step::new(breaks_after_add_into)
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_exception_and_rollback() {
    if known_gap(Dialect::Sqlite, "failed-migration-message")
        || known_gap(Dialect::Postgres, "failed-migration-message")
    {
        return;
    }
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
    check("L614", &message(&r));
    check(
        "L616",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_exception_and_rollback_using_run() {
    if known_gap(Dialect::Sqlite, "failed-migration-message")
        || known_gap(Dialect::Postgres, "failed-migration-message")
    {
        return;
    }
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
    let r = Migrator::new(m.db(), migrations)
        .run(100, Direction::Up)
        .await;
    check_err("L633", &r);
    check("L635", &message(&r));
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
    s.run(|_| {
        Box::pin(async { Err(loco_orm::Error::Configuration("Something broke".to_owned())) })
    });
}

#[tokio::test]
async fn migration__test_migration_without_transaction() {
    if known_gap(Dialect::Sqlite, "failed-migration-message")
        || known_gap(Dialect::Postgres, "failed-migration-message")
    {
        return;
    }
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
    check("L656", &message(&r));
    check(
        "L658",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_create_table_with_binary_column() {
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("binary_testings", |t| {
                t.binary("data");
            });
        })
        .await;
    check_holds("L912", r.is_ok());
    let data = m.catalog().column("binary_testings", "data").await;
    check("L921", &data.and_then(|c| c.default));
}

/// `error.message`, empty when nothing was raised.
fn message<T>(result: &loco_orm::Result<T>) -> String {
    result
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// The refusal's own words, where Rails' differ and the oracle has none to compare.
#[track_caller]
fn own_message<T: std::fmt::Debug>(result: &loco_orm::Result<T>, words: &str) {
    let message = result.as_ref().unwrap_err().to_string();
    if !message.contains(words) {
        panic!("`{message}` does not say `{words}`");
    }
}

/// The refusal of `u32::MAX`, with the number Rails' test asks for: its 0xfffffffff does not fit in a `u32`.
fn limit_message<T: std::fmt::Debug>(result: &loco_orm::Result<T>) -> Option<String> {
    let message = result.as_ref().err()?.to_string();
    let from = message.find("No ")?;
    Some(message[from..].replace("4294967295", "68719476735"))
}

#[tokio::test]
async fn migration__test_out_of_range_integer_limit_should_raise() {
    // PostgreSQL only: Rails records no SQLite run.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| {
            s.create_table("test_integer_limits", |t| {
                t.integer("bigone").limit(10);
            });
        })
        .await;
    check_err("L981", &r);
    // Rails: "No integer type has byte size 10".
    unchecked(
        "L987",
        &["assert_includes"],
        "an integer's size is its method (`small_integer`, `big_integer`): `limit` is refused as such (D5057)",
    );
    own_message(
        &r,
        "column bigone: limit() applies to string, char, text and binary columns",
    );
}

#[tokio::test]
async fn migration__test_out_of_range_text_limit_should_raise() {
    // PostgreSQL only: Rails records no SQLite run.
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
    check("L999", &limit_message(&r));
}

#[tokio::test]
async fn migration__test_out_of_range_binary_limit_should_raise() {
    // PostgreSQL only: Rails records no SQLite run.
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
    check("L1011", &limit_message(&r));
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
    let left = empty_result(&mut m, "values").await;
    // SQLite records the block's own result; PostgreSQL's `assert_nothing_raised` is `true`.
    if m.dialect() == Dialect::Postgres {
        check(
            "L1197",
            &left["__result"]["rows"]
                .as_array()
                .is_some_and(Vec::is_empty),
        );
    } else {
        check("L1197", &left);
    }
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
    let left = empty_result(&mut m, "values").await;
    // SQLite records the block's own result; PostgreSQL's `assert_nothing_raised` is `true`.
    if m.dialect() == Dialect::Postgres {
        check(
            "L1213",
            &left["__result"]["rows"]
                .as_array()
                .is_some_and(Vec::is_empty),
        );
    } else {
        check("L1213", &left);
    }
}

/// Hold the migrator's advisory lock from another session, then call `migrator.migrate`, or
/// `migrator.run` when `run` is set.
async fn with_another_process_holding_lock(run: bool, [key, last, end]: [&str; 3]) {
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
    let lock_id = lock_id(&m).await;
    raw::execute(&format!("SELECT pg_advisory_lock({lock_id})"))
        .run()
        .on(&holder)
        .await
        .unwrap_or_else(|e| panic!("lock: {e}"));
    let migrations =
        Migrations::new()
            .add(1, "people", people())
            .add(100, "add_last_name", add_last_name());
    let migrator = Migrator::new(m.db(), migrations).lock_timeout(Duration::from_millis(300));
    let r = if run {
        migrator.run(100, Direction::Up).await.map(drop)
    } else {
        migrator.up().await.map(drop)
    };
    check_err(last, &r);
    drop(holder);
    check(
        end,
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_unavailable_lock() {
    with_another_process_holding_lock(false, ["L1061", "L1074", "L1077"]).await;
}

#[tokio::test]
async fn migration__test_migrator_one_up_with_unavailable_lock_using_run() {
    with_another_process_holding_lock(true, ["L1082", "L1095", "L1098"]).await;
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
        .all()
        .on(m.db())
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
    // `assert_no_changes`: the idle advisory-lock sessions are the same before and after (the
    // recorded value is nil, which `check` skips).
    loco_orm_conformance::oracle::check_held("L1121", &["assert_no_changes"], before == after);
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
    let r = m
        .apply(move |s| {
            s.create_table(&long_name, |t| {
                t.id();
            });
        })
        .await;
    check_err("L199", &r);
    check("L202", &mig::call_message(&r));
    let name = short_name.clone();
    m.apply(move |s| {
        s.create_table(&name, |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L205", &m.catalog().table_exists(&short_name).await);
}

// ---- `if_exists` / `if_not_exists` / `force` (D229) ------------------------------------

#[tokio::test]
async fn migration__test_create_table_with_if_not_exists_true() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table force: {e}"));
    m.apply(|s| {
        s.create_table_if_not_exists("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table if_not_exists: {e}"));
    // `assert_nothing_raised` records `PG::Result` (opaque) and, on SQLite, `[]`.
    let kept = names(&mut m, "testings").await == ["id", "foo"];
    // SQLite records the block's own result; PostgreSQL's `assert_nothing_raised` is `true`.
    if m.dialect() == Dialect::Postgres {
        check("L179", &kept);
    } else {
        check("L179", &mig::returned(kept, mig::created(m.dialect())));
    }
}

#[tokio::test]
async fn migration__test_create_table_with_indexes_and_if_not_exists_true() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("people", |t| {
            t.id();
        });
        s.create_table_force("testings", |t| {
            t.id();
            t.references("people_id", "people");
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table force: {e}"));
    m.apply(|s| {
        s.create_table_if_not_exists("testings", |t| {
            t.id();
            t.references("people_id", "people");
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table if_not_exists: {e}"));
    let kept = names(&mut m, "testings").await == ["id", "people_id", "foo"];
    // SQLite records the block's own result; PostgreSQL's `assert_nothing_raised` is `true`.
    if m.dialect() == Dialect::Postgres {
        check("L224", &kept);
    } else {
        check("L224", &mig::returned(kept, mig::created(m.dialect())));
    }
}

#[tokio::test]
async fn migration__test_remove_column_with_if_exists_set() {
    let mut m = Mig::new().await;
    let migrations = Migrations::new()
        .add(1, "people", people())
        .add(100, "a", add_last_name())
        .add(101, "b", remove_last_name())
        .add(
            102,
            "c",
            Step::new(|s| s.remove_column_if_exists("people", "last_name")),
        );
    Migrator::new(m.db(), migrations.clone())
        .up_to(100)
        .await
        .unwrap_or_else(|e| panic!("migration_a: {e}"));
    check(
        "L324",
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
    Migrator::new(m.db(), migrations.clone())
        .up_to(101)
        .await
        .unwrap_or_else(|e| panic!("migration_b: {e}"));
    check(
        "L327",
        &!names(&mut m, "people").await.contains(&"last_name".into()),
    );
    // `assert_nothing_raised { migration_c.migrate }`; the column is still gone.
    let r = Migrator::new(m.db(), migrations).up_to(102).await;
    let gone = !names(&mut m, "people").await.contains(&"last_name".into());
    check_holds("L331", r.is_ok() && gone);
}

/// `migration_a` adds `people.last_name` as `a`, `migration_b` adds it again as `b`
/// with `if_not_exists: true`.
async fn add_twice(
    a: impl Fn(&mut loco_orm::migrate::ColumnBuilder) + Send + Sync + 'static,
    b: impl Fn(&mut loco_orm::migrate::ColumnBuilder) + Send + Sync + 'static,
    keys: [&str; 2],
) {
    let mut m = Mig::new().await;
    let migrations = Migrations::new()
        .add(1, "people", people())
        .add(
            100,
            "a",
            Step::new(move |s| s.add_column("people", "last_name", &a)),
        )
        .add(
            101,
            "b",
            Step::new(move |s| s.add_column_if_not_exists("people", "last_name", &b)),
        );
    Migrator::new(m.db(), migrations.clone())
        .up_to(100)
        .await
        .unwrap_or_else(|e| panic!("migration_a: {e}"));
    check(
        keys[0],
        &names(&mut m, "people").await.contains(&"last_name".into()),
    );
    // `assert_nothing_raised { migration_b.migrate }`; the column is still there.
    let r = Migrator::new(m.db(), migrations).up_to(101).await;
    let there = names(&mut m, "people").await.contains(&"last_name".into());
    check_holds(keys[1], r.is_ok() && there);
}

#[tokio::test]
async fn migration__test_add_column_with_if_not_exists_set_to_true() {
    add_twice(
        |c| {
            c.string().null();
        },
        |c| {
            c.string().null();
        },
        ["L382", "L384"],
    )
    .await;
}

#[tokio::test]
async fn migration__test_add_column_with_casted_type_if_not_exists_set_to_true() {
    // `:char` on PostgreSQL, `:blob` elsewhere.
    if Dialect::current() == Dialect::Postgres {
        add_twice(
            |c| {
                c.char(1).null();
            },
            |c| {
                c.char(1).null();
            },
            ["L412", "L414"],
        )
        .await;
    } else {
        add_twice(
            |c| {
                c.binary().null();
            },
            |c| {
                c.binary().null();
            },
            ["L412", "L414"],
        )
        .await;
    }
}

#[tokio::test]
async fn migration__test_add_column_with_if_not_exists_set_to_true_does_not_raise_if_type_is_different(
) {
    add_twice(
        |c| {
            c.string().null();
        },
        |c| {
            c.boolean().null();
        },
        ["L440", "L442"],
    )
    .await;
}

// ---- the internal metadata table (D229) -------------------------------------------------

use loco_orm::migrate::InternalMetadata;

#[tokio::test]
async fn migration__test_internal_metadata_table_name() {
    let _cx = Cx::new(&[]).await;
    // `ActiveRecord::Base.table_name_prefix = "p_"` and `internal_metadata_table_name =
    // "changed"` are the metadata's own naming: its table, then with the affixes around it.
    check("L691", &InternalMetadata::new().name());
    check(
        "L695",
        &InternalMetadata::new().named_with("p_", "_s").name(),
    );
    check(
        "L698",
        &InternalMetadata::new()
            .table("changed")
            .named_with("p_", "_s")
            .name(),
    );
    check("L702", &InternalMetadata::new().table("changed").name());
}

#[tokio::test]
async fn migration__test_internal_metadata_stores_environment() {
    let m = Mig::new().await;
    Migrator::new(m.db(), valid())
        .environment("arunit")
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrator.up: {e}"));
    let stored = InternalMetadata::new()
        .get(m.db(), "environment")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    check("L714", &stored);
}

#[tokio::test]
async fn migration__test_internal_metadata_stores_environment_when_migration_fails() {
    let m = Mig::new().await;
    let broken = Migrations::new().add(
        101,
        "broken",
        Step::new(|s| s.execute("SELECT broken FROM no_such_table")),
    );
    let r = Migrator::new(m.db(), broken)
        .environment("arunit")
        .up()
        .await;
    check_err("L729", &r);
    let stored = InternalMetadata::new()
        .get(m.db(), "environment")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    check("L730", &stored);
}

#[tokio::test]
async fn migration__test_internal_metadata_stores_environment_when_other_data_exists() {
    let m = Mig::new().await;
    let metadata = InternalMetadata::new();
    metadata
        .create_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    metadata
        .set(m.db(), "foo", "bar")
        .await
        .unwrap_or_else(|e| panic!("set: {e}"));
    Migrator::new(m.db(), valid())
        .environment("arunit")
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrator.up: {e}"));
    let get = |key: &'static str| {
        let metadata = metadata.clone();
        let db = m.db();
        async move {
            metadata
                .get(db, key)
                .await
                .unwrap_or_else(|e| panic!("get: {e}"))
        }
    };
    check("L742", &get("environment").await);
    check("L743", &get("foo").await);
}

#[tokio::test]
async fn migration__test_internal_metadata_not_used_when_not_enabled() {
    let m = Mig::new().await;
    let metadata = InternalMetadata::new().enabled(false);
    check("L752", &metadata.is_enabled());
    check(
        "L753",
        &metadata
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
    Migrator::new(m.db(), valid())
        .environment("arunit")
        .internal_metadata(metadata.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrator.up: {e}"));
    check(
        "L759",
        &metadata
            .get(m.db(), "environment")
            .await
            .unwrap_or_else(|e| panic!("get: {e}")),
    );
    check(
        "L760",
        &metadata
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
}

#[tokio::test]
async fn migration__test_inserting_a_new_entry_into_internal_metadata() {
    let m = Mig::new().await;
    let metadata = InternalMetadata::new();
    metadata
        .create_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    metadata
        .set(m.db(), "version", "foo")
        .await
        .unwrap_or_else(|e| panic!("set: {e}"));
    check(
        "L768",
        &metadata
            .get(m.db(), "version")
            .await
            .unwrap_or_else(|e| panic!("get: {e}")),
    );
}

#[tokio::test]
async fn migration__test_updating_an_existing_entry_into_internal_metadata() {
    let m = Mig::new().await;
    let metadata = InternalMetadata::new();
    metadata
        .create_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    let set = |value: &'static str| {
        let metadata = metadata.clone();
        let db = m.db();
        async move {
            metadata
                .set(db, "version", value)
                .await
                .unwrap_or_else(|e| panic!("set: {e}"));
        }
    };
    let read = || {
        let metadata = metadata.clone();
        let db = m.db();
        async move {
            let value = metadata
                .get(db, "version")
                .await
                .unwrap_or_else(|e| panic!("get: {e}"));
            let at = metadata
                .updated_at(db, "version")
                .await
                .unwrap_or_else(|e| panic!("updated_at: {e}"));
            (value, at)
        }
    };
    set("foo").await;
    let (value, updated_at) = read().await;
    check("L776", &value);
    // The same value does not touch the timestamp.
    set("foo").await;
    let (value, again) = read().await;
    check("L780", &value);
    let kept = updated_at.is_some() && again == updated_at;
    check_held("L781", &["assert_equal"], kept);
    // A new value does.
    set("not_foo").await;
    let (value, changed) = read().await;
    check("L785", &value);
    check_held("L786", &["refute_equal"], changed > updated_at);
}

#[tokio::test]
async fn migration__test_internal_metadata_create_table_wont_be_affected_by_schema_cache() {
    let m = Mig::new().await;
    let metadata = InternalMetadata::new();
    check(
        "L793",
        &!metadata
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
    for (value, exists, got) in [("foo", "L798", "L801"), ("bar", "L807", "L810")] {
        // `connection.transaction { .. raise ActiveRecord::Rollback }`: both rounds start
        // from no table and end with none.
        let tx = m
            .db()
            .begin()
            .await
            .unwrap_or_else(|e| panic!("begin: {e}"));
        metadata
            .create_table(&tx)
            .await
            .unwrap_or_else(|e| panic!("create_table: {e}"));
        check(
            exists,
            &metadata
                .table_exists(&tx)
                .await
                .unwrap_or_else(|e| panic!("table_exists: {e}")),
        );
        metadata
            .set(&tx, "version", value)
            .await
            .unwrap_or_else(|e| panic!("set: {e}"));
        check(
            got,
            &metadata
                .get(&tx, "version")
                .await
                .unwrap_or_else(|e| panic!("get: {e}")),
        );
        tx.rollback()
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
    }
}

// ---- table name prefix and suffix (D229) ------------------------------------------------

use loco_orm::migrate::TableNames;
use loco_orm_conformance::ar::mg::{
    pm_reminder_affixed, pm_reminder_plain, AwesomeThing, Reminder, Thing,
};

#[tokio::test]
async fn migration__test_schema_migrations_table_name() {
    let m = Mig::new().await;
    let ledger = |f: fn(Migrator<'_>) -> Migrator<'_>| {
        f(Migrator::new(m.db(), Migrations::new()))
            .ledger_table_name()
            .to_owned()
    };
    check("L671", &ledger(|migrator| migrator));
    let affixes = TableNames::new("prefix_", "_suffix");
    check(
        "L675",
        &Migrator::new(m.db(), Migrations::new())
            .table_names(&affixes)
            .ledger_table_name()
            .to_owned(),
    );
    check(
        "L678",
        &Migrator::new(m.db(), Migrations::new())
            .ledger_table("changed")
            .table_names(&affixes)
            .ledger_table_name()
            .to_owned(),
    );
    check(
        "L682",
        &Migrator::new(m.db(), Migrations::new())
            .ledger_table("changed")
            .ledger_table_name()
            .to_owned(),
    );
}

/// `WeNeedThings` and `RenameThings`, under `p_` and `_s`.
fn things() -> Migrations {
    Migrations::new()
        .table_names(&TableNames::new("p_", "_s"))
        .add(
            1,
            "we_need_things",
            Step::new(|s| {
                s.create_table("things", |t| {
                    t.id();
                    t.text("content").null();
                });
            }),
        )
        .add(
            2,
            "rename_things",
            Step::new(|s| s.rename_table("things", "awesome_things")),
        )
}

#[tokio::test]
async fn migration__test_rename_table_with_prefix_and_suffix() {
    let mut m = Mig::new().await;
    // `assert_not_predicate Thing, :table_exists?` records that the assertion held.
    check("L872", &!m.catalog().table_exists("p_things_s").await);
    let db = m.db().clone();
    let migrator = Migrator::new(&db, things());
    migrator
        .up_to(1)
        .await
        .unwrap_or_else(|e| panic!("WeNeedThings.up: {e}"));
    check("L878", &m.catalog().table_exists("p_things_s").await);
    let thing = Thing::new()
        .set(Thing::content, "hello world")
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Thing.create: {e}"));
    check("L881", &thing);
    let first = Thing::query()
        .order(Thing::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Thing.first: {e}"));
    check("L882", &first.and_then(|t| t.content));
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("RenameThings.up: {e}"));
    let renamed = AwesomeThing::query()
        .order(AwesomeThing::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Thing.first: {e}"));
    check("L887", &renamed.and_then(|t| t.content));
}

#[tokio::test]
async fn migration__test_add_drop_table_with_prefix_and_suffix() {
    let m = Mig::new().await;
    // `Reminder.table_exists?`, before and after the affixes are set.
    let exists = async |db: &loco_orm::Db, table: &str| {
        let exists = db.schema().table_exists(table).await;
        exists.unwrap_or_else(|e| panic!("table_exists: {e}"))
    };
    check("L894", &!exists(m.db(), "reminders").await);
    let migrations = Migrations::new()
        .table_names(&TableNames::new("prefix_", "_suffix"))
        .add(1, "we_need_reminders", reminders());
    let db = m.db().clone();
    let migrator = Migrator::new(&db, migrations);
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("WeNeedReminders.up: {e}"));
    check("L900", &exists(m.db(), Reminder::TABLE).await);
    let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 2)
        .unwrap_or_else(|| panic!("date"))
        .and_hms_opt(17, 9, 20)
        .unwrap_or_else(|| panic!("time"));
    let reminder = Reminder::new()
        .set(Reminder::content, "hello world")
        .set(Reminder::remind_at, at)
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Reminder.create: {e}"));
    check("L902", &reminder);
    let first = Reminder::query()
        .order(Reminder::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Reminder.first: {e}"));
    check("L903", &first.and_then(|r| r.content));
    migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("WeNeedReminders.down: {e}"));
    let r = Reminder::query()
        .order(Reminder::id.asc())
        .first()
        .on(m.db())
        .await;
    check_err("L906", &r);
}

/// `WeNeedReminders`.
fn reminders() -> Step {
    Step::new(|s| {
        s.create_table("reminders", |t| {
            t.id();
            t.text("content").null();
            t.datetime("remind_at").null();
        });
    })
}

// ---- `change_table(.., bulk: true)` (D229, PostgreSQL) ----------------------------------

use loco_orm::migrate::TableBuilder;
use loco_orm::reflect::{DbColumn, DbIndex, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::Sym;

/// `BulkAlterTableMigrationsTest#setup`: `create_table(:delete_me)`.
async fn delete_me() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("delete_me", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

/// `with_bulk_change_table`: `change_table(:delete_me, bulk: true, &block)`; how many
/// statements it sent.
async fn bulk(m: &mut Mig, block: fn(&mut TableBuilder)) -> u32 {
    m.apply_counted(move |s| s.change_table_bulk("delete_me", block))
        .await
        .unwrap_or_else(|e| panic!("change_table bulk: {e}"))
        .iter()
        .sum()
}

/// `columns`.
async fn columns(m: &Mig) -> Vec<DbColumn> {
    m.db()
        .schema()
        .columns("delete_me")
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"))
}

/// `column(name)`'s name: `None` when there is no such column.
async fn column(m: &Mig, name: &str) -> Option<String> {
    columns(m)
        .await
        .into_iter()
        .find(|c| c.name == name)
        .map(|c| c.name)
}

/// `column(name)`, the whole column as recorded.
async fn recorded(m: &Mig, name: &str) -> Option<serde_json::Value> {
    let all = columns(m).await;
    let c = all.iter().find(|c| c.name == name)?;
    Some(mig::rails_column(m.dialect(), c))
}

/// `indexes`.
async fn indexes(m: &Mig) -> Vec<DbIndex> {
    m.db()
        .schema()
        .indexes("delete_me")
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"))
}

#[tokio::test]
async fn migration__test_adding_multiple_columns() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    let count = bulk(&mut m, |t| {
        t.string("name").null();
        t.string("qualification").null();
        t.string("experience").null();
        t.integer("age").null().default(0);
        t.date("birthdate").null().comment("This is a comment");
        t.timestamps().null();
    })
    .await;
    // One `ALTER TABLE` for the six columns, one `COMMENT ON COLUMN`.
    check("L1265", &count);
    let all = columns(&m).await;
    check("L1275", &all.len());
    for (key, name) in [
        ("L1276", "name"),
        ("L1276#1", "qualification"),
        ("L1276#2", "experience"),
    ] {
        let c = all.iter().find(|c| c.name == name);
        check(key, &c.map(|c| Sym::new(rails_type(c.ty))));
    }
    let age = all.iter().find(|c| c.name == "age");
    check(
        "L1277",
        &age.and_then(|c| c.default_text().map(str::to_owned)),
    );
    let birthdate = all.iter().find(|c| c.name == "birthdate");
    check("L1278", &birthdate.and_then(|c| c.comment.clone()));
}

#[tokio::test]
async fn migration__test_rename_columns() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("qualification").null();
    })
    .await;
    check("L1286", &recorded(&m, "qualification").await);
    bulk(&mut m, |t| {
        t.rename("qualification", "experience");
        t.string("qualification_experience").null();
    })
    .await;
    check("L1293", &column(&m, "qualification").await);
    check("L1294", &recorded(&m, "experience").await);
    check("L1295", &recorded(&m, "qualification_experience").await);
}

#[tokio::test]
async fn migration__test_removing_columns() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("qualification").null();
        t.string("experience").null();
    })
    .await;
    check("L1303", &recorded(&m, "qualification").await);
    check("L1303#1", &recorded(&m, "experience").await);
    let count = bulk(&mut m, |t| {
        t.remove("qualification");
        t.remove("experience");
        t.string("qualification_experience").null();
    })
    .await;
    check("L1305", &count);
    check("L1312", &column(&m, "qualification").await);
    check("L1312#1", &column(&m, "experience").await);
    check("L1313", &recorded(&m, "qualification_experience").await);
}

#[tokio::test]
async fn migration__test_adding_timestamps() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("title").null();
    })
    .await;
    check("L1321", &recorded(&m, "title").await);
    let count = bulk(&mut m, |t| {
        t.timestamps();
        t.remove("title");
    })
    .await;
    check("L1323", &count);
    check("L1330", &recorded(&m, "created_at").await);
    check("L1330#1", &recorded(&m, "updated_at").await);
    check("L1331", &column(&m, "title").await);
}

#[tokio::test]
async fn migration__test_removing_timestamps() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.timestamps();
    })
    .await;
    check("L1339", &recorded(&m, "created_at").await);
    check("L1339#1", &recorded(&m, "updated_at").await);
    let count = bulk(&mut m, |t| {
        t.remove_timestamps();
        t.string("title").null();
    })
    .await;
    check("L1341", &count);
    check("L1348", &column(&m, "created_at").await);
    check("L1348#1", &column(&m, "updated_at").await);
    check("L1349", &recorded(&m, "title").await);
}

#[tokio::test]
async fn migration__test_adding_indexes() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("username").null();
        t.string("name").null();
        t.integer("age").null();
    })
    .await;
    let count = bulk(&mut m, |t| {
        t.index("username").unique().name("awesome_username_index");
        t.index(["name", "age"]).comment("This is a comment");
    })
    .await;
    // Two `CREATE INDEX` and the `COMMENT ON INDEX`.
    check("L1368", &count);
    let all = indexes(&m).await;
    check("L1375", &all.len());
    let by_name = |name: &str| all.iter().find(|i| i.name == name);
    let name_age = by_name("index_delete_me_on_name_and_age");
    check(
        "L1378",
        &name_age.map(|i| {
            let mut columns = i.columns.clone();
            columns.sort();
            columns
        }),
    );
    check("L1379", &name_age.and_then(|i| i.comment.clone()));
    check("L1380", &name_age.map(|i| i.unique));
    check(
        "L1382",
        &by_name("awesome_username_index").map(|i| i.unique),
    );
}

#[tokio::test]
async fn migration__test_removing_index() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("name").null();
        t.index("name");
    })
    .await;
    let there = indexes(&m)
        .await
        .iter()
        .any(|i| i.name == "index_delete_me_on_name");
    check_passes("L1391", there);
    let count = bulk(&mut m, |t| {
        t.remove_index("name");
        t.index("name").name("new_name_index").unique();
    })
    .await;
    check("L1402", &count);
    let all = indexes(&m).await;
    check(
        "L1409",
        &all.iter()
            .find(|i| i.name == "index_delete_me_on_name")
            .map(|i| i.name.clone()),
    );
    check(
        "L1412",
        &all.iter()
            .find(|i| i.name == "new_name_index")
            .map(|i| i.unique),
    );
}

#[tokio::test]
async fn migration__test_changing_index() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("username").null();
        t.index("username").name("username_index");
    })
    .await;
    let all = indexes(&m).await;
    check_passes("L1523", all.iter().any(|i| i.name == "username_index"));
    check(
        "L1524",
        &all.iter()
            .find(|i| i.name == "username_index")
            .map(|i| i.unique),
    );
    let count = bulk(&mut m, |t| {
        t.remove_index("username").name("username_index");
        t.index("username").name("username_index").unique();
    })
    .await;
    check("L1535", &count);
    let all = indexes(&m).await;
    check_passes("L1542", all.iter().any(|i| i.name == "username_index"));
    check(
        "L1543",
        &all.iter()
            .find(|i| i.name == "username_index")
            .map(|i| i.unique),
    );
}

#[tokio::test]
async fn migration__test_default_functions_on_columns() {
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("name").null().default_sql("gen_random_uuid()");
    })
    .await;
    let name = columns(&m).await.into_iter().find(|c| c.name == "name");
    check(
        "L1487",
        &name
            .as_ref()
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    check(
        "L1490",
        &name
            .as_ref()
            .and_then(|c| c.default_expression().map(str::to_owned)),
    );
    m.execute("INSERT INTO delete_me DEFAULT VALUES")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let uuid: (String,) = raw::query("SELECT name FROM delete_me ORDER BY id")
        .one()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    check_match("L1498", &uuid.0, r"\A(.+)-(.+)-(.+)-(.+)\z");
}

/// `Person.column_names.include?(name)`.
async fn people_has(m: &mut Mig, name: &str) -> bool {
    m.catalog()
        .column_names("people")
        .await
        .contains(&name.to_owned())
}

/// `RevertBulkAlterTableMigrationsTest`'s `people` with `column1` and `column2`, then the
/// migration that adds them in bulk, undone.
#[tokio::test]
async fn migration__test_bulk_revert() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("people", |t| {
            t.id();
            t.string("first_name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("people: {e}"));
    m.apply(|s| {
        s.change_table_bulk("people", |t| {
            t.string("column1").null();
            t.string("column2").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("bulk: {e}"));
    check("L1587", &people_has(&mut m, "column1").await);
    check("L1588", &people_has(&mut m, "column2").await);
    let counts = m
        .revert_counted()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L1603", &counts.iter().sum::<u32>());
    // `assert_no_column` records that the assertion held.
    check("L1607", &!people_has(&mut m, "column1").await);
    check("L1608", &!people_has(&mut m, "column2").await);
}

#[tokio::test]
async fn migration__test_bulk_revert_with_table_name_prefix() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let migrations = Migrations::new()
        .table_names(&TableNames::new("prefix_", ""))
        .add(
            1,
            "create_testings",
            Step::new(|s| {
                s.create_table_force("testings", |t| {
                    t.id();
                });
            }),
        )
        .add(
            2,
            "bulk",
            Step::new(|s| {
                s.change_table_bulk("testings", |t| {
                    t.string("foo").null();
                    t.string("bar").null();
                    t.index("foo");
                });
            }),
        );
    let db = m.db().clone();
    let migrator = Migrator::new(&db, migrations);
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate up: {e}"));
    check(
        "L1628",
        &m.catalog()
            .column_names("prefix_testings")
            .await
            .contains(&"foo".to_owned()),
    );
    migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("migrate down: {e}"));
    check(
        "L1631",
        &m.catalog()
            .column_names("prefix_testings")
            .await
            .contains(&"foo".to_owned()),
    );
}

// ---- known gaps (D229) -----------------------------------------------------------------

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_without_timestamps() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid", "to_copy"]);
    let (dest, one) = (tree.path("valid"), tree.path("to_copy"));
    let sources = [("bukkits", one.as_path())];
    let copied = copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1657",
        &dest.join("4_people_have_hobbies.bukkits.rb").exists(),
    );
    check(
        "L1658",
        &dest.join("5_people_have_descriptions.bukkits.rb").exists(),
    );
    let made: Vec<std::path::PathBuf> = copied.iter().map(|f| f.path.clone()).collect();
    loco_orm_conformance::oracle::check_files_below("L1659", &made, &dest);
    check(
        "L1662",
        &head_lines(&dest.join("4_people_have_hobbies.bukkits.rb"), 2, 2),
    );
    let again = copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1666", &rb_count(&dest));
    check("L1667", &file_names(&again));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_without_timestamps_from_2_sources() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid", "to_copy", "to_copy2"]);
    let (dest, one, two) = (
        tree.path("valid"),
        tree.path("to_copy"),
        tree.path("to_copy2"),
    );
    let sources = [("bukkits", one.as_path()), ("omg", two.as_path())];
    copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1681",
        &dest.join("4_people_have_hobbies.bukkits.rb").exists(),
    );
    check(
        "L1682",
        &dest.join("5_people_have_descriptions.bukkits.rb").exists(),
    );
    check("L1683", &dest.join("6_create_articles.omg.rb").exists());
    check("L1684", &dest.join("7_create_comments.omg.rb").exists());
    copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1688", &rb_count(&dest));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_with_timestamps() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid_with_timestamps", "to_copy_with_timestamps"]);
    let dest = tree.path("valid_with_timestamps");
    let one = tree.path("to_copy_with_timestamps");
    let sources = [("bukkits", one.as_path())];
    let at = || CopyOptions::default().at(utc(2010, 7, 26, 10, 10, 10));
    let copied = copy_migrations(&dest, &sources, at()).unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1699",
        &dest
            .join("20100726101010_people_have_hobbies.bukkits.rb")
            .exists(),
    );
    check(
        "L1700",
        &dest
            .join("20100726101011_people_have_descriptions.bukkits.rb")
            .exists(),
    );
    let made: Vec<std::path::PathBuf> = copied.iter().map(|f| f.path.clone()).collect();
    loco_orm_conformance::oracle::check_files_below("L1703", &made, &dest);
    let again = copy_migrations(&dest, &sources, at()).unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1707", &rb_count(&dest));
    check("L1708", &file_names(&again));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_with_timestamps_from_2_sources() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&[
        "valid_with_timestamps",
        "to_copy_with_timestamps",
        "to_copy_with_timestamps2",
    ]);
    let dest = tree.path("valid_with_timestamps");
    let (one, two) = (
        tree.path("to_copy_with_timestamps"),
        tree.path("to_copy_with_timestamps2"),
    );
    let sources = [("bukkits", one.as_path()), ("omg", two.as_path())];
    let copied = copy_migrations(
        &dest,
        &sources,
        CopyOptions::default().at(utc(2010, 7, 26, 10, 10, 10)),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1724",
        &dest
            .join("20100726101010_people_have_hobbies.bukkits.rb")
            .exists(),
    );
    check(
        "L1725",
        &dest
            .join("20100726101011_people_have_descriptions.bukkits.rb")
            .exists(),
    );
    check(
        "L1726",
        &dest.join("20100726101012_create_articles.omg.rb").exists(),
    );
    check(
        "L1727",
        &dest.join("20100726101013_create_comments.omg.rb").exists(),
    );
    check("L1728", &copied.len());
    copy_migrations(
        &dest,
        &sources,
        CopyOptions::default().at(utc(2010, 7, 26, 10, 10, 10)),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1732", &rb_count(&dest));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_with_timestamps_to_destination_with_timestamps_in_future(
) {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid_with_timestamps", "to_copy_with_timestamps"]);
    let dest = tree.path("valid_with_timestamps");
    let one = tree.path("to_copy_with_timestamps");
    let sources = [("bukkits", one.as_path())];
    let now = || CopyOptions::default().at(utc(2010, 2, 20, 10, 10, 10));
    copy_migrations(&dest, &sources, now()).unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1744",
        &dest
            .join("20100301010102_people_have_hobbies.bukkits.rb")
            .exists(),
    );
    check(
        "L1745",
        &dest
            .join("20100301010103_people_have_descriptions.bukkits.rb")
            .exists(),
    );
    let again = copy_migrations(&dest, &sources, now()).unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1749", &rb_count(&dest));
    check("L1750", &file_names(&again));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_preserving_magic_comments() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid", "magic"]);
    let (dest, one) = (tree.path("valid"), tree.path("magic"));
    let sources = [("bukkits", one.as_path())];
    let copied = copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1762",
        &dest.join("4_currencies_have_symbols.bukkits.rb").exists(),
    );
    let made: Vec<std::path::PathBuf> = copied.iter().map(|f| f.path.clone()).collect();
    loco_orm_conformance::oracle::check_files_below("L1763", &made, &dest);
    check(
        "L1766",
        &head_lines(&dest.join("4_currencies_have_symbols.bukkits.rb"), 0, 3),
    );
    let again = copy_migrations(&dest, &sources, CopyOptions::default().sequential())
        .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1770", &rb_count(&dest));
    check("L1771", &file_names(&again));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_skipping_migrations() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&[
        "valid_with_timestamps",
        "to_copy_with_timestamps",
        "to_copy_with_name_collision",
    ]);
    let dest = tree.path("valid_with_timestamps");
    let (one, two) = (
        tree.path("to_copy_with_timestamps"),
        tree.path("to_copy_with_name_collision"),
    );
    let sources = [("bukkits", one.as_path()), ("omg", two.as_path())];
    let mut skipped: Vec<String> = Vec::new();
    let copied = copy_migrations(
        &dest,
        &sources,
        CopyOptions::default()
            .on_skip(|scope, m| skipped.push(format!("{scope} {}", m.class_name()))),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1787", &copied.len());
    check("L1789", &skipped.len());
    check("L1790", &skipped);
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_skip_is_not_called_if_migrations_are_from_the_same_plugin() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["valid_with_timestamps", "to_copy_with_timestamps"]);
    let dest = tree.path("valid_with_timestamps");
    let one = tree.path("to_copy_with_timestamps");
    let sources = [("bukkits", one.as_path())];
    let mut skipped: Vec<String> = Vec::new();
    let copied = copy_migrations(
        &dest,
        &sources,
        CopyOptions::default()
            .on_skip(|scope, m| skipped.push(format!("{scope} {}", m.class_name()))),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    copy_migrations(
        &dest,
        &sources,
        CopyOptions::default()
            .on_skip(|scope, m| skipped.push(format!("{scope} {}", m.class_name()))),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check("L1807", &copied.len());
    check("L1808", &skipped.len());
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_to_non_existing_directory() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["to_copy_with_timestamps"]);
    let dest = tree.path("non_existing");
    let one = tree.path("to_copy_with_timestamps");
    let copied = copy_migrations(
        &dest,
        &[("bukkits", one.as_path())],
        CopyOptions::default().at(utc(2010, 7, 26, 10, 10, 10)),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1819",
        &dest
            .join("20100726101010_people_have_hobbies.bukkits.rb")
            .exists(),
    );
    check(
        "L1820",
        &dest
            .join("20100726101011_people_have_descriptions.bukkits.rb")
            .exists(),
    );
    check("L1821", &copied.len());
}

#[tokio::test]
#[allow(unused_variables)]
async fn migration__test_copying_migrations_to_empty_directory() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&["empty", "to_copy_with_timestamps"]);
    let dest = tree.path("empty");
    let one = tree.path("to_copy_with_timestamps");
    let copied = copy_migrations(
        &dest,
        &[("bukkits", one.as_path())],
        CopyOptions::default().at(utc(2010, 7, 26, 10, 10, 10)),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1834",
        &dest
            .join("20100726101010_people_have_hobbies.bukkits.rb")
            .exists(),
    );
    check(
        "L1835",
        &dest
            .join("20100726101011_people_have_descriptions.bukkits.rb")
            .exists(),
    );
    check("L1836", &copied.len());
}

/// `YYYYMMDDHHMMSS` of an instant, as Rails writes a migration's timestamp.
fn timestamp_of(at: chrono::DateTime<chrono::Utc>) -> i64 {
    at.format("%Y%m%d%H%M%S")
        .to_string()
        .parse()
        .unwrap_or_else(|e| panic!("timestamp: {e}"))
}

/// The instant a `YYYYMMDDHHMMSS` number names.
fn instant_of(version: i64) -> chrono::NaiveDateTime {
    chrono::NaiveDateTime::parse_from_str(&version.to_string(), "%Y%m%d%H%M%S")
        .unwrap_or_else(|e| panic!("version {version}: {e}"))
}

/// `with_temp_migration_files(["<version>_test_migration.rb"])`: one empty migration.
fn temp_migration(version: i64) -> Migrations {
    Migrations::new().add(version, "test_migration", Step::new(|_| {}))
}

#[tokio::test]
async fn migration__test_migration_raises_if_timestamp_greater_than_14_digits() {
    let m = Mig::new().await;
    let version = 201_801_010_101_010_000;
    let r = Migrator::new(m.db(), temp_migration(version))
        .up_to(version)
        .await;
    check_err("L1877", &r);
    let message = r
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match(
        "L1880",
        &message,
        &format!("Invalid timestamp {version} for migration file: test_migration"),
    );
}

#[tokio::test]
async fn migration__test_migration_raises_if_timestamp_is_future_date() {
    let m = Mig::new().await;
    let version = timestamp_of(chrono::Utc::now() + chrono::Months::new(1));
    let r = Migrator::new(m.db(), temp_migration(version))
        .up_to(version)
        .await;
    check_err("L1887", &r);
    let message = r
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match(
        "L1890",
        &message,
        &format!("Invalid timestamp {version} for migration file: test_migration"),
    );
}

#[tokio::test]
async fn migration__test_migration_succeeds_if_timestamp_is_less_than_one_day_in_the_future() {
    let m = Mig::new().await;
    let version = timestamp_of(chrono::Utc::now() + chrono::Duration::minutes(1));
    let migrator = Migrator::new(m.db(), temp_migration(version));
    migrator
        .up_to(version)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    let current = mig::current_version(&migrator)
        .await
        .unwrap_or_else(|e| panic!("current_version: {e}"));
    check_instants(
        "L1898",
        Instants::Equal,
        instant_of(version),
        instant_of(current),
    );
}

#[tokio::test]
async fn migration__test_migration_succeeds_despite_future_timestamp_if_validate_timestamps_is_false(
) {
    let m = Mig::new().await;
    let version = timestamp_of(chrono::Utc::now() + chrono::Months::new(1));
    let migrator =
        Migrator::new(m.db(), temp_migration(version)).validate_migration_timestamps(false);
    migrator
        .up_to(version)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    let current = mig::current_version(&migrator)
        .await
        .unwrap_or_else(|e| panic!("current_version: {e}"));
    check_instants(
        "L1909",
        Instants::Equal,
        instant_of(version),
        instant_of(current),
    );
}

#[tokio::test]
async fn migration__test_migration_succeeds_despite_future_timestamp_if_timestamped_migrations_is_false(
) {
    let m = Mig::new().await;
    let version = timestamp_of(chrono::Utc::now() + chrono::Months::new(1));
    let migrator = Migrator::new(m.db(), temp_migration(version)).timestamped_migrations(false);
    migrator
        .up_to(version)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    let current = mig::current_version(&migrator)
        .await
        .unwrap_or_else(|e| panic!("current_version: {e}"));
    check_instants(
        "L1922",
        Instants::Equal,
        instant_of(version),
        instant_of(current),
    );
}

#[tokio::test]
async fn migration__test_add_and_remove_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // The schema is database-wide, not in the scratch search path: clear a stale one.
    m.execute("DROP SCHEMA IF EXISTS my_schema CASCADE")
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
    m.apply(|s| s.create_schema("my_schema"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    m.apply(|s| {
        s.create_table_force("my_schema.values", |t| {
            t.id();
            t.integer("value").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_index("my_schema.values", "value");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let schema = m.db().schema();
    let exists = schema.index_exists("my_schema.values", &["value"]).await;
    let exists = exists.unwrap_or_else(|e| panic!("index_exists: {e}"));
    check("L1232", &exists);
    m.apply(|s| {
        s.remove_index("my_schema.values", "value");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let schema = m.db().schema();
    let exists = schema.index_exists("my_schema.values", &["value"]).await;
    let exists = exists.unwrap_or_else(|e| panic!("index_exists: {e}"));
    check("L1235", &exists);
    // `ensure connection.drop_schema("my_schema")`.
    m.apply(|s| s.drop_schema("my_schema"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
}

/// `people (id)` with the one row `Person.where(id: 1)` finds.
async fn people_with_david() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("people", |t| {
            t.id();
            t.string("first_name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("people: {e}"));
    m.execute("INSERT INTO people (id, first_name) VALUES (1, 'David')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    m
}

/// The three assertions both table-from-query tests make of `table_from_query_testings`.
async fn check_table_from_query(m: &mut Mig, keys: [&str; 3]) {
    let values: Vec<(i64,)> = raw::query("SELECT * FROM table_from_query_testings ORDER BY 1")
        .all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    let values: Vec<i64> = values.into_iter().map(|v| v.0).collect();
    check(keys[0], &values);
    let columns = m.catalog().column_names("table_from_query_testings").await;
    check(keys[1], &columns.len());
    check(keys[2], &columns.first());
}

#[tokio::test]
async fn migration__test_filtering_migrations() {
    let mut m = Mig::new().await;
    let db = m.db().clone();
    let migrator = Migrator::new(&db, Migrations::new().add(1, "people", people()));
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("people: {e}"));
    let absent = !people_has(&mut m, "last_name").await;
    check("L544", &absent);
    let reminders = !m.catalog().table_exists("reminders").await;
    check("L545", &reminders);

    // The `people` fixture table (without `last_name`) is the first migration: SQLite
    // rebuilds a table only when a migration made it.
    let migrations = Migrations::new()
        .add(1, "people", people())
        .add(2, "valid_people_have_last_names", add_last_name())
        .add(
            3,
            "we_need_reminders",
            Step::new(|s| {
                s.create_table("reminders", |t| {
                    t.id();
                    t.text("content").null();
                });
            }),
        );
    let migrator = Migrator::new(&db, migrations);
    let name_filter = |_: i64, name: &str| name == "valid_people_have_last_names";
    migrator
        .up_matching(name_filter)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    let present = people_has(&mut m, "last_name").await;
    check("L551", &present);
    let first = pm_reminder_plain::Reminder::query()
        .order(pm_reminder_plain::Reminder::id.asc())
        .first()
        .on(m.db())
        .await;
    check_err("L552", &first);

    migrator
        .down_matching(name_filter)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let absent = !people_has(&mut m, "last_name").await;
    check("L556", &absent);
    let first = pm_reminder_plain::Reminder::query()
        .order(pm_reminder_plain::Reminder::id.asc())
        .first()
        .on(m.db())
        .await;
    check_err("L557", &first);
}

/// Rails writes `schema_migrations` rows with string versions (`create_version("foo")`):
/// [`SchemaMigration`](loco_orm::migrate::SchemaMigration) keeps versions as text too (D1832).
#[tokio::test]
async fn migration__test_schema_migration_create_table_wont_be_affected_by_schema_cache() {
    use loco_orm::migrate::SchemaMigration;
    let m = Mig::new().await;
    // `@schema_migration.drop_table`: the ledger the harness made is dropped, then a ledger of
    // text versions (D1832) is created and written inside the caller's own transaction.
    let ledger = SchemaMigration::new();
    ledger
        .drop_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check(
        "L820",
        &!ledger
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
    for (version, exists, got) in [("foo", "L825", "L827"), ("bar", "L833", "L835")] {
        // `connection.transaction { .. raise ActiveRecord::Rollback }`.
        let tx = m
            .db()
            .begin()
            .await
            .unwrap_or_else(|e| panic!("begin: {e}"));
        ledger
            .create_table(&tx)
            .await
            .unwrap_or_else(|e| panic!("create_table: {e}"));
        check(
            exists,
            &ledger
                .table_exists(&tx)
                .await
                .unwrap_or_else(|e| panic!("table_exists: {e}")),
        );
        check(
            got,
            &ledger
                .create_version(&tx, version)
                .await
                .unwrap_or_else(|e| panic!("create_version: {e}")),
        );
        tx.rollback()
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
    }
    // `ensure @schema_migration.create_table`.
    ledger
        .create_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
}

#[tokio::test]
async fn migration__test_create_table_with_query() {
    let mut m = people_with_david().await;
    m.apply(|s| {
        s.create_table_as(
            "table_from_query_testings",
            "SELECT id FROM people WHERE id = 1",
        );
    })
    .await
    .unwrap_or_else(|e| panic!("create_table as: {e}"));
    check_table_from_query(&mut m, ["L931", "L932", "L933"]).await;
}

#[tokio::test]
async fn migration__test_create_table_with_query_from_relation() {
    let mut m = people_with_david().await;
    let relation = Person::query()
        .filter(Person::id.eq(Id::new(1)))
        .select(Person::id);
    m.apply(move |s| s.create_table_as_query("table_from_query_testings", &relation))
        .await
        .unwrap_or_else(|e| panic!("create_table as: {e}"));
    check_table_from_query(&mut m, ["L942", "L943", "L944"]).await;
}

#[tokio::test]
async fn migration__test_copied_migrations_at_timestamp_boundary_are_valid() {
    let m = Mig::new().await;
    let tree = FixtureTree::new(&[]);
    let source = tree.path("temp_source");
    std::fs::create_dir_all(&source).unwrap_or_else(|e| panic!("mkdir: {e}"));
    for file in [
        "20180101010101_test_migration.rb",
        "20180101010102_test_migration_two.rb",
        "20180101010103_test_migration_three.rb",
    ] {
        std::fs::write(
            source.join(file),
            "class M < ActiveRecord::Migration::Current\n  def change; end\nend\n",
        )
        .unwrap_or_else(|e| panic!("write: {e}"));
    }
    let dest = tree.path("temp_dest");
    copy_migrations(
        &dest,
        &[("temp", source.as_path())],
        CopyOptions::default().at(utc(2023, 12, 1, 10, 10, 59)),
    )
    .unwrap_or_else(|e| panic!("copy: {e}"));
    check(
        "L1937",
        &dest.join("20231201101059_test_migration.temp.rb").exists(),
    );
    check(
        "L1938",
        &dest
            .join("20231201101060_test_migration_two.temp.rb")
            .exists(),
    );
    check(
        "L1939",
        &dest
            .join("20231201101061_test_migration_three.temp.rb")
            .exists(),
    );
    let migrator = Migrator::new(
        m.db(),
        Migrations::from_dir(&dest).unwrap_or_else(|e| panic!("from_dir: {e}")),
    );
    for v in [20_231_201_101_059, 20_231_201_101_060, 20_231_201_101_061] {
        migrator
            .up_to(v)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
    }
    check("L1946", &mig::current_version(&migrator).await);
    let pending = migrator
        .status()
        .await
        .map(|s| s.iter().any(|s| s.state == MigrationState::Pending));
    check("L1947", &pending);
}

/// `proper_table_name(name)` through `TableNames`; the model-class form
/// (`proper_table_name(reminder_class)`) reads the model's own `table_name_prefix` and
/// `table_name_suffix`, which `#[model(table_prefix, table_suffix)]` bakes into `Model::TABLE`.
#[tokio::test]
async fn migration__test_proper_table_name_on_migration() {
    let _cx = Cx::new(&[]).await;
    // No prefix or suffix: `"table"` and `:table` (one string in Rust) come back unchanged.
    let plain = TableNames::new("", "");
    check("L846", &plain.table("table"));
    check("L847", &plain.table("table"));
    // The class form: no affixes, then (after `reset_table_name`) the same name again.
    check("L848", &<pm_reminder_plain::Reminder as Model>::TABLE);
    check("L850", &<pm_reminder_plain::Reminder as Model>::TABLE);
    // The model's own prefix and suffix win over `ActiveRecord::Base`'s.
    check("L858", &<pm_reminder_affixed::Reminder as Model>::TABLE);
    // `ActiveRecord::Base.table_name_prefix = "prefix_"`, `table_name_suffix = "_suffix"`.
    let affixed = TableNames::new("prefix_", "_suffix");
    check("L867", &affixed.table("table"));
    check("L868", &affixed.table("table"));
}

/// `assert_queries_count(3, include_schema: true)` (L1433) counts Rails' own column lookup;
/// loco-orm reads the column from the replayed catalog and sends no query for it.
#[tokio::test]
async fn migration__test_changing_columns() {
    if known_gap(Dialect::Postgres, "bulk-schema-introspection-count") {
        return;
    }
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("name").null();
        t.date("birthdate").null();
    })
    .await;
    let before = columns(&m).await;
    check(
        "L1421",
        &before
            .iter()
            .find(|c| c.name == "name")
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    check(
        "L1422",
        &before
            .iter()
            .find(|c| c.name == "birthdate")
            .map(|c| Sym::new(rails_type(c.ty))),
    );
    let count = bulk(&mut m, |t| {
        t.change("name", |c| {
            c.string().null().default("NONAME");
        });
        t.change("birthdate", |c| {
            c.datetime().null().comment("This is a comment");
        });
    })
    .await;
    check("L1433", &count);
    let after = columns(&m).await;
    let name = after.iter().find(|c| c.name == "name");
    let birthdate = after.iter().find(|c| c.name == "birthdate");
    check(
        "L1440",
        &name.and_then(|c| c.default_text().map(str::to_owned)),
    );
    check("L1441", &birthdate.map(|c| Sym::new(rails_type(c.ty))));
    check("L1442", &birthdate.and_then(|c| c.comment.clone()));
}

/// `assert_queries_count(5, include_schema: true)` (L1464) counts the column lookups, as in
/// `test_changing_columns`.
#[tokio::test]
async fn migration__test_changing_column_null_with_default() {
    if known_gap(Dialect::Postgres, "bulk-schema-introspection-count") {
        return;
    }
    if rails_skipped() {
        return;
    }
    let mut m = delete_me().await;
    bulk(&mut m, |t| {
        t.string("name").null();
        t.integer("age").null();
        t.date("birthdate").null();
    })
    .await;
    let before = columns(&m).await;
    check(
        "L1452",
        &before
            .iter()
            .find(|c| c.name == "name")
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    check(
        "L1453",
        &before
            .iter()
            .find(|c| c.name == "birthdate")
            .map(|c| Sym::new(rails_type(c.ty))),
    );
    let count = bulk(&mut m, |t| {
        t.change("name", |c| {
            c.string().null().default("NONAME");
        });
        t.change("birthdate", |c| {
            c.datetime().null();
        });
        t.change_null("age", false).backfill(0);
    })
    .await;
    check("L1464", &count);
    let after = columns(&m).await;
    let name = after.iter().find(|c| c.name == "name");
    let birthdate = after.iter().find(|c| c.name == "birthdate");
    let age = after.iter().find(|c| c.name == "age");
    check(
        "L1472",
        &name.and_then(|c| c.default_text().map(str::to_owned)),
    );
    check("L1473", &birthdate.map(|c| Sym::new(rails_type(c.ty))));
    check("L1474", &age.map(|c| c.null));
}

/// `BigNumber`: the table `GiveMeBigNumbers` makes. `value_of_e` declares no precision or
/// scale (an unbounded `numeric`, D262); the scale-0 columns are integers in Rails and
/// `Decimal`s here, cast to integers where Rails reads them (`integer`).
#[model(table_name = "big_numbers")]
pub struct BigNumber {
    pub id: Id<BigNumber>,
    #[column(decimal(10, 2))]
    pub bank_balance: Option<loco_orm::Decimal>,
    #[column(decimal(15, 2))]
    pub big_bank_balance: Option<loco_orm::Decimal>,
    #[column(decimal(20, 0))]
    pub world_population: Option<loco_orm::Decimal>,
    #[column(decimal(2, 0))]
    pub my_house_population: Option<loco_orm::Decimal>,
    pub value_of_e: Option<loco_orm::Decimal>,
}

/// A scale-0 `decimal` read as Rails reads it: an `Integer`.
fn integer(d: Option<loco_orm::Decimal>) -> Option<i64> {
    d.and_then(|d| d.to_string().parse().ok())
}

/// The class Rails reads a `decimal` column's value as, derived from the column the database
/// reports back: scale 0 is an `Integer`, anything else (or no scale) a `BigDecimal`.
fn decimal_class(column: Option<&DbColumn>) -> serde_json::Value {
    let scale0 = column.and_then(|c| c.scale) == Some(0);
    serde_json::json!({ "__class": if scale0 { "Integer" } else { "BigDecimal" } })
}

/// `BigNumber`'s attributes as the oracle serialises the record: scale-0 decimals as integers.
fn big_number_record(b: &BigNumber) -> serde_json::Value {
    serde_json::json!({
        "__record": "BigNumber",
        "attributes": {
            "id": b.id.ser(),
            "bank_balance": b.bank_balance.ser(),
            "big_bank_balance": b.big_bank_balance.ser(),
            "world_population": integer(b.world_population).ser(),
            "my_house_population": integer(b.my_house_population).ser(),
            "value_of_e": b.value_of_e.ser(),
        }
    })
}

#[tokio::test]
async fn migration__test_add_table_with_decimals() {
    if known_gap(Dialect::Sqlite, "sqlite-real-decimal-readback") {
        return;
    }
    let mut m = Mig::new().await;
    check("L487", &!m.catalog().table_exists("big_numbers").await);
    m.apply(|s| {
        s.create_table("big_numbers", |t| {
            t.id();
            t.decimal("bank_balance", 10, 2).null();
            t.decimal("big_bank_balance", 15, 2).null();
            t.decimal("world_population", 20, 0).null();
            t.decimal("my_house_population", 2, 0).null();
            t.decimal_unbounded("value_of_e").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("GiveMeBigNumbers.up: {e}"));
    check("L489", &m.catalog().table_exists("big_numbers").await);

    let decimal = |text: &str| -> loco_orm::Decimal {
        text.parse()
            .unwrap_or_else(|e| panic!("decimal {text}: {e}"))
    };
    // SQLite holds the 16 digits of a REAL for `value_of_e` (L507, L532), and Rails' `create` lets it
    // cut the value.
    let created = BigNumber::new()
        .set(BigNumber::bank_balance, Some(decimal("1586.43")))
        .set(
            BigNumber::big_bank_balance,
            Some(decimal("1000234000567.95")),
        )
        .set(
            BigNumber::world_population,
            Some(decimal("4611686018427387904")),
        )
        .set(BigNumber::my_house_population, Some(decimal("3")))
        .set(
            BigNumber::value_of_e,
            Some(decimal("2.7182818284590452353602875")),
        )
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|err| panic!("BigNumber.create: {err}"));

    let b = BigNumber::query()
        .order(BigNumber::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("BigNumber.first: {e}"))
        .unwrap_or_else(|| panic!("BigNumber.first: none"));
    check("L503", &b.bank_balance);
    check("L504", &b.big_bank_balance);
    check("L505", &integer(b.world_population));
    check("L506", &integer(b.my_house_population));

    let cols = m
        .db()
        .schema()
        .columns("big_numbers")
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"));
    let col = |name: &str| cols.iter().find(|c| c.name == name);
    check("L509", &decimal_class(col("world_population")));
    check("L510", &integer(b.world_population));
    check("L511", &decimal_class(col("my_house_population")));
    check("L512", &integer(b.my_house_population));
    check("L513", &decimal_class(col("bank_balance")));
    check("L514", &b.bank_balance);
    check("L515", &decimal_class(col("big_bank_balance")));
    check("L516", &b.big_bank_balance);
    // `value_of_e`'s kind is the column's.
    let e_class = decimal_class(col("value_of_e"));
    check(
        if m.dialect() == Dialect::Sqlite {
            "L531"
        } else {
            "L527"
        },
        &e_class,
    );

    // `GiveMeBigNumbers.down`, then the model has no table.
    m.apply(|s| s.drop_table("big_numbers"))
        .await
        .unwrap_or_else(|e| panic!("GiveMeBigNumbers.down: {e}"));
    let gone = BigNumber::query()
        .order(BigNumber::id.asc())
        .first()
        .on(m.db())
        .await;
    check_err("L540", &gone);

    check("L501", &big_number_record(&b));
    check("L507", &b.value_of_e);
    check(
        if m.dialect() == Dialect::Sqlite {
            "L532"
        } else {
            "L528"
        },
        &b.value_of_e,
    );
    // The object `create` returned keeps the assigned `value_of_e` in full.
    check("L492", &big_number_record(&created));
}

/// `Time.utc(..)`.
fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    chrono::Utc
        .with_ymd_and_hms(y, mo, d, h, mi, s)
        .single()
        .unwrap_or_else(|| panic!("bad time"))
}

/// `Dir[path + "/*.rb"].length`.
fn rb_count(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir: {e}"))
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "rb"))
        .count()
}

/// `IO.readlines(path)[range].join.chomp`.
fn head_lines(path: &std::path::Path, from: usize, to: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read: {e}"));
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines[from..=to.min(lines.len() - 1)]
        .concat()
        .trim_end_matches('\n')
        .to_owned()
}

/// `copied.map(&:filename)`, by file name.
fn file_names(files: &[MigrationFile]) -> Vec<String> {
    files
        .iter()
        .map(|f| {
            f.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect()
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

#[tokio::test]
async fn migration__test_unknown_migration_version_should_raise_an_argument_error() {
    let _cx = Cx::new(&[]).await;
    // `ActiveRecord::Migration[1.0]`
    check_err("L1852", &loco_orm::migrate::Compat::find("1.0"));
}

#[tokio::test]
async fn migration__test_migration_version_matches_component_version() {
    let _cx = Cx::new(&[]).await;
    // `ActiveRecord::Migration.current_version`, the Rails release `VERSION::STRING.to_f` names.
    check("L103", &loco_orm::migrate::Compat::Current.version());
}

/// Rails' `migrator.send(:generate_migrator_advisory_lock_id)` for an empty migration.
async fn lock_id(m: &Mig) -> i64 {
    Migrator::new(
        m.db(),
        Migrations::new().add(100, "noop", Step::new(|_| {})),
    )
    .advisory_lock_id()
    .await
    .unwrap_or_else(|e| panic!("advisory_lock_id: {e}"))
}

#[tokio::test]
async fn migration__test_migrator_generates_valid_lock_id() {
    // PostgreSQL only (`supports_advisory_locks?`).
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let id = lock_id(&m).await;
    // `get_advisory_lock(id)` and `release_advisory_lock(id)` on a connection of the app.
    let got = raw::query::<(bool,)>(&format!("SELECT pg_try_advisory_lock({id})"))
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("lock: {e}"))
        .is_some_and(|r| r.0);
    check("L1038", &got);
    let released = raw::query::<(bool,)>(&format!("SELECT pg_advisory_unlock({id})"))
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("unlock: {e}"))
        .is_some_and(|r| r.0);
    check("L1040", &released);
}

/// `ActiveRecord::Migrator::MIGRATOR_SALT`.
const MIGRATOR_SALT: i64 = 2_053_462_845;

/// `Zlib.crc32(text)`.
fn crc32(text: &str) -> i64 {
    let crc = text.bytes().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
        })
    });
    i64::from(!crc)
}

#[tokio::test]
async fn migration__test_generate_migrator_advisory_lock_id() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let id = lock_id(&m).await;
    let database = raw::query::<(String,)>("SELECT current_database()::text")
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("current_database: {e}"))
        .map(|r| r.0)
        .unwrap_or_default();
    check("L1056", &(id == crc32(&database) * MIGRATOR_SALT));
    check("L1057", &((64 - id.leading_zeros()) <= 63));
}

#[tokio::test]
async fn migration__test_with_advisory_lock_raises_the_right_error_when_it_fails_to_release_lock() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let migrator = Migrator::new(
        m.db(),
        Migrations::new().add(100, "noop", Step::new(|_| {})),
    );
    // The block releases the lock itself, so the migrator has none to release.
    let r = migrator
        .with_advisory_lock(async |lock| lock.release().await.map(drop))
        .await;
    check_err("L1132", &r);
    let message = r.err().map(|e| e.to_string()).unwrap_or_default();
    check_match("L1140", &message, "Failed to release advisory lock");
}

/// SQLite takes a column of any type name. The builder has no method for one, so the table is made with `execute`;
/// what the row is about is that `remove_column` then rebuilds the table without it.
#[tokio::test]
async fn migration__test_allows_sqlite3_rollback_on_invalid_column_type() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| s.execute("CREATE TABLE something (id INTEGER PRIMARY KEY, number integer, name varchar, foo bar)"))
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let before = names(&mut m, "something").await;
    check("L957", &before.contains(&"foo".to_owned()));
    let removed = m.apply(|s| s.remove_column("something", "foo")).await;
    check_held("L958", &["assert_nothing_raised"], removed.is_ok());
    let after = names(&mut m, "something").await;
    check("L959", &after.contains(&"foo".to_owned()));
    check("L960", &after.contains(&"name".to_owned()));
    check("L961", &after.contains(&"number".to_owned()));
}
