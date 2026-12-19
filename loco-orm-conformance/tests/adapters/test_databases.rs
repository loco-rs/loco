//! `test_databases_test.rb`: the parallel-test databases (D3630, overruling D2134). Rails stubs
//! `reconstruct_from_schema`; the stub here is the closure given to `TestDatabases`.
use loco_orm::database_url::{ConfigsFor, DatabaseConfigs, DatabaseUrl, TestDatabases};
use loco_orm_conformance::prelude::*;

fn sqlite(path: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(path.to_owned()),
        adapter: Some("sqlite3".to_owned()),
        ..DatabaseUrl::default()
    }
}

const PRIMARY: &str = "test/db/primary.sqlite3";

fn arunit() -> DatabaseConfigs {
    DatabaseConfigs::new().named("arunit", "primary", sqlite(PRIMARY))
}

fn primary_database(configs: &DatabaseConfigs) -> Option<String> {
    configs
        .configs_for(ConfigsFor {
            env_name: Some("arunit"),
            name: Some("primary"),
            ..ConfigsFor::default()
        })
        .first()
        .and_then(|c| c.database().map(str::to_owned))
}

#[tokio::test]
async fn test_databases__test_databases_are_created() {
    let _cx = Cx::new(&[]).await;
    let mut configs = arunit();
    TestDatabases::create_and_load_schema(&mut configs, 2, "arunit", |config, _| {
        check("L20", &config.database());
        Ok(())
    })
    .unwrap();
}

#[tokio::test]
async fn test_databases__test_create_databases_after_fork() {
    let _cx = Cx::new(&[]).await;
    let mut configs = arunit();
    TestDatabases::after_fork(&mut configs, 42, "arunit", true, |config, _| {
        check("L43", &config.database());
        Ok(())
    })
    .unwrap();
    // The configurations are updated.
    check("L49", &primary_database(&configs));
}

#[tokio::test]
async fn test_databases__test_create_databases_skipped_if_parallelize_test_databases_is_false() {
    let _cx = Cx::new(&[]).await;
    let mut configs = arunit();
    TestDatabases::after_fork(&mut configs, 42, "arunit", false, |_, _| {
        panic!("no schema is loaded when the test databases are not parallelized")
    })
    .unwrap();
    check("L74", &primary_database(&configs));
}

#[tokio::test]
async fn test_databases__test_order_of_configurations_isnt_changed_by_test_databases() {
    let _cx = Cx::new(&[]).await;
    let mut configs = DatabaseConfigs::new()
        .named("arunit", "primary", sqlite(PRIMARY))
        .named("arunit", "replica", sqlite(PRIMARY));
    TestDatabases::after_fork(&mut configs, 42, "arunit", true, |_, now| {
        let names: Vec<String> = now
            .configs_for(ConfigsFor {
                env_name: Some("arunit"),
                ..ConfigsFor::default()
            })
            .into_iter()
            .map(|c| c.name)
            .collect();
        check("L95", &names);
        Ok(())
    })
    .unwrap();
}

#[tokio::test]
async fn test_databases__test_create_databases_after_fork_with_replica() {
    let _cx = Cx::new(&[]).await;
    let mut configs = DatabaseConfigs::new()
        .named("arunit", "primary", sqlite(PRIMARY))
        .named_hidden("arunit", "replica", sqlite(PRIMARY), true, true);
    TestDatabases::after_fork(&mut configs, 42, "arunit", true, |config, _| {
        check("L121", &config.database());
        Ok(())
    })
    .unwrap();
    check("L127", &primary_database(&configs));
    let replica = configs
        .configs_for(ConfigsFor {
            env_name: Some("arunit"),
            name: Some("replica"),
            include_hidden: true,
            ..ConfigsFor::default()
        })
        .first()
        .and_then(|c| c.database().map(str::to_owned));
    check("L128", &replica);
}
