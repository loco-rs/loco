use loco::{
    settings::Settings,
    wizard::{AssetsOption, BackgroundOption, DBOption, Selections},
    OS,
};
use rstest::rstest;

use super::TestGenerator;

fn read(generator: &TestGenerator, path: &str) -> String {
    std::fs::read_to_string(generator.path(path)).expect(path)
}

#[rstest]
fn deploy_files(
    #[values(DBOption::Sqlite, DBOption::Postgres, DBOption::None)] db: DBOption,
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite
    )]
    background: BackgroundOption,
    #[values(
        AssetsOption::Serverside,
        AssetsOption::Clientside,
        AssetsOption::Inertia,
        AssetsOption::None
    )]
    asset: AssetsOption,
) {
    let selections = Selections {
        db: db.clone(),
        background: background.clone(),
        asset: asset.clone(),
    };
    let mut settings = Settings::from_wizard("my_app", &selections, OS::Linux);
    settings.kamal = true;
    let generator = TestGenerator::generate(settings);

    let dockerfile = read(&generator, "Dockerfile");
    assert!(dockerfile.contains("/app/bin/docker-entrypoint"));
    assert_eq!(
        dockerfile.contains("COPY --from=frontend /app/frontend/dist frontend/dist"),
        matches!(asset, AssetsOption::Clientside | AssetsOption::Inertia)
    );
    // The audit file goes into log/, and the app does not run as root.
    assert!(dockerfile.contains("chown app:app storage log"));
    let entrypoint = read(&generator, "bin/docker-entrypoint");
    assert!(entrypoint.contains("my_app-cli start --all"));
    assert_eq!(
        entrypoint.contains("db prepare --write"),
        // A queue in a SQL database has tables to create too.
        db != DBOption::None
            || matches!(
                background,
                BackgroundOption::QueuePostgres | BackgroundOption::QueueSqlite
            )
    );
    assert!(read(&generator, ".dockerignore").contains("config/credentials/*.key"));

    let deploy: serde_yaml::Value =
        serde_yaml::from_str(&read(&generator, "config/deploy.yml")).expect("deploy.yml is YAML");
    assert_eq!(deploy["proxy"]["healthcheck"]["path"], "/up");
    let secrets = read(&generator, ".kamal/secrets");
    let listed: Vec<&str> = deploy["env"]["secret"]
        .as_sequence()
        .map(|list| list.iter().filter_map(serde_yaml::Value::as_str).collect())
        .unwrap_or_default();
    assert!(
        deploy["env"].get("secret").is_none() || !listed.is_empty(),
        "an empty secret list"
    );
    assert!(!listed.contains(&"KAMAL_REGISTRY_PASSWORD"));
    for name in &listed {
        assert!(
            secrets.contains(&format!("{name}=")),
            "{name} has no secret"
        );
    }

    // Every variable production.yaml insists on comes from the image or Kamal.
    let production = read(&generator, "config/production.yaml");
    for name in [
        "DATABASE_URL",
        "QUEUE_URL",
        "REDIS_URL",
        "JWT_SECRET",
        "HOST",
        "SUPPORT_EMAIL",
        "MAILER_HOST",
        "MAILER_USER",
        "MAILER_PASSWORD",
    ] {
        if production.contains(&format!("get_env(name=\"{name}\")")) {
            assert!(
                listed.contains(&name)
                    || deploy["env"]["clear"].get(name).is_some()
                    || dockerfile.contains(&format!("ENV {name}=")),
                "{name} is never set"
            );
        }
    }
    let sqlite = db == DBOption::Sqlite || background == BackgroundOption::QueueSqlite;
    assert_eq!(deploy.get("volumes").is_some(), sqlite);
}
