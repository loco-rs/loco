//! `database_configurations/hash_config_test.rb`, the pool keys (D2007): Rails' `HashConfig` accessors are
//! `PoolSettings` fields. `pool:` is the legacy name of `max_connections`; a `nil` value is an explicit nil.
use loco_orm::pool_settings::PoolSettings;
use loco_orm_conformance::oracle::{check, check_err};
use loco_orm_conformance::prelude::*;

fn pool(pairs: &[(&str, Option<&str>)]) -> PoolSettings {
    PoolSettings::from_pairs(pairs).expect("pool settings")
}

/// A duration as Rails' float seconds, `nil` for none.
fn secs(d: Option<std::time::Duration>) -> Option<f64> {
    d.map(|d| d.as_secs_f64())
}

/// `max_age`: seconds as given (Rails reads `"500"` as 500), `Float::INFINITY` for none.
fn age(s: &PoolSettings) -> serde_json::Value {
    match s.max_age {
        Some(d) => serde_json::json!(d.as_secs()),
        None => serde_json::json!({"__float": "Infinity"}),
    }
}

#[tokio::test]
async fn database_configurations__hash_config__test_pool_config_works_without_deprecation() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("pool", Some("6"))]);
    check("L10", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_allows_pool_and_max_connections_when_same_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("pool", Some("6")), ("max_connections", Some("6"))]);
    check("L28", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_age_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_age", None)]);
    check("L39", &age(&s));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_age_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_age", Some("500"))]);
    check("L44", &age(&s));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_max_age_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L49", &age(&s));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("keepalive", None)]);
    check("L54", &secs(s.keepalive));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("keepalive", Some("500"))]);
    check("L59", &secs(s.keepalive));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_keepalive_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L64", &secs(s.keepalive));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_false_disables_it() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("keepalive", Some("false"))]);
    check("L69", &secs(s.keepalive));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_zero_disables_it() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("keepalive", Some("0"))]);
    check("L74", &secs(s.keepalive));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_unlimited_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", None)]);
    check("L79", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_unlimited_when_negative_one() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", Some("-1"))]);
    check("L84", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_zero_means_zero() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", Some("0"))]);
    check("L89", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", Some("10"))]);
    check("L94", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_max_connections_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L99", &s.max_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_fallback_when_unlimited_connections() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", None)]);
    check("L104", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_fallback_when_negative_connections() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", Some("-1"))]);
    check("L109", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_connections_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("min_connections", None)]);
    check("L114", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_connections_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("min_connections", Some("5"))]);
    check("L119", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_min_connections_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L124", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_threads_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("min_threads", Some("1"))]);
    check("L129", &s.min_threads);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_threads_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L134", &s.min_threads);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_threads", Some("10"))]);
    check("L139", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_default_uses_max_connections_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L144", &s.max_connections);
    check("L145", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_uses_max_connections_when_set() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("max_connections", Some("1"))]);
    check("L150", &s.max_connections);
    check("L151", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_queue_is_max_threads_multiplied_by_4() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L156", &s.max_threads());
    check("L157", &s.max_queue());
}

#[tokio::test]
async fn database_configurations__hash_config__test_checkout_timeout_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("checkout_timeout", None)]);
    check("L162", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_checkout_timeout_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("checkout_timeout", Some("0"))]);
    check("L167", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_checkout_timeout_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L172", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("reaping_frequency", None)]);
    check("L177", &secs(s.reaping_frequency));
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("reaping_frequency", Some("0"))]);
    check("L182", &secs(s.reaping_frequency));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_reaping_frequency_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L187", &secs(s.reaping_frequency));
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_is_reduced_for_low_keepalive() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("keepalive", Some("15"))]);
    check("L192", &secs(s.reaping_frequency));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_default_when_nil() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("idle_timeout", None)]);
    check("L197", &secs(s.idle_timeout));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("idle_timeout", Some("1"))]);
    check("L202", &secs(s.idle_timeout));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_idle_timeout_uses_default() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[]);
    check("L207", &secs(s.idle_timeout));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_nil_when_less_than_or_equal_to_zero() {
    let _cx = Cx::new(&[]).await;
    let s = pool(&[("idle_timeout", Some("0"))]);
    check("L212", &secs(s.idle_timeout));
}

