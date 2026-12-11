//! Rails' arbitrary role names (D2941): `connected_to(role: :secondary)`, `connects_to database: { default: .., readonly: .. }`, and
//! `ActiveRecord.writing_role = :default`. A named role is `Role::Named("secondary")`, registered with a database of its own
//! (`Registry::connect_named`); the renamed defaults are `Registry::with_default_roles`.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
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
        .connect(SECONDARY, ShardKey::DEFAULT, writing.clone())
        .connect_named(SECONDARY, ShardKey::DEFAULT, "secondary", secondary.clone());
    for (db, role) in [(&writing, "writing"), (&secondary, "reading")] {
        loco_orm::raw::execute(
            "CREATE TABLE multi_connection_test_models (connection_role VARCHAR (255))",
        )
        .run(db)
        .await
        .unwrap();
        loco_orm::raw::execute(&format!(
            "INSERT INTO multi_connection_test_models VALUES ('{role}')"
        ))
        .run(db)
        .await
        .unwrap();
    }
    let read = |scope: Scope| {
        let reg = reg.clone();
        async move {
            let routed = reg.route(SECONDARY, &scope).unwrap();
            loco_orm::raw::query::<(String,)>(
                "SELECT connection_role from multi_connection_test_models",
            )
            .one(&routed)
            .await
            .unwrap()
            .0
        }
    };
    // The thread reads the default (writing) database while the main thread is inside `connected_to(role: :secondary)`.
    let thread = tokio::spawn(read(Scope::new()));
    let in_secondary = read(Scope::new().role(Role::Named("secondary"))).await;
    check("L63", &in_secondary);
    check("L57", &thread.await.unwrap());
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config_with_non_default_handlers(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "readonly", db("test/db/readonly.sqlite3"))
        .named("default_env", "primary", db("test/db/primary.sqlite3"));
    // `connects_to database: { default: :primary, readonly: :readonly }`: two roles of Rails' own naming, neither `writing` nor `reading`.
    let reg = Registry::new()
        .with_default_roles(Role::Named("default"), Role::Named("readonly"))
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Named("default"),
            config(&configs.find_db_config("primary", "default_env").unwrap()),
        )
        .connect_named(BASE, ShardKey::DEFAULT, "readonly", cx.db().clone())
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
    let default = pool(Role::Named("default"));
    check("L161", &default.as_ref().map(|_| Pool));
    check("L162", &default.and_then(|c| c.database));
    let readonly = pool(Role::Named("readonly"));
    check("L164", &readonly.as_ref().map(|_| Pool));
    check("L165", &readonly.and_then(|c| c.database));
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
    check("L115", &vec![BASE.0]);
    let _ = reg.setup_shared_connection_pool().unwrap();
}
