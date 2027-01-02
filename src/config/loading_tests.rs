//! What a configuration file may hold, and what its errors say.

use rstest::rstest;
use tree_fs::TreeBuilder;

use super::*;

/// Every section Loco reads, with every block that has its own keys.
const FULL: &str = r#"
logger:
  enable: false
  level: info
  format: compact
  file_appender:
    enable: false
    level: info
    format: compact
    rotation: daily
    max_log_files: 2
server:
  port: 5150
  host: https://example.com
  hosts: [example.com]
  csp:
    report_only: true
  middlewares:
    compression: { enable: true }
    etag: { enable: true }
    limit_payload: { body_limit: 5mb }
    logger: { enable: true }
    catch_panic: { enable: true }
    timeout_request: { enable: true, timeout: 5000 }
    cors: { enable: true, allow_origins: ["https://a.example.com"] }
    static:
      enable: false
      must_exist: false
      precompressed: false
      cache_control: max-age=60
      folder: { uri: /static, path: assets }
      fallback: index.html
    spa: { enable: false }
    secure_headers: { enable: true, preset: github, overrides: { any-header: "1" } }
    remote_ip: { enable: true, source: ConnectInfo }
    fallback: { enable: true }
    request_id: { enable: true }
    method_override: { enable: true }
    respond_to: { enable: true }
    forgery_protection: { enable: true }
workers: { mode: BackgroundAsync, max_concurrent_jobs: 4 }
queue:
  kind: Redis
  uri: redis://localhost
  dangerously_flush: false
  reaper: { age_minutes: 1 }
  process: { max_recoveries: 3 }
mailer:
  stub: true
  smtp:
    enable: false
    host: localhost
    port: 25
    secure: false
    auth: { user: u, password: p }
  defaults: { from: a@example.com, headers: { X-Any: "1" } }
cache: { kind: InMem, max_capacity: 10 }
storage: { kind: Local, path: storage }
auth:
  strategies: [session, jwt]
  jwt:
    secret: s
    expiration: 60
    location: [{ from: Bearer }, { from: Cookie, name: token }]
  session: { secret: s }
  oauth:
    providers:
      github: { client_id: a, client_secret: b, authorize_params: { any: "1" } }
errors: { validation_response: unprocessable_entity }
notifications:
  slack: { webhook_url: "https://example.com" }
  webhook: { url: "https://example.com", headers: { X-Any: "1" } }
  email: { to: [a@example.com] }
  outbound: {}
webhooks:
  any_name: { secret: s }
scheduler:
  output: stdout
  jobs:
    any_job: { run: echo, schedule: "at 10:00 am" }
initializers:
  any_initializer: { any: 1 }
settings:
  anything: { goes: here }
database:
  uri: "sqlite::memory:"
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
"#;

/// The mappings whose keys the app chooses.
const FREE: [&str; 9] = [
    "settings",
    "initializers",
    "webhooks",
    "scheduler.jobs",
    "auth.oauth.providers",
    "auth.oauth.providers.github.authorize_params",
    "server.middlewares.secure_headers.overrides",
    "mailer.defaults.headers",
    "notifications.webhook.headers",
];

fn yaml(text: &str) -> serde_yaml::Value {
    let mut value: serde_yaml::Value = serde_yaml::from_str(text).expect("yaml");
    if cfg!(not(loco_db)) {
        value.as_mapping_mut().unwrap().remove("database");
    }
    value
}

fn load(text: &str) -> Result<Config> {
    load_in(&Environment::Test, "test.yaml", text)
}

fn load_in(environment: &Environment, file: &str, text: &str) -> Result<Config> {
    let tree = TreeBuilder::default()
        .drop(true)
        .add_file(file, text)
        .create()
        .expect("config folder");
    Config::from_folder(environment, &tree.root)
}

fn error_of(text: &str) -> String {
    load(text).expect_err("must not load").to_string()
}

/// `FULL` with `key: value` at the dotted path.
fn full_with(path: &str, value: serde_yaml::Value) -> String {
    let mut root = yaml(FULL);
    let (parents, key) = path.rsplit_once('.').unwrap_or(("", path));
    let mut at = &mut root;
    for name in parents.split('.').filter(|name| !name.is_empty()) {
        let map = at.as_mapping_mut().expect("a mapping");
        at = map
            .entry(name.into())
            .or_insert_with(|| serde_yaml::Value::Mapping(serde_yaml::Mapping::new()));
    }
    at.as_mapping_mut()
        .expect("a mapping")
        .insert(key.into(), value);
    serde_yaml::to_string(&root).expect("yaml")
}

