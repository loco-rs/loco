//! Rails' arbitrary role names (D2941): `connected_to(role: :secondary)`, `connects_to database: { default: .., readonly: .. }`, and
//! `ActiveRecord.writing_role = :default`. A named role is `Role::Named("secondary")`, registered with a database of its own
//! (`Registry::connect_named`); the renamed defaults are `Registry::with_default_roles`.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

const BASE: Base = Base("ActiveRecord::Base");
const SECONDARY: Base = Base("SecondaryBase");

struct Pool;
impl Ser for Pool {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionPool" })
    }
}

fn db(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(database.to_owned()),
        ..DatabaseUrl::default()
    }
}

fn config(c: &loco_orm::database_url::EnvConfig) -> loco_orm::RoleConfig {
    loco_orm::RoleConfig {
        name: c.name.clone(),
        database: c.database().map(str::to_owned),
    }
}

/// A SQLite file database of its own (Rails' `Tempfile` path).
async fn file_db(tag: &str) -> loco_orm::Db {
    let path = std::env::temp_dir().join(format!("loco_orm_named_{tag}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    loco_orm::Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap()
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_multiple_connections_works_in_a_threaded_environment(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (writing, secondary) = (file_db("w").await, file_db("s").await);
    let reg = Registry::new()
        .connect(SECONDARY, ShardKey::DEFAULT, writing)
        .connect_named(SECONDARY, ShardKey::DEFAULT, "secondary", secondary);
    let default = reg.route(SECONDARY, &Scope::new()).unwrap();
    let in_secondary = Scope::new().role(Role::Named("secondary"));
    let in_secondary = reg.route(SECONDARY, &in_secondary).unwrap();
    for (routed, role) in [(&default, "writing"), (&in_secondary, "reading")] {
        let insert = format!("INSERT INTO multi_connection_test_models VALUES ('{role}')");
        let create = "CREATE TABLE multi_connection_test_models (connection_role VARCHAR (255))";
        for sql in [create, insert.as_str()] {
            let ran = loco_orm::raw::execute(sql).run().on(routed).await;
            ran.unwrap();
        }
    }
    // The role of the block it runs in: the statement names no database.
    let read = async || {
        loco_orm::raw::query::<(String,)>(
            "SELECT connection_role from multi_connection_test_models",
        )
        .one()
        .await
        .unwrap()
        .0
    };
    let inside = std::sync::Arc::new(tokio::sync::Notify::new());
    let done = std::sync::Arc::new(tokio::sync::Notify::new());
    // The thread reads while the main thread is inside `connected_to(role: :secondary)`, which waits for it.
    let thread = tokio::spawn({
        let (inside, done) = (inside.clone(), done.clone());
        default.scope(async move {
            inside.notified().await;
            let role = read().await;
            done.notify_one();
            role
        })
    });
    let role = in_secondary
        .scope(async {
            inside.notify_one();
            let role = read().await;
            done.notified().await;
            role
        })
        .await;
    check("L63", &role);
    check("L57", &thread.await.unwrap());
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config_with_non_default_handlers(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "readonly", db("test/db/readonly.sqlite3"))
        .named("default_env", "primary", db("test/db/primary.sqlite3"));
    // `connects_to database: { default: :primary, readonly: :readonly }`: two roles of Rails' own naming, neither `writing` nor `reading`.
    // One `Db` holds the pool of the writing role and the pool of the reading one, whatever their names.
    let root = std::env::temp_dir().join(format!("loco_orm_named_{}", std::process::id()));
    let url = |name: &str| {
        let config = configs.find_db_config(name, "default_env").unwrap();
        let path = root.join(config.database().unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        format!("sqlite://{}?mode=rwc", path.display())
    };
    let both = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(url("primary")).replica_url(url("readonly")),
    )
    .await
    .unwrap();
    let reg = Registry::new()
        .with_default_roles(Role::Named("default"), Role::Named("readonly"))
        .connect(BASE, ShardKey::DEFAULT, both)
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Named("default"),
            config(&configs.find_db_config("primary", "default_env").unwrap()),
        )
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Named("readonly"),
            config(&configs.find_db_config("readonly", "default_env").unwrap()),
        );
    let pool = |role| {
        let routed = reg.route(BASE, &Scope::new().role(role)).ok()?;
        routed.db_config(&reg)
    };
    // Each role runs on the file it was connected with.
    let mut own_files = true;
    for name in ["default", "readonly"] {
        let routed = reg
            .route(BASE, &Scope::new().role(Role::Named(name)))
            .unwrap();
        let (_, _, file) = loco_orm::raw::query::<(i64, String, String)>("PRAGMA database_list")
            .one()
            .on(&routed)
            .await
            .unwrap();
        let expected = pool(Role::Named(name)).and_then(|c| c.database).unwrap();
        own_files &= file.ends_with(&expected);
    }
    let default = pool(Role::Named("default"));
    check_held("L161", &["refute_nil"], default.is_some());
    check(
        "L162",
        &default.and_then(|c| c.database).filter(|_| own_files),
    );
    let readonly = pool(Role::Named("readonly"));
    check_held("L164", &["refute_nil"], readonly.is_some());
    check(
        "L165",
        &readonly.and_then(|c| c.database).filter(|_| own_files),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_an_application_can_change_the_default_handlers(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = Registry::new().with_default_roles(Role::Named("default"), Role::Named("readonly"));
    let name = |role: Role| match role {
        Role::Named(n) => n,
        Role::Writing => "writing",
        Role::Reading => "reading",
    };
    check("L382", &Sym::new(name(reg.writing_role())));
    check("L383", &Sym::new(name(reg.reading_role())));
}

/// The refusal's `ConnectionNotDefined`: its message and Rails' attributes `connection_name`, `shard`, `role`.
fn refused<T>(r: loco_orm::Result<T>) -> (String, String, Sym, Sym) {
    match r {
        Err(loco_orm::Error::ConnectionNotDefined {
            connection_name,
            shard,
            role,
        }) => {
            let text =
                loco_orm::Error::connection_not_defined_text(&connection_name, &shard, &role);
            (text, connection_name, Sym::new(&shard), Sym::new(&role))
        }
        other => panic!("not refused as ConnectionNotDefined: {:?}", other.err()),
    }
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_calling_connected_to_on_a_non_existent_handler_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = Registry::new().connect(BASE, ShardKey::DEFAULT, cx.db().clone());
    let scope = Scope::new().role(Role::Named("non_existent"));
    check_err("L362", &reg.route(BASE, &scope).map(|_| ()));
    let (text, ..) = refused(reg.route(BASE, &scope));
    check("L368", &text);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_calling_connected_to_on_a_non_existent_role_for_shard_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .connect(BASE, ShardKey("shard_one"), cx.db().clone());
    let scope = Scope::new()
        .role(Role::Named("non_existent"))
        .shard(ShardKey("shard_one"));
    check_err("L315", &reg.route(BASE, &scope).map(|_| ()));
    let (text, connection_name, shard, role) = refused(reg.route(BASE, &scope));
    check("L321", &text);
    check("L322", &connection_name);
    check("L323", &shard);
    check("L324", &role);
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_not_setting_writing_role_while_using_another_named_role_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `connects_to shards: { default: { also_writing: :arunit }, one: { also_writing: :arunit } }` under the default writing role.
    let reg = Registry::new()
        .connect_named(BASE, ShardKey::DEFAULT, "also_writing", cx.db().clone())
        .connect_named(BASE, ShardKey("one"), "also_writing", cx.db().clone());
    check_err("L87", &reg.setup_shared_connection_pool());
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_setting_writing_role_while_using_another_named_role_does_not_raise(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = Registry::new()
        .with_default_roles(Role::Named("also_writing"), Role::Reading)
        .connect_named(BASE, ShardKey::DEFAULT, "also_writing", cx.db().clone())
        .connect_named(BASE, ShardKey("one"), "also_writing", cx.db().clone());
    // `assert_nothing_raised` gives the block's value: the owner names the handler has pools for.
    let names = reg
        .setup_shared_connection_pool()
        .map(|()| vec![reg.connection_specification_name(BASE).0]);
    check("L115", &names.unwrap());
}

// ---- integer shard keys (D2942) ----

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_establish_connection_using_3_levels_config_with_integer_keys(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _ = &cx;
    let dir = std::env::temp_dir().join(format!("loco_orm_intkeys_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = |name: &str| format!("sqlite://{}/{name}?mode=rwc", dir.display());
    let configs = DatabaseConfigs::new()
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named(
            "default_env",
            "primary_shard_one",
            db("test/db/primary_shard_one.sqlite3"),
        )
        .named_hidden(
            "default_env",
            "primary_shard_one_replica",
            db("test/db/primary_shard_one_replica.sqlite3"),
            true,
            true,
        );
    let named = |n: &str| config(&configs.find_db_config(n, "default_env").unwrap());
    let base =
        Base("ActiveRecord::ConnectionAdapters::ConnectionHandlersShardingDbTest::IntegerKeysBase");
    let (zero, one) = (ShardKey::int(0), ShardKey::int(1));
    let shard_zero = loco_orm::Db::connect(&url("primary.sqlite3"))
        .await
        .unwrap();
    let shard_one = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(url("primary_shard_one.sqlite3"))
            .replica_url(url("primary_shard_one_replica.sqlite3")),
    )
    .await
    .unwrap();
    let reg = Registry::new()
        .with_default_shard(base, zero)
        .connect(base, zero, shard_zero)
        .with_config(base, zero, Role::Writing, named("primary"))
        .connect(base, one, shard_one)
        .with_config(base, one, Role::Writing, named("primary_shard_one"))
        .with_config(base, one, Role::Reading, named("primary_shard_one_replica"));
    let route = |role, shard| reg.route(base, &Scope::new().role(role).shard(shard));
    let mut names: Vec<i64> = reg
        .shards(base)
        .iter()
        .filter_map(ShardKey::as_int)
        .collect();
    names.sort_unstable();
    check("L134", &names);
    let by_default = reg.route(base, &Scope::new()).unwrap();
    let on_zero = route(Role::Writing, zero).unwrap();
    check_held(
        "L135",
        &["assert_equal"],
        by_default.pool_id() == on_zero.pool_id(),
    );
    let cfg = on_zero.db_config(&reg).unwrap();
    check("L136", &cfg.database);
    check("L137", &cfg.name);
    let writing = route(Role::Writing, one).unwrap();
    check_held(
        "L139",
        &["refute_nil"],
        reg.retrieve_connection_pool(base, one).is_some(),
    );
    let cfg = writing.db_config(&reg).unwrap();
    check("L140", &cfg.database);
    check("L141", &cfg.name);
    let reading = route(Role::Reading, one).unwrap();
    check_held("L143", &["refute_nil"], reading.role() == Role::Reading);
    let cfg = reading.db_config(&reg).unwrap();
    check("L144", &cfg.database);
    check("L145", &cfg.name);
    let file = |routed: &loco_orm::Routed| {
        let routed = routed.clone();
        async move {
            loco_orm::raw::query::<(String,)>("SELECT file FROM pragma_database_list")
                .one()
                .on(&routed)
                .await
                .unwrap()
                .0
        }
    };
    loco_orm_conformance::oracle::check_match(
        "L148",
        &file(&writing).await,
        r"primary_shard_one\.sqlite3",
    );
    loco_orm_conformance::oracle::check_match(
        "L152",
        &file(&reading).await,
        r"primary_shard_one_replica\.sqlite3",
    );
    check_err("L155", &route(Role::Writing, ShardKey::int(2)).map(|_| ()));
}
