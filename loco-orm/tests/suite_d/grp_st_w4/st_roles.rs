//! Typed role/shard registry (unit ST, D1413): Rails `connects_to`, `connected_to(role:, shard:)`,
//! `connected_to_many`, nested and per-base swaps, `prevent_writes` (the
//! `connection_swapping_nested_test` rows) as values. SQLite always, Postgres when `ORM_PG_URL`
//! is set (one schema per database).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, Base, ConnectOptions, Registry, Role, Scope, ShardKey};

#[model(table_name = "st_rt_markers")]
pub struct Marker {
    pub id: Id<Marker>,
    pub name: String,
}

const PRIMARY: Base = Base("primary");
const SECONDARY: Base = Base("secondary");
const TERTIARY: Base = Base("tertiary");
const ONE: ShardKey = ShardKey("shard_one");
const TWO: ShardKey = ShardKey("shard_two");

struct Backend {
    dir: std::path::PathBuf,
    pg: Option<String>,
}

impl Backend {
    fn url(&self, name: &str) -> String {
        self.pg.as_ref().map_or_else(
            || format!("sqlite://{}/{name}.sqlite3?mode=rwc", self.dir.display()),
            |url| {
                let joiner = if url.contains('?') { '&' } else { '?' };
                format!("{url}{joiner}options=-c%20search_path%3Dst_rt_{name}")
            },
        )
    }

    /// One database: a writing pool that answers `name` and a reading pool that answers
    /// `name_replica`.
    async fn database(&self, admin: Option<&Db>, name: &str) -> Db {
        let primary = self.url(name);
        let replica = self.url(&format!("{name}_replica"));
        for (url, mark, schema) in [
            (&primary, name.to_owned(), name.to_owned()),
            (
                &replica,
                format!("{name}_replica"),
                format!("{name}_replica"),
            ),
        ] {
            if let Some(admin) = admin {
                raw::execute(&format!("DROP SCHEMA IF EXISTS st_rt_{schema} CASCADE"))
                    .run()
                    .on(admin)
                    .await
                    .unwrap();
                raw::execute(&format!("CREATE SCHEMA st_rt_{schema}"))
                    .run()
                    .on(admin)
                    .await
                    .unwrap();
            }
            let db = Db::connect(url).await.unwrap();
            let id = if admin.is_some() {
                "id bigserial PRIMARY KEY"
            } else {
                "id integer PRIMARY KEY AUTOINCREMENT"
            };
            raw::execute(&format!(
                "CREATE TABLE st_rt_markers ({id}, name text NOT NULL)"
            ))
            .run()
            .on(&db)
            .await
            .unwrap();
            Marker::new()
                .set(Marker::name, mark)
                .create()
                .on(&db)
                .await
                .unwrap();
            db.close().await;
        }
        Db::connect_with(ConnectOptions::new(primary).replica_url(replica))
            .await
            .unwrap()
    }
}

async fn marker(on: &impl Executor) -> String {
    Marker::query().first().on(on).await.unwrap().unwrap().name
}

/// The three bases of `test_connected_to_many`, shards default/one/two.
async fn registry(backend: &Backend, admin: Option<&Db>) -> Registry {
    let mut registry = Registry::new();
    for (base, shards) in [
        (PRIMARY, vec![ShardKey::DEFAULT, ONE]),
        (SECONDARY, vec![ShardKey::DEFAULT, ONE, TWO]),
        (TERTIARY, vec![ShardKey::DEFAULT, ONE, TWO]),
    ] {
        for shard in shards {
            let name = if shard == ShardKey::DEFAULT {
                base.0.to_owned()
            } else {
                format!("{}_{}", base.0, shard.0)
            };
            registry = registry.connect(base, shard, backend.database(admin, &name).await);
        }
    }
    registry
}

async fn named(r: &Registry, base: Base, scope: &Scope) -> String {
    marker(&r.route(base, scope).unwrap()).await
}