/// `FULL` with the text `raw` as the value at the dotted path.
fn full_with_raw(path: &str, raw: &str) -> String {
    full_with(path, "RAW_VALUE_HERE".into()).replace("RAW_VALUE_HERE", raw)
}

fn set_env(name: &str, value: &str) {
    // SAFETY: each test uses its own variable.
    unsafe { std::env::set_var(name, value) };
}

/// The dotted paths of all mappings in `value`, those in lists left out.
fn mappings(value: &serde_yaml::Value, path: &str, found: &mut Vec<String>) {
    if let serde_yaml::Value::Mapping(map) = value {
        found.push(path.to_string());
        for (key, value) in map {
            let key = key.as_str().expect("a text key");
            let path = if path.is_empty() {
                key.to_string()
            } else {
                format!("{path}.{key}")
            };
            mappings(value, &path, found);
        }
    }
}

#[test]
fn a_key_that_nothing_reads_is_refused_wherever_it_is() {
    load(&serde_yaml::to_string(&yaml(FULL)).unwrap()).expect("the full config loads");

    let mut places = Vec::new();
    mappings(&yaml(FULL), "", &mut places);
    assert!(places.len() > 45, "{places:?}");
    for place in places {
        let path = if place.is_empty() {
            "zz_unknown".to_string()
        } else {
            format!("{place}.zz_unknown")
        };
        let free = FREE.contains(&place.as_str())
            || place.starts_with("settings.")
            || place.starts_with("initializers.");
        if free {
            // The names are the app's; what they hold may still be checked.
            continue;
        }
        let err = error_of(&full_with(&path, 1.into()));
        assert!(
            err.contains(&format!("unknown key `{path}`")),
            "{path}: {err}"
        );
    }

    for free in [
        "settings.anything.zz_unknown",
        "initializers.zz_unknown",
        "auth.oauth.providers.github.authorize_params.zz_unknown",
        "server.middlewares.secure_headers.overrides.zz_unknown",
        "mailer.defaults.headers.zz_unknown",
        "notifications.webhook.headers.zz_unknown",
    ] {
        load(&full_with(free, "1".into())).unwrap_or_else(|err| panic!("{free}: {err}"));
    }
}

#[rstest]
#[case("server.middlewares.forgery_protecton", "forgery_protection")]
#[case("server.middlewares.cors.allow_origin", "allow_origins")]
#[case("server.middlewares.remote_ip.sources", "source")]
#[case("server.middleware", "middlewares")]
#[case("server.hostss", "hosts")]
#[case("server.bindng", "binding")]
#[case("auht", "auth")]
#[case("auth.session.secert", "secret")]
#[case("auth.session.max_ag", "max_age")]
#[case("auth.strategy", "strategies")]
#[case("auth.jwt.locaton", "location")]
#[case("queue.num_worker", "num_workers")]
#[case("queue.reaper.age_minute", "age_minutes")]
#[case("queue.process.max_recovery", "max_recoveries")]
#[case("cache.max_capcity", "max_capacity")]
#[case("storage.pth", "path")]
#[case("mailer.smtp.auth.pasword", "password")]
#[case("logger.levle", "level")]
#[case("scheduler.jobs.any_job.shedule", "schedule")]
fn an_unknown_key_names_its_path_and_the_nearest_one(#[case] path: &str, #[case] nearest: &str) {
    for (environment, file) in [
        (Environment::Development, "development.yaml"),
        (Environment::Test, "test.yaml"),
        (Environment::Production, "production.yaml"),
    ] {
        let err = load_in(&environment, file, &full_with(path, "x".into()))
            .expect_err("must not load")
            .to_string();
        assert!(err.contains(&format!("unknown key `{path}`")), "{err}");
        assert!(err.contains(&format!("did you mean `{nearest}`")), "{err}");
        assert!(err.contains(file), "{err}");
    }
}

