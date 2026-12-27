//! `adapters/postgresql/dbconsole_test.rb` and `adapters/sqlite3/dbconsole_test.rb` (unit XN, D3305):
//! the command line and environment `rails dbconsole` runs, as `EnvConfig::dbconsole` builds them.
//! Rails mocks `find_cmd_and_exec` and asserts it was called with the arguments (`assert true`), then
//! reads `ENV[..]`; here the command is a value, so the arguments are compared and the environment read.
use std::path::PathBuf;

use loco_orm::database_url::{
    DatabaseConfigs, DatabaseUrl, DbConsoleCommand, DbConsoleOptions, EnvConfig,
};
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `make_db_config(adapter:, database:, ..)`: a `primary` configuration of `test`.
fn config(url: &str) -> EnvConfig {
    DatabaseConfigs::new()
        .named("test", "primary", DatabaseUrl::parse(url).unwrap())
        .configurations()
        .remove(0)
}

/// `assert_find_cmd_and_exec_called_with(args)`.
fn called_with(key: &str, cmd: &DbConsoleCommand, program: &str, args: &[&str]) {
    let held = cmd.program == program && cmd.args == args;
    check_held(key, &["assert"], held);
}

// ---- PostgreSQL --------------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cmd = config("postgresql:///db")
        .dbconsole(&DbConsoleOptions::default())
        .unwrap();
    called_with("L105", &cmd, "psql", &["db"]);
}

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql_full() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cmd = config("postgresql://user:q1w2e3@host:5432/db")
        .dbconsole(&DbConsoleOptions::default())
        .unwrap();
    called_with("L105", &cmd, "psql", &["db"]);
    check("L41", &cmd.env("PGUSER").unwrap_or_default());
    check("L42", &cmd.env("PGHOST").unwrap_or_default());
    check("L43", &cmd.env("PGPORT").unwrap_or_default());
    // `assert_not_equal "q1w2e3", ENV["PGPASSWORD"]`: the password is left out.
    check_held(
        "L44",
        &["refute_equal"],
        cmd.env("PGPASSWORD") != Some("q1w2e3"),
    );
}

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql_with_ssl() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cmd = config(
        "postgresql:///db?sslmode=verify-full&sslcert=client.crt&sslkey=client.key&sslrootcert=root.crt",
    )
    .dbconsole(&DbConsoleOptions::default())
    .unwrap();
    called_with("L105", &cmd, "psql", &["db"]);
    check("L54", &cmd.env("PGSSLMODE").unwrap_or_default());
    check("L55", &cmd.env("PGSSLCERT").unwrap_or_default());
    check("L56", &cmd.env("PGSSLKEY").unwrap_or_default());
    check("L57", &cmd.env("PGSSLROOTCERT").unwrap_or_default());
}

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql_include_password() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = DbConsoleOptions {
        include_password: true,
        ..DbConsoleOptions::default()
    };
    let cmd = config("postgresql://user:q1w2e3@/db")
        .dbconsole(&options)
        .unwrap();
    called_with("L105", &cmd, "psql", &["db"]);
    check("L67", &cmd.env("PGUSER").unwrap_or_default());
    check("L68", &cmd.env("PGPASSWORD").unwrap_or_default());
}

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql_include_variables() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut config = config("postgresql:///db");
    config.extra.push((
        "variables".to_owned(),
        serde_json::json!({
            "search_path": "my_schema, default, \\my_schema",
            "statement_timeout": 5000,
            "lock_timeout": ":default",
        }),
    ));
    let cmd = config.dbconsole(&DbConsoleOptions::default()).unwrap();
    called_with("L105", &cmd, "psql", &["db"]);
    check("L78", &cmd.env("PGOPTIONS").unwrap_or_default());
}

#[tokio::test]
async fn adapters__postgresql__dbconsole__test_postgresql_can_use_alternative_cli() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = DbConsoleOptions {
        cli: Some("pgcli".to_owned()),
        ..DbConsoleOptions::default()
    };
    let cmd = config("postgresql:///db").dbconsole(&options).unwrap();
    called_with("L105", &cmd, "pgcli", &["db"]);
}

// ---- SQLite ------------------------------------------------------------------------------------

/// `root`: four levels above the test file (`Pathname(__dir__).join("../../../..")`), a directory
/// the relative database paths of these rows are taken from.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("adapters")
}

fn under_root(relative: &str) -> String {
    root().join(relative).to_string_lossy().into_owned()
}

fn sqlite(url: &str, options: DbConsoleOptions) -> DbConsoleCommand {
    let options = DbConsoleOptions {
        root: Some(root()),
        ..options
    };
    config(url).dbconsole(&options).unwrap()
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cmd = sqlite("sqlite3:db.sqlite3", DbConsoleOptions::default());
    called_with("L77", &cmd, "sqlite3", &[&under_root("db.sqlite3")]);
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3_mode() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = DbConsoleOptions {
        mode: Some("html".to_owned()),
        ..DbConsoleOptions::default()
    };
    let cmd = sqlite("sqlite3:db.sqlite3", options);
    called_with(
        "L77",
        &cmd,
        "sqlite3",
        &["-html", &under_root("db.sqlite3")],
    );
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3_header() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = DbConsoleOptions {
        header: true,
        ..DbConsoleOptions::default()
    };
    let cmd = sqlite("sqlite3:db.sqlite3", options);
    called_with(
        "L77",
        &cmd,
        "sqlite3",
        &["-header", &under_root("db.sqlite3")],
    );
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3_db_absolute_path() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cmd = sqlite("sqlite3:/tmp/db.sqlite3", DbConsoleOptions::default());
    called_with("L77", &cmd, "sqlite3", &["/tmp/db.sqlite3"]);
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3_db_with_defined_rails_root() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `Rails.root` is the root the options carry.
    let cmd = sqlite("sqlite3:config/db.sqlite3", DbConsoleOptions::default());
    called_with("L77", &cmd, "sqlite3", &[&under_root("config/db.sqlite3")]);
}

#[tokio::test]
async fn adapters__sqlite3__dbconsole__test_sqlite3_can_use_alternative_cli() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = DbConsoleOptions {
        cli: Some("sqlitecli".to_owned()),
        ..DbConsoleOptions::default()
    };
    let cmd = sqlite("sqlite3:config/db.sqlite3", options);
    called_with(
        "L77",
        &cmd,
        "sqlitecli",
        &[&under_root("config/db.sqlite3")],
    );
}
