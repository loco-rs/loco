//! `database_configurations/url_config_test.rb`: the Rails config keys a URL's query string carries
//! (`DbConfig::from_url`, D2136).
use crate::hash_config::schema_dump;
use loco_orm::migrate::{DatabaseTasks, DbConfig, QueryCacheSetting, SchemaFormat};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

fn config(query: &str) -> DbConfig {
    let url = if query.is_empty() {
        "postgres://localhost/foo".to_owned()
    } else {
        format!("postgres://localhost/foo?{query}")
    };
    DbConfig::from_url("primary", &url)
}

fn query_cache(c: &DbConfig) -> Value {
    match &c.query_cache {
        Some(QueryCacheSetting::Off) => json!(false),
        Some(QueryCacheSetting::Size(n)) => json!(n),
        Some(QueryCacheSetting::Named(word)) => json!(word),
        None => Value::Null,
    }
}

#[tokio::test]
async fn database_configurations__url_config__test_schema_dump_parsing() {
    let _cx = Cx::new(&[]).await;
    check("L10", &schema_dump(&config("schema_dump=false")));
    // Rails answers the value as it was given; the dump goes to that path, not to `db/db/foo_schema.rb`.
    let named = config("schema_dump=db/foo_schema.rb");
    let path = DatabaseTasks::new("db").schema_dump_path(&named, SchemaFormat::Source, None);
    check("L13", &path.map(|p| p.display().to_string()));
    check("L16", &schema_dump(&config("")));
}

#[tokio::test]
async fn database_configurations__url_config__test_query_cache_parsing() {
    let _cx = Cx::new(&[]).await;
    check("L21", &query_cache(&config("query_cache=false")));
    check("L24", &query_cache(&config("query_cache=42")));
    check("L27", &query_cache(&config("query_cache=forever")));
}

#[tokio::test]
async fn database_configurations__url_config__test_replica_parsing() {
    let _cx = Cx::new(&[]).await;
    check("L32", &config("").replica);
    check("L35", &config("replica=true").replica);
    check("L38", &config("replica=false").replica);
    check("L41", &config("replica=random").replica);
}

#[tokio::test]
async fn database_configurations__url_config__test_database_tasks_parsing() {
    let _cx = Cx::new(&[]).await;
    check("L46", &config("").database_tasks());
    check("L49", &config("database_tasks=random").database_tasks());
    check("L52", &config("database_tasks=false").database_tasks());
}

#[tokio::test]
async fn database_configurations__url_config__test_seeds_parsing() {
    let _cx = Cx::new(&[]).await;
    check("L57", &config("seeds=false").seeds());
}

#[tokio::test]
async fn database_configurations__url_config__test_use_metadata_table_parsing() {
    let _cx = Cx::new(&[]).await;
    check(
        "L62",
        &config("use_metadata_table=false").use_metadata_table,
    );
}