/// Names an app may choose freely, but not a misspelling of a known one.
#[rstest]
#[case(
    "server.middlewares.secure_headers.overrides.X-Frame-Option",
    "X-Frame-Options"
)]
#[case(
    "server.middlewares.secure_headers.overrides.x_frame_options",
    "X-Frame-Options"
)]
#[case(
    "server.middlewares.secure_headers.overrides.Content-Secuirty-Policy",
    "Content-Security-Policy"
)]
#[case(
    "server.middlewares.secure_headers.overrides.Strict-Transport-Policy",
    "Strict-Transport-Security"
)]
#[case(
    "server.middlewares.secure_headers.overrides.Strct-Trnsprt-Scrty",
    "Strict-Transport-Security"
)]
#[case(
    "server.middlewares.secure_headers.overrides.HSTS",
    "Strict-Transport-Security"
)]
#[case(
    "server.middlewares.secure_headers.overrides.X-Frame-Policy",
    "X-Frame-Options"
)]
#[case("auth.oauth.providers.github.authorize_params.promt", "prompt")]
#[case("auth.oauth.providers.github.authorize_params.Prompt", "prompt")]
#[case("auth.oauth.providers.github.authorize_params.MAX_AGE", "max_age")]
#[case(
    "auth.oauth.providers.github.authorize_params.alow_signup",
    "allow_signup"
)]
fn a_misspelled_header_or_parameter_is_refused(#[case] path: &str, #[case] nearest: &str) {
    let err = error_of(&full_with(path, "x".into()));
    assert!(err.contains(&format!("unknown key `{path}`")), "{err}");
    assert!(err.contains(&format!("did you mean `{nearest}`")), "{err}");
    let right = path
        .rsplit_once('.')
        .map(|(parent, _)| format!("{parent}.{nearest}"));
    load(&full_with(&right.unwrap(), "x".into())).expect("loads");
}

/// A name that looks like a known header loads once the known one is set too.
#[test]
fn a_header_of_the_app_beside_the_known_one_loads() {
    let with = |overrides: &str| {
        full_with(
            "server.middlewares.secure_headers.overrides",
            serde_yaml::from_str(overrides).unwrap(),
        )
    };
    for environment in [Environment::Development, Environment::Production] {
        let file = format!("{environment}.yaml");
        let err = load_in(&environment, &file, &with("{ X-Frame-Id: a }"))
            .expect_err("must not load")
            .to_string();
        assert!(err.contains("overrides.X-Frame-Id`"), "{err}");
        assert!(err.contains("set `X-Frame-Options` as well"), "{err}");
    }
    load(&with("{ X-Frame-Id: a, x-frame-options: DENY }")).expect("loads");
}

/// Two names are as near as each other: the value tells, or both are named.
#[test]
fn a_key_as_near_to_two_names_suggests_the_one_that_fits() {
    let hots = |value: &str| {
        error_of(&full_with(
            "server.hots",
            serde_yaml::from_str(value).unwrap(),
        ))
    };
    let err = hots("[example.com]");
    assert!(err.contains("did you mean `hosts`?"), "{err}");
    let err = hots("example.com");
    assert!(err.contains("did you mean `host` or `hosts`?"), "{err}");
}

#[test]
fn a_key_written_for_the_one_that_chooses_the_kind_is_named() {
    for (path, block, unknown, hint) in [
        (
            "auth.jwt.location",
            "{ form: Cookie, name: token }",
            "auth.jwt.location.form",
            "did you mean `from`",
        ),
        (
            "auth.jwt.location",
            "[{ from: Bearer }, { type: Bearer }]",
            "auth.jwt.location.1.type",
            "valid keys are `from`, `name`",
        ),
        (
            "auth.jwt.location",
            "{ from: Cookie, nme: token }",
            "auth.jwt.location.nme",
            "did you mean `name`",
        ),
        (
            "cache",
            "{ knd: InMem }",
            "cache.knd",
            "did you mean `kind`",
        ),
    ] {
        let err = error_of(&full_with(path, serde_yaml::from_str(block).unwrap()));
        assert!(err.contains(&format!("unknown key `{unknown}`")), "{err}");
        assert!(err.contains(hint), "{err}");
    }
}

#[test]
fn an_oauth_provider_without_a_strategy_must_be_a_known_one() {
    let with = |name: &str, provider: &str| {
        load(&full_with(
            &format!("auth.oauth.providers.{name}"),
            serde_yaml::from_str(provider).unwrap(),
        ))
    };
    let err = with("gogle", "{ client_id: a, client_secret: b }")
        .expect_err("must not load")
        .to_string();
    assert!(err.contains("auth.oauth.providers.gogle"), "{err}");
    assert!(err.contains("did you mean `google`"), "{err}");
    let err = with("gitlab", "{ client_id: a, client_secret: b }")
        .expect_err("must not load")
        .to_string();
    assert!(err.contains("strategy: generic"), "{err}");
    with("google", "{ client_id: a, client_secret: b }").expect("loads");
    with(
        "gogle",
        "{ strategy: google, client_id: a, client_secret: b }",
    )
    .expect("loads");
}

#[test]
fn all_unknown_keys_are_reported_at_once() {
    let text = full_with("server.hostss", 1.into()).replace("workers:", "wrokers:");
    let err = error_of(&text);
    assert!(err.contains("`server.hostss`"), "{err}");
    assert!(err.contains("`wrokers`"), "{err}");
}

