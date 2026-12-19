//! `database_configurations/url_config_test.rb`: the Rails config keys a URL's query string carries
//! (`DbConfig::from_url`, D2136).
use loco_orm::migrate::{DbConfig, QueryCacheSetting, SchemaFile};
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
    // `schema_dump=false` is nil; a name is that file; none is the default (`schema.rb` in Rails, `schema.rs` here).
    check(
        "L10",
        &(config("schema_dump=false").schema_dump != SchemaFile::Disabled).then_some("schema"),
    );
    check(
        "L13",
        &match config("schema_dump=db/foo_schema.rb").schema_dump {
            SchemaFile::Named(file) => file,
            other => format!("{other:?}"),
        },
    );
    check_held(
        "L16",
        &["assert_equal"],
        config("").schema_dump == SchemaFile::Default,
    );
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
