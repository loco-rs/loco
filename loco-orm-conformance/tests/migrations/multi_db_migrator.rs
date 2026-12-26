//! `multi_db_migrator_test.rb`.
//!
//! Rails' two connections (`@pool_a`, `@pool_b`) are two scratch databases here,
//! each with its own `schema_migrations` (here one scratch database whose table is dropped between the two). The fixture directories are `valid/` (three
//! migrations) and `to_copy/` (two); see `migrator.rs` for the single-database ports.
use loco_orm::migrate::{MigrationState, Migrations, Migrator, SchemaMigration, Status};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::{self, Mig, Step};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

fn named(list: &[(i64, &str)]) -> Migrations {
    list.iter().fold(Migrations::new(), |m, (v, name)| {
        m.add(*v, name, Step::new(|_| {}))
    })
}

fn sensors(count: i64) -> Migrations {
    (1..=count).fold(Migrations::new(), |m, v| {
        m.add(v, &format!("sensor_{v}"), Step::new(|_| {}))
    })
}

/// `@path_a`: `db/migrate/valid`.
fn valid() -> Migrations {
    named(&[
        (1, "valid_people_have_last_names"),
        (2, "we_need_reminders"),
        (3, "innocent_jointable"),
    ])
}

/// `@path_b`: `db/migrate/to_copy`.
fn to_copy() -> Migrations {
    named(&[(1, "people_have_hobbies"), (2, "people_have_descriptions")])
}

/// `@schema_migration.create_version(v)`: record a version without running it.
async fn create_version(m: &Mig, version: i64) {
    Migrator::new(m.db(), Migrations::new())
        .up()
        .await
        .unwrap_or_else(|e| panic!("schema_migrations: {e}"));
    m.execute(&format!(
        "INSERT INTO schema_migrations (version, name, applied_at) \
         VALUES ({version}, 'v{version}', CURRENT_TIMESTAMP)"
    ))
    .await
    .unwrap_or_else(|e| panic!("create_version: {e}"));
}

/// The second pool: only one scratch database exists per test, so `@pool_b` is the same
/// one with its `schema_migrations` dropped.
async fn reset(m: &Mig) {
    m.execute("DROP TABLE IF EXISTS schema_migrations")
        .await
        .unwrap_or_else(|e| panic!("reset: {e}"));
}

fn camelize(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| {
                f.to_uppercase().collect::<String>() + c.as_str()
            })
        })
        .collect()
}

fn humanize(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

fn migrations_status(statuses: &[Status]) -> Vec<[String; 3]> {
    statuses
        .iter()
        .map(|s| {
            let (state, name) = match s.state {
                MigrationState::Pending => ("down", humanize(&s.name)),
                MigrationState::Missing => ("up", "********** NO FILE **********".to_owned()),
                _ => ("up", humanize(&s.name)),
            };
            [state.to_owned(), format!("{:03}", s.version), name]
        })
        .collect()
}

async fn all_versions(migrator: &Migrator<'_>) -> loco_orm::Result<Vec<i64>> {
    Ok(migrator
        .status()
        .await?
        .iter()
        .filter(|s| s.state != MigrationState::Pending)
        .map(|s| s.version)
        .collect())
}

/// `[version, Name.camelize]` of each migration the code defines, in order.
async fn found(migrations: Migrations, m: &Mig) -> Vec<(i64, String)> {
    Migrator::new(m.db(), migrations)
        .status()
        .await
        .unwrap_or_else(|e| panic!("status: {e}"))
        .iter()
        .map(|s| (s.version, camelize(&s.name)))
        .collect()
}

/// Rails' `ARUnit2Model`, the abstract class of the second database.
const ARUNIT2: Base = Base("ARUnit2Model");

#[tokio::test]
async fn multi_db_migrator__test_schema_migration_is_different_for_different_connections() {
    let a = Mig::new().await;
    let b = a.secondary().await;
    // `pool.schema_migration.create_table`, then a version in the first alone: each pool has its own ledger.
    let ledger = SchemaMigration::new();
    for m in [&a, &b] {
        ledger.create_table(m.db()).await.unwrap();
    }
    ledger.create_version(a.db(), "1").await.unwrap();
    let (of_a, of_b) = (
        ledger.versions(a.db()).await.unwrap(),
        ledger.versions(b.db()).await.unwrap(),
    );
    check_held("L72", &["refute_equal"], of_a.len() == 1 && of_b.is_empty());
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, a.db().clone())
        .connect(ARUNIT2, ShardKey::DEFAULT, b.db().clone());
    let pool = |base| registry.route(base, &Scope::new()).unwrap();
    let (pool_a, pool_b) = (pool(Base::ROOT), pool(ARUNIT2));
    check_held(
        "L73",
        &["refute_equal"],
        pool_a.pool_id() != pool_b.pool_id()
            && pool_a.pool_id() == a.db().pool_id(Role::Writing)
            && pool_b.pool_id() == b.db().pool_id(Role::Writing),
    );
    check("L74", &registry.connection_specification_name(Base::ROOT).0);
    check("L75", &registry.connection_specification_name(ARUNIT2).0);
}