#[test]
fn a_kind_without_settings_takes_no_other_key() {
    for (path, block, unknown) in [
        ("cache", "{ kind: 'Null', uri: x }", "cache.uri"),
        ("storage", "{ kind: 'Null', path: x }", "storage.path"),
        (
            "auth.jwt.location",
            "{ from: Bearer, nam: x }",
            "auth.jwt.location.nam",
        ),
        (
            "auth.jwt.location",
            "[{ from: Bearer }, { from: Bearer, nam: x }]",
            "auth.jwt.location.1.nam",
        ),
        (
            "auth.jwt.location",
            "{ from: Cookie, name: token, nam: x }",
            "auth.jwt.location.nam",
        ),
    ] {
        let err = error_of(&full_with(path, serde_yaml::from_str(block).unwrap()));
        assert!(err.contains(&format!("unknown key `{unknown}`")), "{err}");
    }
}

#[test]
fn a_key_that_2_0_dropped_says_what_to_do() {
    let err = error_of(&full_with(
        "server.middlewares.remote_ip.trusted_proxies",
        serde_yaml::from_str("[10.0.0.0/8]").unwrap(),
    ));
    assert!(err.contains("remote_ip.trusted_proxies`"), "{err}");
    assert!(err.contains("removed in 1.0"), "{err}");
    assert!(err.contains("remote_ip.source"), "{err}");
}

#[cfg(loco_db)]
#[test]
fn the_databases_of_multi_db_are_checked() {
    let database = yaml(FULL)["database"].clone();
    let multi_db = |database: serde_yaml::Value| {
        let mut map = serde_yaml::Mapping::new();
        map.insert("replica".into(), database);
        full_with("initializers.multi_db", map.into())
    };
    load(&multi_db(database.clone())).expect("loads");

    let mut typo = database;
    typo.as_mapping_mut()
        .unwrap()
        .insert("max_conections".into(), 5.into());
    let err = error_of(&multi_db(typo));
    assert!(
        err.contains("unknown key `initializers.multi_db.replica.max_conections`"),
        "{err}"
    );
    assert!(err.contains("did you mean `max_connections`"), "{err}");
}

#[test]
fn cors_without_origins_does_not_load() {
    for cors in ["{ enable: true }", "{ enable: true, allow_origins: [] }"] {
        let cors: serde_yaml::Value = serde_yaml::from_str(cors).unwrap();
        let err = error_of(&full_with("server.middlewares.cors", cors));
        assert!(
            err.contains("server.middlewares.cors.allow_origins"),
            "{err}"
        );
    }
    for cors in [
        "{ enable: false }",
        "{ enable: true, allow_origins: ['*'] }",
    ] {
        let cors: serde_yaml::Value = serde_yaml::from_str(cors).unwrap();
        load(&full_with("server.middlewares.cors", cors)).expect("loads");
    }
}

#[test]
fn a_secret_of_digits_is_text() {
    set_env("LOCO_TEST_DIGITS", "8811223344");
    set_env("LOCO_TEST_ZEROS", "00123");
    set_env("LOCO_TEST_TRUE", "true");
    let digits = "<%= get_env(name=\"LOCO_TEST_DIGITS\") %>";
    let zeros = "<%= get_env(name=\"LOCO_TEST_ZEROS\") %>";
    let truth = "<%= get_env(name=\"LOCO_TEST_TRUE\") %>";

    let config = load(&full_with_raw("mailer.smtp.auth.password", digits)).unwrap();
    let auth = config.mailer.unwrap().smtp.unwrap().auth.unwrap();
    assert_eq!(auth.password, "8811223344");

    for (raw, want) in [(digits, "8811223344"), (zeros, "00123"), (truth, "true")] {
        let config = load(&full_with_raw("auth.session.secret", raw)).unwrap();
        let secret = config.auth.unwrap().session.unwrap().secret;
        assert_eq!(secret.as_deref(), Some(want));

        // Behind `kind:` too, where serde reads the block before its fields.
        let config = load(&full_with_raw("queue.uri", raw)).unwrap();
        match config.queue.unwrap() {
            QueueConfig::Redis(queue) => assert_eq!(queue.uri, want),
            #[allow(unreachable_patterns)]
            _ => panic!("not a redis queue"),
        }
    }

    #[derive(Debug, serde::Deserialize)]
    struct Settings {
        pin: String,
        count: u64,
    }
    let text = full_with_raw("settings.pin", digits).replace("anything:", "count: 3\n  anything:");
    let settings: Settings = load(&text).unwrap().settings().unwrap();
    assert_eq!((settings.pin.as_str(), settings.count), ("8811223344", 3));
}

