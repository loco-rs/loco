use loco::{
    settings::Settings,
    wizard::{AssetsOption, BackgroundOption, DBOption, Selections},
    OS,
};
use rstest::rstest;

use super::TestGenerator;
use crate::assertion;

fn read(generator: &TestGenerator, path: &str) -> String {
    std::fs::read_to_string(generator.path(path)).expect(path)
}

fn generate(kamal: bool) -> TestGenerator {
    let selections = Selections {
        db: DBOption::Postgres,
        background: BackgroundOption::Async,
        asset: AssetsOption::None,
    };
    let mut settings = Settings::from_wizard("my_app", &selections, OS::Linux);
    settings.kamal = kamal;
    TestGenerator::generate(settings)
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
    // Mail templates are embedded in a server-rendered app, and read from disk in the others.
    assert_eq!(
        dockerfile.contains("COPY --from=build /app/assets assets\n"),
        asset != AssetsOption::Serverside
    );
    // A binary needs the glibc it was linked with, or a later one.
    let debian = dockerfile
        .lines()
        .find_map(|line| line.strip_prefix("FROM rust:")?.strip_suffix(" AS build"))
        .and_then(|tag| tag.rsplit('-').next())
        .expect("the build stage names its Debian");
    assert!(dockerfile.contains(&format!("\nFROM debian:{debian}-slim\n")));
    // Both stages have a glibc that reads packed relocations.
    assert!(
        dockerfile.contains("RUN cargo rustc --profile deploy --bin my_app-cli")
            && dockerfile.contains(" -- -C link-arg=-Wl,-z,pack-relative-relocs\n"),
        "{dockerfile}"
    );
    assert!(dockerfile.contains("COPY --from=build /app/target/deploy/my_app-cli "));
    let cargo = assertion::toml::load(generator.path("Cargo.toml"));
    let deploy = &cargo["profile"]["deploy"];
    assert_eq!(deploy["inherits"].as_str(), Some("release"));
    assert_eq!(deploy["opt-level"].as_str(), Some("s"));
    // Set in the stage that runs the app; a process reads it only when it starts.
    let runtime = dockerfile.rsplit("\nFROM ").next().unwrap_or_default();
    assert!(runtime.contains("\nENV GLIBC_TUNABLES=glibc.malloc.tcache_count=100\n"));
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
    assert_eq!(
        entrypoint.contains("if [ \"${DB_AUTO_MIGRATE:-true}\" != \"false\" ]; then\n"),
        db != DBOption::None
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

/// `docker stop` kills a container after 10 seconds unless it is told otherwise,
/// in the middle of the shutdown the app gives its requests and jobs.
#[test]
fn a_container_is_not_killed_before_the_app_has_shut_down() {
    let generator = generate(true);
    let deploy: serde_yaml::Value =
        serde_yaml::from_str(&read(&generator, "config/deploy.yml")).expect("deploy.yml is YAML");
    let stop_timeout = deploy["servers"]["web"]["options"]["stop-timeout"]
        .as_u64()
        .expect("a stop timeout");
    let production = read(&generator, "config/production.yaml");
    let shutdown_timeout: u64 = production
        .lines()
        .find_map(|line| line.strip_prefix("shutdown_timeout: "))
        .expect("a shutdown timeout")
        .parse()
        .expect("milliseconds");
    assert!(stop_timeout * 1000 > shutdown_timeout);
}

/// No file with secrets is committed, whatever directory or environment it is
/// for; the example is. Nor is a file that a user of the app uploaded.
#[test]
fn git_ignores_every_env_file_and_the_uploads() {
    let generator = generate(false);
    let root = generator.path("");
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .status()
            .expect("git")
            .success()
    };
    assert!(git(&["init", "--quiet"]));
    for ignored in [
        ".env",
        ".env.production",
        ".env.development.local",
        "frontend/.env.local",
        "storage/uploads/blobs/0a1b",
    ] {
        assert!(git(&["check-ignore", "--quiet", ignored]), "{ignored}");
    }
    assert!(!git(&["check-ignore", "--quiet", ".env.example"]));
}

/// A pattern of .dockerignore without `**/` matches in the root alone.
#[test]
fn docker_ignores_secrets_in_every_directory() {
    let dockerignore = read(&generate(false), ".dockerignore");
    let lines: Vec<&str> = dockerignore.lines().collect();
    for pattern in ["**/.env*", "**/config/*.local.yaml", "**/*.sqlite"] {
        assert!(lines.contains(&pattern), "{pattern}: {dockerignore}");
    }
}