#[tokio::test]
async fn multi_db_migrator__test_finds_migrations() {
    let a = Mig::new().await;
    for (i, (version, name)) in found(valid(), &a).await.iter().enumerate() {
        check(&format!("L80#{i}"), version);
        check(&format!("L81#{i}"), name);
    }
    reset(&a).await;
    for (i, (version, name)) in found(to_copy(), &a).await.iter().enumerate() {
        check(&format!("L85#{i}"), version);
        check(&format!("L86#{i}"), name);
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrations_status() {
    let a = Mig::new().await;
    create_version(&a, 2).await;
    create_version(&a, 10).await;
    let status = Migrator::new(a.db(), valid()).status().await;
    check("L94", &status.map(|s| migrations_status(&s)));

    reset(&a).await;
    create_version(&a, 4).await;
    let status = Migrator::new(a.db(), to_copy()).status().await;
    check("L103", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn multi_db_migrator__test_get_all_versions() {
    let a = Mig::new().await;
    let migrator = Migrator::new(a.db(), sensors(3));
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L115", &all_versions(&migrator).await);
    for key in ["L118", "L121", "L124"] {
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &all_versions(&migrator).await);
    }

    reset(&a).await;
    let migrator = Migrator::new(a.db(), sensors(2));
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L130", &all_versions(&migrator).await);
    for key in ["L133", "L136"] {
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &all_versions(&migrator).await);
    }
}

#[tokio::test]
async fn multi_db_migrator__test_finds_pending_migrations() {
    for (size_key, first_key) in [("L144", "L145"), ("L151", "L152")] {
        let m = Mig::new().await;
        create_version(&m, 1).await;
        let migrator = Migrator::new(m.db(), named(&[(1, "foo"), (3, "bar")]));
        let pending: Option<Vec<Status>> = migrator.status().await.ok().map(|all| {
            all.into_iter()
                .filter(|s| s.state == MigrationState::Pending)
                .collect()
        });
        check(size_key, &pending.as_ref().map(Vec::len));
        check(
            first_key,
            &pending.and_then(|p| p.first().map(|s| s.name.clone())),
        );
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrator_db_has_no_schema_migrations_table() {
    for (before, after) in [("L160", "L162"), ("L169", "L171")] {
        let mut m = Mig::new().await;
        // `@schema_migration.drop_table`: the scratch database has none yet.
        check(before, &m.catalog().table_exists("schema_migrations").await);
        let migrator = Migrator::new(m.db(), sensors(3));
        migrator
            .up_to(1)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
        check(after, &m.catalog().table_exists("schema_migrations").await);
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrator_forward() {
    for keys in [["L179", "L182", "L185"], ["L190", "L193", "L196"]] {
        let m = Mig::new().await;
        let migrator = Migrator::new(m.db(), sensors(3));
        migrator
            .up_to(1)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
        check(keys[0], &mig::current_version(&migrator).await);
        // `forward(2)`: the next two migrations, versions 2 and 3.
        migrator
            .up_to(3)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
        check(keys[1], &mig::current_version(&migrator).await);
        migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
        check(keys[2], &mig::current_version(&migrator).await);
    }
}

// ---- the internal metadata of the second database (D229) --------------------------------

#[tokio::test]
async fn multi_db_migrator__test_internal_metadata_stores_environment() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), valid()).environment("arunit");
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrator.up: {e}"));
    let stored = loco_orm::migrate::InternalMetadata::new()
        .get(m.db(), "environment")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    check("L205", &stored);
    migrator
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("migrator.down: {e}"));
}