/// `ctx.settings()` and the `Settings` extractor read the block as
/// `ctx.config.settings()` does.
#[tokio::test]
async fn a_secret_of_digits_is_text_in_the_settings_of_the_context() {
    #[derive(Debug, serde::Deserialize)]
    struct Settings {
        pin: String,
    }

    set_env("LOCO_TEST_CTX_DIGITS", "8811223344");
    let digits = "<%= get_env(name=\"LOCO_TEST_CTX_DIGITS\") %>";
    let mut ctx = crate::tests_cfg::app::get_app_context().await;
    ctx.config = load(&full_with_raw("settings.pin", digits)).unwrap();
    assert_eq!(ctx.settings::<Settings>().unwrap().pin, "8811223344");
}

/// Values that YAML reads as something else than text, or not at all.
#[rstest]
#[case::digits("LOCO_TEST_E1", "8811223344")]
#[case::text("LOCO_TEST_E2", "hunter2secretvalue")]
#[case::list("LOCO_TEST_E3", "[hunter2secret")]
#[case::tag("LOCO_TEST_E4", "!hunter2 secretvalue")]
#[case::alias("LOCO_TEST_E5", "*hunter2secret")]
#[case::mapping("LOCO_TEST_E6", "hunter2: secret: value")]
#[case::quote("LOCO_TEST_E7", "\"hunter2\" secret")]
#[case::lines("LOCO_TEST_E8", "hunter2\nsecretvalue: 1")]
fn an_error_never_quotes_a_variable(#[case] name: &str, #[case] value: &str) {
    set_env(name, value);
    let tag = format!("<%= get_env(name=\"{name}\") %>");
    let mut errors = 0;
    for path in [
        "server.port",
        "server.middlewares.cors.enable",
        "server.middlewares.cors.allow_origins",
        "server.middlewares.limit_payload.body_limit",
        "server.middlewares.timeout_request.timeout",
        "logger.level",
        "workers.mode",
        "queue.kind",
        "queue.reaper",
        "queue.reaper.age_minutes",
        "queue.process.max_recoveries",
        "cache.kind",
        "cache.max_capacity",
        "storage.kind",
        "auth.jwt.expiration",
        "auth.jwt.location",
        "auth.strategies",
        "mailer.smtp.auth",
        "mailer.smtp.port",
        "mailer.smtp.auth.password",
        "scheduler.jobs.any_job",
        "webhooks.any_name",
        "webhooks.any_name.scheme",
        "settings.key",
    ] {
        let err = match load(&full_with_raw(path, &tag)) {
            Ok(config) => {
                #[derive(Debug, serde::Deserialize)]
                struct Settings {
                    #[allow(dead_code)]
                    key: bool,
                }
                if path != "settings.key" {
                    continue;
                }
                config.settings::<Settings>().expect_err("not a bool")
            }
            Err(err) => err,
        };
        errors += 1;
        for shown in [err.to_string(), format!("{err:?}")] {
            for part in ["8811223344", "hunter2", "secretvalue"] {
                assert!(!shown.contains(part), "{path}: {shown}");
            }
        }
    }
    assert!(errors > 10, "only {errors} errors");
}

#[test]
fn an_error_names_the_key_and_the_variable() {
    set_env("LOCO_TEST_BAD_PORT", "not-a-port-9917");
    let err = error_of(&full_with_raw(
        "server.port",
        "<%= get_env(name=\"LOCO_TEST_BAD_PORT\") %>",
    ));
    assert!(err.contains("server.port"), "{err}");
    assert!(err.contains("LOCO_TEST_BAD_PORT"), "{err}");
    assert!(!err.contains("9917"), "{err}");

    // A plain value is no secret, and the error is clearer with it.
    let err = error_of(&full_with("server.port", "not-a-port".into()));
    assert!(err.contains("server.port"), "{err}");
    assert!(err.contains("not-a-port"), "{err}");

    // Unless its key says otherwise.
    let err = error_of(&full_with("mailer.smtp.auth.password", 55_667_788.into()));
    assert!(err.contains("mailer.smtp.auth.password"), "{err}");
    assert!(!err.contains("55667788"), "{err}");

    set_env("LOCO_TEST_BREAKS", "[oops-9917");
    let err = error_of(&full_with_raw(
        "server.host",
        "<%= get_env(name=\"LOCO_TEST_BREAKS\") %>",
    ));
    assert!(err.contains("LOCO_TEST_BREAKS"), "{err}");
    assert!(err.contains("double quotes"), "{err}");
    assert!(!err.contains("9917"), "{err}");
}