// ---- the rest of `hash_config_test.rb`: errors, schema files, `database_tasks?`, `seeds?` --------------

use loco_orm::migrate::{DatabaseTasks, DbConfig, SchemaFile};

#[tokio::test]
async fn database_configurations__hash_config__test_raises_when_pool_and_max_connections_have_different_values() {
    let _cx = Cx::new(&[]).await;
    let r = PoolSettings::from_pairs(&[("pool", Some("6")), ("max_connections", Some("10"))]);
    check_err("L21", &r);
}

#[tokio::test]
async fn database_configurations__hash_config__test_raises_when_pool_and_min_connections_are_set() {
    let _cx = Cx::new(&[]).await;
    let r = PoolSettings::from_pairs(&[("pool", Some("6")), ("min_connections", Some("2"))]);
    check_err("L32", &r);
}

/// `schema_dump:` a file name, `nil` or `false` (Rails answers the name, or `nil` for both of the others).
#[tokio::test]
async fn database_configurations__hash_config__test_schema_dump_value_set_to_filename() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Named("my_schema.rb".into()));
    let name = match &c.schema_dump {
        SchemaFile::Named(n) => Some(n.clone()),
        _ => None,
    };
    check("L222", &name);
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_dump_value_set_to_nil() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Disabled);
    let tasks = DatabaseTasks::new("db");
    check("L227", &tasks.schema_dump_path(&c, loco_orm::migrate::SchemaFormat::Source, None).map(|p| p.display().to_string()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_dump_value_set_to_false() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Disabled);
    let tasks = DatabaseTasks::new("db");
    check("L232", &tasks.schema_dump_path(&c, loco_orm::migrate::SchemaFormat::Source, None).map(|p| p.display().to_string()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_database_tasks_defaults_to_true() {
    let _cx = Cx::new(&[]).await;
    check("L237", &DbConfig::primary("sqlite::memory:").database_tasks());
}

#[tokio::test]
async fn database_configurations__hash_config__test_database_tasks_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    check("L242", &DbConfig::primary("sqlite::memory:").with_database_tasks(false).database_tasks());
    // `database_tasks: "str"`: anything but `false` is on.
    check("L245", &DbConfig::primary("sqlite::memory:").with_database_tasks(true).database_tasks());
}

fn cache_path(config: &DbConfig, db_dir: &str, explicit: Option<&str>) -> String {
    DatabaseTasks::new(db_dir).cache_dump_filename(config, explicit).display().to_string()
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_primary() {
    let _cx = Cx::new(&[]).await;
    check("L250", &cache_path(&DbConfig::primary("sqlite::memory:"), "db", None));
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_custom_name() {
    let _cx = Cx::new(&[]).await;
    check("L255", &cache_path(&DbConfig::named("alternate", "sqlite::memory:"), "db", None));
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_different_db_dir() {
    let _cx = Cx::new(&[]).await;
    check("L260", &cache_path(&DbConfig::named("alternate", "sqlite::memory:"), "my_db", None));
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_configuration_hash() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_cache_path("db/config_schema_cache.yml");
    check("L265", &c.schema_cache_path);
}

#[tokio::test]
async fn database_configurations__hash_config__test_lazy_schema_cache_path() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_cache_path("db/config_schema_cache.yml");
    check("L270", &cache_path(&c, "db", None));
}

#[tokio::test]
async fn database_configurations__hash_config__test_lazy_schema_cache_path_uses_default_if_config_is_not_present() {
    let _cx = Cx::new(&[]).await;
    check("L275", &cache_path(&DbConfig::named("alternate", "sqlite::memory:"), "db", None));
}

#[tokio::test]
async fn database_configurations__hash_config__test_seeds_defaults_to_primary() {
    let _cx = Cx::new(&[]).await;
    let primary = || DbConfig::primary("sqlite::memory:");
    let secondary = || DbConfig::named("secondary", "sqlite::memory:");
    check("L294", &primary().seeds());
    check("L297", &primary().with_seeds(false).seeds());
    check("L300", &primary().with_seeds(true).seeds());
    check("L304", &secondary().seeds());
    check("L309", &secondary().with_seeds(false).seeds());
    check("L314", &secondary().with_seeds(true).seeds());
}