async fn every_check(r: &Registry) {
    // test_roles_can_be_swapped_granularly
    let writing = Scope::new().role(Role::Writing);
    assert_eq!(named(r, PRIMARY, &writing).await, "primary");
    assert_eq!(named(r, SECONDARY, &writing).await, "secondary");
    let only_primary_reads = writing.on(&[PRIMARY]).role(Role::Reading);
    assert_eq!(
        named(r, PRIMARY, &only_primary_reads).await,
        "primary_replica"
    );
    assert_eq!(named(r, SECONDARY, &only_primary_reads).await, "secondary");
    let all_read = only_primary_reads.role(Role::Reading);
    assert_eq!(named(r, SECONDARY, &all_read).await, "secondary_replica");
    let secondary_writes = all_read.on(&[SECONDARY]).role(Role::Writing);
    assert_eq!(
        named(r, PRIMARY, &secondary_writes).await,
        "primary_replica"
    );
    assert_eq!(named(r, SECONDARY, &secondary_writes).await, "secondary");
    assert_eq!(
        r.route(SECONDARY, &secondary_writes).unwrap().role(),
        Role::Writing
    );
    // Ensure restored: the outer scopes were never touched.
    assert_eq!(named(r, SECONDARY, &all_read).await, "secondary_replica");
    let writing_again = only_primary_reads.role(Role::Writing);
    assert_eq!(named(r, PRIMARY, &writing_again).await, "primary");
    assert_eq!(
        named(r, PRIMARY, &only_primary_reads).await,
        "primary_replica"
    );
    assert_eq!(named(r, PRIMARY, &writing).await, "primary");

    // test_shards_can_be_swapped_granularly
    let default = Scope::new().role(Role::Writing).shard(ShardKey::DEFAULT);
    let p_one = default.on(&[PRIMARY]).shard(ONE);
    assert_eq!(named(r, PRIMARY, &p_one).await, "primary_shard_one");
    assert_eq!(named(r, SECONDARY, &p_one).await, "secondary");
    let all_one = p_one.shard(ONE);
    assert_eq!(named(r, SECONDARY, &all_one).await, "secondary_shard_one");
    let s_two = all_one.on(&[SECONDARY]).shard(TWO);
    assert_eq!(named(r, PRIMARY, &s_two).await, "primary_shard_one");
    assert_eq!(named(r, SECONDARY, &s_two).await, "secondary_shard_two");
    // A role-only swap leaves the shard alone.
    let role_only = all_one.role(Role::Writing);
    assert_eq!(named(r, PRIMARY, &role_only).await, "primary_shard_one");
    assert_eq!(named(r, SECONDARY, &role_only).await, "secondary_shard_one");
    assert_eq!(
        named(r, SECONDARY, &p_one.shard(ShardKey::DEFAULT)).await,
        "secondary"
    );

    // test_shard_swapping_prohibition_exception_recovery
    let locked = p_one.on(&[PRIMARY]).prohibit_shard_swapping();
    assert_eq!(named(r, PRIMARY, &locked).await, "primary_shard_one");
    let refused = locked.on(&[PRIMARY]).shard(TWO);
    assert!(matches!(
        r.route(PRIMARY, &refused),
        Err(Error::Configuration(m)) if m.contains("cannot swap")
    ));
    let refused_many = locked.on(&[PRIMARY]).connected_to(Role::Writing, TWO);
    assert!(r.route(PRIMARY, &refused_many).is_err());
    assert_eq!(named(r, PRIMARY, &locked).await, "primary_shard_one");
    // Other bases are not locked.
    assert_eq!(
        named(r, SECONDARY, &locked.on(&[SECONDARY]).shard(TWO)).await,
        "secondary_shard_two"
    );
    // An unregistered shard is a configuration error, not a panic.
    assert!(r.route(PRIMARY, &Scope::new().shard(TWO)).is_err());

    // test_roles_and_shards_can_be_swapped_granularly
    let w = Scope::new()
        .on(&[PRIMARY, SECONDARY])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    let p_read_one = w.on(&[PRIMARY]).connected_to(Role::Reading, ONE);
    assert_eq!(
        named(r, PRIMARY, &p_read_one).await,
        "primary_shard_one_replica"
    );
    assert_eq!(named(r, SECONDARY, &p_read_one).await, "secondary");
    let all_read_one = p_read_one
        .on(&[PRIMARY, SECONDARY])
        .connected_to(Role::Reading, ONE);
    assert_eq!(
        named(r, SECONDARY, &all_read_one).await,
        "secondary_shard_one_replica"
    );
    let s_write_two = all_read_one
        .on(&[SECONDARY])
        .connected_to(Role::Writing, TWO);
    assert_eq!(
        named(r, PRIMARY, &s_write_two).await,
        "primary_shard_one_replica"
    );
    assert_eq!(
        named(r, SECONDARY, &s_write_two).await,
        "secondary_shard_two"
    );
    let role_only = all_read_one.role(Role::Writing);
    assert_eq!(named(r, PRIMARY, &role_only).await, "primary_shard_one");
    assert_eq!(named(r, SECONDARY, &role_only).await, "secondary_shard_one");
    let back = p_read_one
        .on(&[PRIMARY, SECONDARY])
        .connected_to(Role::Writing, ShardKey::DEFAULT);
    assert_eq!(named(r, PRIMARY, &back).await, "primary");
    assert_eq!(
        named(r, PRIMARY, &p_read_one).await,
        "primary_shard_one_replica"
    );

    // test_connected_to_many
    let base = Scope::new().role(Role::Writing).shard(ShardKey::DEFAULT);
    let many = base.on(&[SECONDARY, TERTIARY]).role(Role::Reading);
    assert_eq!(named(r, PRIMARY, &many).await, "primary");
    assert_eq!(named(r, SECONDARY, &many).await, "secondary_replica");
    assert_eq!(named(r, TERTIARY, &many).await, "tertiary_replica");
    let one_back = many.on(&[TERTIARY]).role(Role::Writing);
    assert_eq!(named(r, SECONDARY, &one_back).await, "secondary_replica");
    assert_eq!(named(r, TERTIARY, &one_back).await, "tertiary");
    assert_eq!(named(r, TERTIARY, &base).await, "tertiary");

    // test_prevent_writes_can_be_changed_granularly
    let prevented = |scope: &Scope, base| r.route(base, scope).unwrap().is_preventing_writes();
    assert!(!prevented(&writing, PRIMARY) && !prevented(&writing, SECONDARY));
    let p_read = writing.on(&[PRIMARY]).role(Role::Reading);
    assert!(prevented(&p_read, PRIMARY) && !prevented(&p_read, SECONDARY));
    let read_all = p_read.role(Role::Reading);
    assert!(prevented(&read_all, PRIMARY) && prevented(&read_all, SECONDARY));
    let s_write = read_all.on(&[SECONDARY]).role(Role::Writing);
    assert!(prevented(&s_write, PRIMARY) && !prevented(&s_write, SECONDARY));
    assert!(prevented(&read_all, SECONDARY));
    let all_write = p_read.role(Role::Writing);
    assert!(!prevented(&all_write, PRIMARY) && !prevented(&all_write, SECONDARY));
    assert!(prevented(&p_read, PRIMARY) && !prevented(&p_read, SECONDARY));

    // test_application_record_prevent_writes_can_be_changed
    let app = Scope::new().role(Role::Writing);
    assert!(!prevented(&app, PRIMARY));
    assert!(prevented(&app.on(&[PRIMARY]).role(Role::Reading), PRIMARY));
    assert!(prevented(
        &app.on(&[PRIMARY]).role_preventing(Role::Writing, true),
        PRIMARY
    ));

    // test_prevent_writes_handles_class_reloading (the scope half: a base can leave the global
    // reading + prevent_writes with its own writing + prevent_writes: false)
    let global = Scope::new()
        .on(&[PRIMARY, SECONDARY, TERTIARY])
        .role_preventing(Role::Reading, true);
    assert!(prevented(&global, PRIMARY));
    let reloaded = global.on(&[PRIMARY]).role_preventing(Role::Writing, false);
    assert!(!prevented(&reloaded, PRIMARY));
    assert!(prevented(&reloaded, SECONDARY));

    // Reading routes to the replica pool and refuses writes; a prevented writing executor reads
    // the primary and refuses them too.
    let reading = r.route(PRIMARY, &Scope::new().role(Role::Reading)).unwrap();
    let created = Marker::new()
        .set(Marker::name, "x")
        .create()
        .on(&reading)
        .await;
    assert!(
        matches!(created, Err(Error::ReadOnly { .. })),
        "{created:?}"
    );
    let prevent_only = r
        .route(PRIMARY, &Scope::new().preventing_writes(true))
        .unwrap();
    assert_eq!(marker(&prevent_only).await, "primary");
    let created = Marker::new()
        .set(Marker::name, "x")
        .create()
        .on(&prevent_only)
        .await;
    assert!(
        matches!(created, Err(Error::ReadOnly { .. })),
        "{created:?}"
    );
    let writer = r.route(PRIMARY, &Scope::new()).unwrap();
    Marker::new()
        .set(Marker::name, "kept")
        .create()
        .on(&writer)
        .await
        .unwrap();
    assert_eq!(Marker::query().count().on(&writer).await.unwrap(), 2);
    assert_eq!(Marker::query().count().on(&reading).await.unwrap(), 1);

    // Per-model swapping: each call picks its executor, so two models of one app read from
    // different roles in the same statement sequence.
    let read_secondary = r
        .route(SECONDARY, &Scope::new().role(Role::Reading))
        .unwrap();
    assert_eq!(marker(&writer).await, "primary");
    assert_eq!(marker(&read_secondary).await, "secondary_replica");
    assert_eq!(writer.label(), "primary:default:writing");
    assert_eq!(read_secondary.label(), "secondary:default:reading");
}

#[tokio::test]
async fn roles_and_shards_on_sqlite() {
    let dir = scratch::path(format!("st_roles_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let backend = Backend {
        dir: dir.clone(),
        pg: None,
    };
    let r = registry(&backend, None).await;
    every_check(&r).await;
    drop(r);
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn roles_and_shards_on_postgres() {
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let admin = Db::connect(&url).await.unwrap();
    let backend = Backend {
        dir: std::env::temp_dir(),
        pg: Some(url),
    };
    let r = registry(&backend, Some(&admin)).await;
    every_check(&r).await;
    drop(r);
    for base in ["primary", "secondary", "tertiary"] {
        for shard in ["", "_shard_one", "_shard_two"] {
            for replica in ["", "_replica"] {
                raw::execute(&format!(
                    "DROP SCHEMA IF EXISTS st_rt_{base}{shard}{replica} CASCADE"
                ))
                .run()
                .on(&admin)
                .await
                .unwrap();
            }
        }
    }
}