#[test]
fn a_filter_does_not_quote_the_variable_either() {
    set_env("LOCO_TEST_FILTER", "hunter2secretvalue");
    let err = load(&full_with_raw(
        "server.port",
        "<%= get_env(name=\"LOCO_TEST_FILTER\") | int %>",
    ))
    .expect_err("not a number");
    assert!(!err.to_string().contains("hunter2"), "{err}");
    assert!(!format!("{err:?}").contains("hunter2"), "{err:?}");
}

#[test]
fn what_comes_from_a_variable_is_masked() {
    set_env("LOCO_TEST_APP_VALUE", "value-from-outside");
    set_env("LOCO_TEST_PORT", "6123");
    set_env("LOCO_TEST_TOKEN", "9911773355");
    set_env("LOCO_TEST_LIST", "one-listed, two-listed");
    let text = full_with_raw(
        "settings.region",
        "eu-<%= get_env(name=\"LOCO_TEST_APP_VALUE\") %>",
    )
    .replace(
        "anything:",
        "list: [<%= get_env(name=\"LOCO_TEST_LIST\") %>]\n  number: <%= \
         get_env(name=\"LOCO_TEST_TOKEN\") %>\n  stripe_key: sk_live_written\n  plain: \
         shown-as-is\n  fallback: <%= get_env(name=\"LOCO_TEST_UNSET\", default=\"shown-default\") \
         %>\n  anything:",
    )
    .replace(
        "port: 5150",
        "port: <%= get_env(name=\"LOCO_TEST_PORT\") %>\n  ident: <%= \
         get_env(name=\"LOCO_TEST_TOKEN\") %>",
    );
    let config = load(&text).unwrap();
    for shown in [
        config.to_string(),
        format!("{config:?}"),
        config.masked_json().unwrap().to_string(),
    ] {
        for secret in [
            "value-from-outside",
            "9911773355",
            "one-listed",
            "two-listed",
            "sk_live_written",
        ] {
            assert!(!shown.contains(secret), "{secret}: {shown}");
        }
        for plain in ["shown-as-is", "shown-default", "6123"] {
            assert!(shown.contains(plain), "{plain}: {shown}");
        }
    }
}

#[test]
fn a_variable_in_a_command_and_a_generated_word_are_masked() {
    set_env("LOCO_TEST_CURL_AUTH", "hunter2-login");
    let text = full_with_raw(
        "scheduler.jobs.any_job.run",
        "\"curl -u shop:<%= get_env(name='LOCO_TEST_CURL_AUTH') %> https://example.com/\"",
    )
    .replace(
        "  anything:",
        "  sk: short\n  stripe: { live: 4eC39HqLyjWDarjtT1zdp7dc }\n  theme: \
         solarized-dark-2024-edition\n  anything:",
    );
    let shown = load(&text).unwrap().masked_json().unwrap();
    assert_eq!(shown["scheduler"]["jobs"]["any_job"]["run"], "[secret]");
    let shown = shown.to_string();
    for secret in ["hunter2-login", "short", "4eC39HqLyjWDarjtT1zdp7dc"] {
        assert!(!shown.contains(secret), "{secret}: {shown}");
    }
    assert!(shown.contains("solarized-dark-2024-edition"), "{shown}");
}

