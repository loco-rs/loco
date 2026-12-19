//! `database_configurations/hash_config_test.rb`, the pool keys (unit XN, D3300). Each port builds
//! `PoolSettings` from the pairs the Rails test gave `HashConfig.new`, and asks the same reader.
//! `nil` is `None`; Rails' `Float::INFINITY` `max_age` is `None` here. The
//! `assert_deprecated` of `test_pool_is_deprecated` (L15) has no counterpart: there is no `pool`
//! reader to deprecate; `pool` is only an input alias of `max_connections`.
use loco_orm::pool_settings::PoolSettings;
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;

fn settings(pairs: &[(&str, Option<&str>)]) -> PoolSettings {
    PoolSettings::from_pairs(pairs).unwrap()
}

#[tokio::test]
async fn database_configurations__hash_config__test_pool_config_works_without_deprecation() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("pool", Some("6"))]);
    check("L10", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_pool_is_deprecated() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L16", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_allows_pool_and_max_connections_when_same_value(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("pool", Some("6")), ("max_connections", Some("6"))]);
    check("L28", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_age_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_age", None)]);
    check("L39", &s.max_age.map_or(f64::INFINITY, |d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_age_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_age", Some("500"))]);
    check("L44", &s.max_age.map_or(f64::INFINITY, |d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_max_age_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L49", &s.max_age.map_or(f64::INFINITY, |d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("keepalive", None)]);
    check("L54", &(s.keepalive).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("keepalive", Some("500"))]);
    check("L59", &(s.keepalive).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_keepalive_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L64", &(s.keepalive).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_false_disables_it() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("keepalive", Some("false"))]);
    check("L69", &(s.keepalive).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_keepalive_zero_disables_it() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("keepalive", Some("0"))]);
    check("L74", &(s.keepalive).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_unlimited_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", None)]);
    check("L79", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_unlimited_when_negative_one() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", Some("-1"))]);
    check("L84", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_zero_means_zero() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", Some("0"))]);
    check("L89", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_connections_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", Some("10"))]);
    check("L94", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_max_connections_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L99", &s.max_connections.map(i64::from));
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_fallback_when_unlimited_connections(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", None)]);
    check("L104", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_fallback_when_negative_connections()
{
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", Some("-1"))]);
    check("L109", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_connections_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("min_connections", None)]);
    check("L114", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_connections_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("min_connections", Some("5"))]);
    check("L119", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_min_connections_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L124", &s.min_connections);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_threads_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("min_threads", Some("1"))]);
    check("L129", &s.min_threads);
}

#[tokio::test]
async fn database_configurations__hash_config__test_min_threads_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L134", &s.min_threads);
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_threads", Some("10"))]);
    check("L139", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_default_uses_max_connections_default(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L144", &s.max_connections.map(i64::from));
    check("L145", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_threads_uses_max_connections_when_set() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("max_connections", Some("1"))]);
    check("L150", &s.max_connections.map(i64::from));
    check("L151", &s.max_threads());
}

#[tokio::test]
async fn database_configurations__hash_config__test_max_queue_is_max_threads_multiplied_by_4() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L156", &s.max_threads());
    check("L157", &s.max_queue());
}

#[tokio::test]
async fn database_configurations__hash_config__test_checkout_timeout_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("checkout_timeout", None)]);
    check("L162", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_checkout_timeout_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("checkout_timeout", Some("0"))]);
    check("L167", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_checkout_timeout_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L172", &s.checkout_timeout.as_secs_f64());
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("reaping_frequency", None)]);
    check("L177", &(s.reaping_frequency).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("reaping_frequency", Some("0"))]);
    check("L182", &(s.reaping_frequency).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_reaping_frequency_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L187", &(s.reaping_frequency).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_reaping_frequency_is_reduced_for_low_keepalive()
{
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("keepalive", Some("15"))]);
    check("L192", &(s.reaping_frequency).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_default_when_nil() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("idle_timeout", None)]);
    check("L197", &(s.idle_timeout).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_overrides_with_value() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("idle_timeout", Some("1"))]);
    check("L202", &(s.idle_timeout).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_when_no_idle_timeout_uses_default() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[]);
    check("L207", &(s.idle_timeout).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_idle_timeout_nil_when_less_than_or_equal_to_zero(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let s = settings(&[("idle_timeout", Some("0"))]);
    check("L212", &(s.idle_timeout).map(|d| d.as_secs_f64()));
}

#[tokio::test]
async fn database_configurations__hash_config__test_raises_when_pool_and_max_connections_have_different_values(
) {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_err(
        "L21",
        &PoolSettings::from_pairs(&[("pool", Some("6")), ("max_connections", Some("10"))]),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_raises_when_pool_and_min_connections_are_set() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_err(
        "L32",
        &PoolSettings::from_pairs(&[("pool", Some("6")), ("min_connections", Some("2"))]),
    );
}
use loco_orm::migrate::{DatabaseTasks, DbConfig, SchemaFile};

/// `schema_dump:` a file name, `nil` or `false` (Rails answers the name, or `nil` for both of the others).
#[tokio::test]
async fn database_configurations__hash_config__test_schema_dump_value_set_to_filename() {
    let _cx = Cx::new(&[]).await;
    let c =
        DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Named("my_schema.rb".into()));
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
    check(
        "L227",
        &tasks
            .schema_dump_path(&c, loco_orm::migrate::SchemaFormat::Source, None)
            .map(|p| p.display().to_string()),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_dump_value_set_to_false() {
    let _cx = Cx::new(&[]).await;
    let c = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Disabled);
    let tasks = DatabaseTasks::new("db");
    check(
        "L232",
        &tasks
            .schema_dump_path(&c, loco_orm::migrate::SchemaFormat::Source, None)
            .map(|p| p.display().to_string()),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_database_tasks_defaults_to_true() {
    let _cx = Cx::new(&[]).await;
    check(
        "L237",
        &DbConfig::primary("sqlite::memory:").database_tasks(),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_database_tasks_overrides_with_value() {
    let _cx = Cx::new(&[]).await;
    check(
        "L242",
        &DbConfig::primary("sqlite::memory:")
            .with_database_tasks(false)
            .database_tasks(),
    );
    // `database_tasks: "str"`: anything but `false` is on.
    check(
        "L245",
        &DbConfig::primary("sqlite::memory:")
            .with_database_tasks(true)
            .database_tasks(),
    );
}

fn cache_path(config: &DbConfig, db_dir: &str, explicit: Option<&str>) -> String {
    DatabaseTasks::new(db_dir)
        .cache_dump_filename(config, explicit)
        .display()
        .to_string()
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_primary() {
    let _cx = Cx::new(&[]).await;
    check(
        "L250",
        &cache_path(&DbConfig::primary("sqlite::memory:"), "db", None),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_custom_name() {
    let _cx = Cx::new(&[]).await;
    check(
        "L255",
        &cache_path(&DbConfig::named("alternate", "sqlite::memory:"), "db", None),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_schema_cache_path_default_for_different_db_dir()
{
    let _cx = Cx::new(&[]).await;
    check(
        "L260",
        &cache_path(
            &DbConfig::named("alternate", "sqlite::memory:"),
            "my_db",
            None,
        ),
    );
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
async fn database_configurations__hash_config__test_lazy_schema_cache_path_uses_default_if_config_is_not_present(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L275",
        &cache_path(&DbConfig::named("alternate", "sqlite::memory:"), "db", None),
    );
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