/// The value of a wrong type may be a secret that was put under the wrong key.
#[test]
fn an_error_about_a_type_leaves_a_generated_word_out() {
    let text = full_with_raw("server.port", "a1B2c3D4e5F6g7H8i9J0");
    let err = load(&text).unwrap_err().to_string();
    assert!(err.contains("server.port"), "{err}");
    assert!(!err.contains("a1B2c3"), "{err}");
    let err = load(&full_with_raw("server.port", "eighty"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("eighty"), "{err}");
}

/// Finding out what came from a variable renders and parses the file again for each one.
#[test]
fn a_file_is_read_once_until_somebody_asks_what_came_from_a_variable() {
    set_env("LOCO_TEST_ONCE_PORT", "6124");
    set_env("LOCO_TEST_ONCE_REGION", "region-from-outside");
    let text = full_with_raw(
        "settings.region",
        "<%= get_env(name=\"LOCO_TEST_ONCE_REGION\") %>",
    )
    .replace(
        "port: 5150",
        "port: <%= get_env(name=\"LOCO_TEST_ONCE_PORT\") %>",
    );
    let config = load(&text).unwrap();
    assert!(!config.sources.traced());

    // What it shows then is what was loaded, not what the variable holds now.
    set_env("LOCO_TEST_ONCE_REGION", "changed-since");
    let shown = config.masked_json().unwrap().to_string();
    assert!(config.sources.traced());
    assert!(!shown.contains("region-from-outside"), "{shown}");
    assert!(!shown.contains("changed-since"), "{shown}");
    assert!(shown.contains("6124"), "{shown}");
}

#[test]
fn a_value_the_local_file_replaces_is_no_longer_the_variables() {
    set_env("LOCO_TEST_MERGE_A", "base-secret");
    set_env("LOCO_TEST_MERGE_B", "local-secret");
    let base = full_with_raw("settings.one", "<%= get_env(name=\"LOCO_TEST_MERGE_A\") %>").replace(
        "one:",
        "two: <%= get_env(name=\"LOCO_TEST_MERGE_A\") %>\n  one:",
    );
    let local = "settings:\n  one: written-here\n  three: <%= \
                 get_env(name=\"LOCO_TEST_MERGE_B\") %>\n";
    let tree = TreeBuilder::default()
        .drop(true)
        .add_file("test.yaml", &base)
        .add_file("test.local.yaml", local)
        .create()
        .unwrap();
    let config = Config::from_folder(&Environment::Test, &tree.root).unwrap();
    let shown = config.masked_json().unwrap().to_string();
    assert!(shown.contains("written-here"), "{shown}");
    for secret in ["base-secret", "local-secret"] {
        assert!(!shown.contains(secret), "{secret}: {shown}");
    }
}

/// The configurations in this repository.
#[cfg(all(loco_db, feature = "auth", feature = "mailer"))]
mod in_the_repository {
    use super::*;

    /// Text with every variable set, so a file that requires some still renders.
    fn with_variables(text: &str) -> String {
        let call = regex::Regex::new(
            r#"(get_env|credential)\(name=(?:"(\w+(?:\.\w+)*)"|'(\w+(?:\.\w+)*)')\)"#,
        )
        .unwrap();
        call.replace_all(text, |found: &regex::Captures<'_>| {
            let value = match found.get(2).or_else(|| found.get(3)).unwrap().as_str() {
                "HOST" => "https://example.com",
                "PORT" => "5150",
                _ => "postgres://localhost/app",
            };
            format!("get_env(name='LOCO_NOT_SET', default='{value}')")
        })
        .into_owned()
    }

    fn files(folder: &Path, ending: &str, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | "dist") {
                    files(&path, ending, found);
                }
            } else if name.ends_with(ending) {
                found.push(path);
            }
        }
    }

    #[test]
    fn the_configs_of_the_examples_load() {
        let root = &Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut configs = Vec::new();
        files(&root.join("examples"), ".yaml", &mut configs);
        files(&root.join("tests/golden"), ".yaml", &mut configs);
        configs.retain(|path| path.parent().is_some_and(|p| p.ends_with("config")));
        // Not in the published crate.
        assert!(configs.len() > 15 || !root.join("examples").exists());
        for path in configs {
            let mut text = with_variables(&fs::read_to_string(&path).unwrap());
            // An app without a database, read by a build that has one.
            if !text.contains("\ndatabase:") {
                let database = serde_yaml::Mapping::from_iter([(
                    "database".into(),
                    yaml(FULL)["database"].clone(),
                )]);
                text = format!("{text}\n{}", serde_yaml::to_string(&database).unwrap());
            }
            load(&text).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        }
    }

    /// The yaml snippets of a markdown file or of the docs in a Rust file.
    fn snippets(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let Some((before, info)) = line.split_once("```") else {
                continue;
            };
            if !(info.starts_with("yaml") || info.starts_with("yml")) {
                continue;
            }
            let body: Vec<&str> = lines
                .by_ref()
                .take_while(|line| !line.contains("```"))
                .map(|line| line.get(before.len()..).unwrap_or_default())
                .collect();
            // One block may show the alternatives of a section.
            let (mut part, mut seen) = (Vec::new(), Vec::new());
            for line in body {
                let section = line.split_once(':').filter(|(key, _)| {
                    !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                });
                if let Some((key, _)) = section {
                    if seen.contains(&key) {
                        found.push(part.join("\n"));
                        part.clear();
                        seen.clear();
                    }
                    seen.push(key);
                }
                part.push(line);
            }
            found.push(part.join("\n"));
        }
        found
    }

    #[test]
    fn the_snippets_in_the_docs_hold_no_unknown_key() {
        let root = &Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut paths = Vec::new();
        files(&root.join("src"), ".rs", &mut paths);
        files(&root.join("website/src/content/docs"), ".md", &mut paths);
        files(&root.join("website/src/content/docs"), ".mdx", &mut paths);
        files(&root.join("skills"), ".md", &mut paths);

        let valid: Vec<String> = yaml(FULL)
            .as_mapping()
            .unwrap()
            .keys()
            .map(|key| key.as_str().unwrap().to_string())
            .collect();
        let (mut checked, mut wrong) = (0, Vec::new());
        for path in paths {
            let text = fs::read_to_string(&path).unwrap();
            for snippet in snippets(&text.replace("\\\"", "\"")) {
                let Ok(rendered) = template::render(&with_variables(&snippet)) else {
                    wrong.push(format!("{}: does not render:\n{snippet}", path.display()));
                    continue;
                };
                let map = match serde_yaml::from_str(&rendered) {
                    Ok(serde_yaml::Value::Mapping(map)) => map,
                    Ok(_) => continue,
                    Err(err) => {
                        let config = |line: &str| valid.iter().any(|v| line == format!("{v}:"));
                        if rendered.lines().any(config) {
                            wrong.push(format!("{}: {err}\n{snippet}", path.display()));
                        }
                        continue;
                    }
                };
                // Another tool's file, for example a workflow or Compose.
                if !map.keys().any(|key| {
                    key.as_str()
                        .is_some_and(|key| valid.iter().any(|v| v == key))
                }) {
                    continue;
                }
                checked += 1;
                // A snippet shows a part. The rest comes from the full config.
                let mut base = yaml(FULL);
                for section in ["queue", "cache", "storage"] {
                    if map.contains_key(section) {
                        base.as_mapping_mut().unwrap().remove(section);
                    }
                }
                let base = merge_yaml(base, serde_yaml::Value::Mapping(map));
                if let Err(err) = load(&serde_yaml::to_string(&base).unwrap()) {
                    // A kind that this build leaves out.
                    if err.to_string().contains("feature of `loco-rs`") {
                        continue;
                    }
                    wrong.push(format!("{}: {err}\n{snippet}", path.display()));
                }
            }
        }
        assert!(checked > 20, "only {checked} snippets");
        assert!(wrong.is_empty(), "{}", wrong.join("\n----\n"));
    }
}

/// What is not written is shown as what the app does, not as `null`.
#[cfg(feature = "cli")]
#[test]
fn the_shown_config_has_the_defaults_in_force() {
    let mut config = crate::tests_cfg::config::test_config();
    config.server.middlewares = serde_yaml::from_str("etag: {enable: false}").unwrap();
    config.server.hosts = None;
    config.server.host = "https://shop.example".to_string();
    let shown = |environment| config.masked_in_force(&environment).unwrap()["server"].clone();

    let production = shown(Environment::Production);
    let middlewares = production["middlewares"].as_object().unwrap();
    assert!(middlewares.values().all(serde_json::Value::is_object));
    assert_eq!(middlewares["etag"]["enable"], false);
    assert_eq!(middlewares["secure_headers"]["preset"], "rails");
    assert_eq!(middlewares["fallback"]["enable"], false);
    assert_eq!(production["hosts"], serde_json::json!(["shop.example"]));

    let development = shown(Environment::Development);
    assert_eq!(development["middlewares"]["fallback"]["enable"], true);
    assert_eq!(development["hosts"][0], ".localhost");
    assert_eq!(shown(Environment::Test)["hosts"], serde_json::json!(["*"]));
}

/// An address where a section belongs holds its password in plain sight.
#[test]
fn a_text_in_place_of_a_section_is_not_repeated() {
    for path in [
        "database",
        "queue",
        "cache",
        "auth",
        "auth.jwt",
        "auth.session",
        "mailer",
        "mailer.smtp",
        "mailer.smtp.auth",
        "notifications",
        "notifications.slack",
        "webhooks",
        "webhooks.github",
        "server",
        "server.middlewares",
        "logger",
        "scheduler",
        "scheduler.jobs",
        "workers",
    ] {
        for text in [
            "postgres://app:hunter22@db.internal:5432/app",
            "hunter22",
            "https://hooks.example.com/hunter22",
        ] {
            let err = error_of(&full_with(path, text.into()));
            assert!(!err.contains("hunter22"), "{path}: {err}");
            assert!(err.contains(path.split('.').next().unwrap()), "{err}");
        }
    }
}

/// A plain value of the wrong type is still shown, to find it by.
#[test]
fn a_wrong_plain_value_is_shown() {
    let err = error_of(&full_with("server.port", "eighty".into()));
    assert!(err.contains("eighty"), "{err}");
}
