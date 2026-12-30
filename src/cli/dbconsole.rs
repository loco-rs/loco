//! `cargo loco dbconsole`: the database's own prompt, `psql` or `sqlite3`, on
//! the app's database. Rails' `rails dbconsole`.

use std::{ffi::OsString, process::Command};

use url::{form_urlencoded, Url};

use super::output::{CliError, ExitCode};

/// What the flags of the command say.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // One for each flag.
pub struct Options {
    /// Give `psql` the password of the config.
    pub include_password: bool,
    /// How `sqlite3` prints rows.
    pub mode: Option<Mode>,
    /// Let `sqlite3` print the names of the columns.
    pub header: bool,
    /// Nothing may be changed, which neither client can promise: it does not start.
    pub read_only: bool,
    /// Under `--json`: the client asks nothing.
    pub never_ask: bool,
}

/// The output modes of `sqlite3` that Rails takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    Html,
    List,
    Line,
    Column,
}

/// The program, its arguments and the variables it is started with.
#[derive(PartialEq, Eq)]
struct Client {
    program: &'static str,
    args: Vec<OsString>,
    envs: Vec<(&'static str, String)>,
}

/// Starts the client in this process's place; returns only when it cannot, or
/// where a program cannot replace another, with its exit status.
pub fn run(uri: &str, options: &Options) -> Result<i32, CliError> {
    launch(uri, options, start)
}

/// For `--json`: waits for the client, whose output goes where this process's
/// own does by now, to stderr.
pub fn run_and_wait(uri: &str, options: &Options) -> Result<(), CliError> {
    let status = launch(uri, options, |mut command| command.status())?;
    if status.success() {
        return Ok(());
    }
    // Killed by a signal: no code.
    let code = status.code().unwrap_or(1);
    Err(CliError::new(
        "database_client_failed",
        format!("the database client ended with status {code}"),
    )
    .hint(
        "what it printed is on stderr; with --json `psql` does not ask for the password, and \
         `--include-password` gives it the one of the config",
    ))
}

fn launch<T>(
    uri: &str,
    options: &Options,
    start: impl FnOnce(Command) -> std::io::Result<T>,
) -> Result<T, CliError> {
    let client = client(uri, options)?;
    let mut command = Command::new(client.program);
    command.args(&client.args).envs(client.envs);
    start(command).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            CliError::not_found(
                "database_client_not_found",
                format!("couldn't find the database client `{}`", client.program),
            )
            .hint("install it, or check your $PATH, and try again")
        } else {
            CliError::new(
                "database_client_failed",
                format!("`{}` did not start: {err}", client.program),
            )
        }
    })
}

#[cfg(unix)]
fn start(mut command: Command) -> std::io::Result<i32> {
    use std::os::unix::process::CommandExt;
    super::output::release_stdout();
    Err(command.exec())
}

#[cfg(not(unix))]
fn start(mut command: Command) -> std::io::Result<i32> {
    Ok(command.status()?.code().unwrap_or(1))
}

fn client(uri: &str, options: &Options) -> Result<Client, CliError> {
    let is_sqlite = uri.starts_with("sqlite:");
    if !is_sqlite && (options.mode.is_some() || options.header) {
        return Err(CliError::usage(
            "sqlite_only",
            "`--mode` and `--header` are for a SQLite database, and this one is PostgreSQL",
        ));
    }
    if options.read_only {
        // In `psql` whoever is at the prompt can take back any setting that makes it read-only,
        // and `\!` runs a shell. `sqlite3 -readonly -safe` still empties a file for `.trace FILE`,
        // the database's own too.
        let program = if is_sqlite { "sqlite3" } else { "psql" };
        return Err(CliError::new(
            "read_only",
            format!("this is production, and `{program}` cannot be kept from writing to it"),
        )
        .exit(ExitCode::NeedsConfirmation)
        .hint(
            "read with `cargo loco console` or `cargo loco eval 'sql(\"SELECT ..\")'`, or rerun with \
             --write",
        ));
    }
    if is_sqlite {
        sqlite(uri, options)
    } else {
        psql(uri, options)
    }
}

fn sqlite(uri: &str, options: &Options) -> Result<Client, CliError> {
    if uri.contains(":memory:") || uri.contains("mode=memory") {
        return Err(CliError::new(
            "database_in_memory",
            "the database is in memory: only the app that made it can see it",
        ));
    }
    let mut args: Vec<OsString> = Vec::new();
    if let Some(mode) = options.mode {
        args.push(
            match mode {
                Mode::Html => "-html",
                Mode::List => "-list",
                Mode::Line => "-line",
                Mode::Column => "-column",
            }
            .into(),
        );
    }
    if options.header {
        args.push("-header".into());
    }
    // A full path is never taken for an option.
    let file = decoded(&loco_orm::migrate::DbConfig::primary(uri).database());
    args.push(std::path::absolute(&file).map_or_else(|_| file.into(), Into::into));
    Ok(Client {
        program: "sqlite3",
        args,
        envs: Vec::new(),
    })
}

/// `psql` reads the address as Loco does, without what only Loco knows. The
/// password is never an argument, which other users of the machine can see.
fn psql(uri: &str, options: &Options) -> Result<Client, CliError> {
    // The error of `Url` does not quote the URI; ours must not either.
    let invalid = || {
        CliError::new(
            "config_error",
            "`database.uri` is not a URL that `psql` can use",
        )
    };
    let mut url = Url::parse(uri).map_err(|_| invalid())?;
    let mut password = url.password().map(decoded);
    url.set_password(None).map_err(|()| invalid())?;

    let mut query = form_urlencoded::Serializer::new(String::new());
    let mut startup: Vec<String> = Vec::new();
    let mut any = false;
    for (name, value) in url.query_pairs() {
        let name = match &*name {
            "ssl-mode" => "sslmode",
            "sslrootcert" | "ssl-root-cert" | "ssl-ca" => "sslrootcert",
            "ssl-cert" => "sslcert",
            "ssl-key" => "sslkey",
            "password" => {
                password = Some(value.into_owned());
                continue;
            }
            "options" => {
                startup.push(value.into_owned());
                continue;
            }
            name @ ("sslmode" | "sslcert" | "sslkey" | "host" | "hostaddr" | "port" | "dbname"
            | "user" | "application_name") => name,
            name => {
                if let Some(setting) = name
                    .strip_prefix("options[")
                    .and_then(|name| name.strip_suffix(']'))
                {
                    startup.push(format!("-c {setting}={value}"));
                }
                continue;
            }
        };
        query.append_pair(name, &value);
        any = true;
    }
    // `psql` takes a `+` in a value for itself, not for a space.
    let query = query.finish().replace('+', "%20");
    url.set_query(any.then_some(query.as_str()));

    let mut envs = Vec::new();
    if let Some(password) = password.filter(|_| options.include_password) {
        envs.push(("PGPASSWORD", password));
    }
    if !startup.is_empty() {
        // They replace the variable's, as they do for the app.
        envs.push(("PGOPTIONS", startup.join(" ")));
    }
    let mut args: Vec<OsString> = Vec::new();
    if options.never_ask {
        args.push("--no-password".into());
    }
    args.push(url.as_str().into());
    Ok(Client {
        program: "psql",
        args,
        envs,
    })
}

/// A percent-encoded part of a URL as it was meant.
fn decoded(part: &str) -> String {
    // In a form `&`, `+` and `=` would mean something.
    let part = part
        .replace('&', "%26")
        .replace('+', "%2B")
        .replace('=', "%3D");
    form_urlencoded::parse(part.as_bytes())
        .next()
        .map(|(text, _)| text.into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(uri: &str, options: &Options) -> (Vec<String>, Vec<(&'static str, String)>) {
        let client = client(uri, options).unwrap_or_else(|err| panic!("{uri}: {err}"));
        let args = client
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        (args, client.envs)
    }

    const URI: &str = "postgres://ann:p%40s+s&%C3%A9@db.example:6432/blog";

    #[test]
    fn the_password_is_in_no_argument() {
        let without = of(URI, &Options::default());
        assert_eq!(without.0, ["postgres://ann@db.example:6432/blog"]);
        assert_eq!(without.1, []);

        let include = Options {
            include_password: true,
            ..Options::default()
        };
        for uri in [
            URI,
            "postgres://ann@db.example:6432/blog?password=p%40s%2Bs%26%C3%A9",
        ] {
            let (args, envs) = of(uri, &include);
            assert_eq!(args, without.0);
            assert_eq!(envs, [("PGPASSWORD", "p@s+s&é".to_string())]);
        }
        let err = client("postgres://ann:hunter2@", &include).err().unwrap();
        assert!(!err.to_string().contains("hunter2"), "{err}");
    }

    /// `psql` refuses a parameter it does not know.
    #[test]
    fn only_parameters_psql_knows_are_passed_on() {
        let uri = "postgres://%2Frun%2Fpg/blog?ssl-mode=require&statement-cache-capacity=0\
                   &application_name=my%20app&options[search_path]=shop";
        let (args, envs) = of(uri, &Options::default());
        assert_eq!(
            args,
            ["postgres://%2Frun%2Fpg/blog?sslmode=require&application_name=my%20app"]
        );
        assert_eq!(envs, [("PGOPTIONS", "-c search_path=shop".to_string())]);

        let read_only = Options {
            read_only: true,
            ..Options::default()
        };
        let err = client(uri, &read_only).err().unwrap();
        assert_eq!(
            (&*err.code, err.exit),
            ("read_only", ExitCode::NeedsConfirmation)
        );
    }

    #[test]
    fn a_sqlite_file_is_opened_by_its_path() {
        let options = Options {
            mode: Some(Mode::Column),
            header: true,
            ..Options::default()
        };
        let (args, _) = of("sqlite://db/blog.sqlite?mode=rwc", &options);
        let file = std::env::current_dir().unwrap().join("db/blog.sqlite");
        assert_eq!(args, ["-column", "-header", file.to_str().unwrap()]);
        assert!(client("sqlite::memory:", &options).is_err());
        assert!(client(URI, &options).is_err());

        let read_only = Options {
            read_only: true,
            ..options
        };
        let err = client("sqlite://db/blog.sqlite?mode=rwc", &read_only)
            .err()
            .unwrap();
        assert_eq!(
            (&*err.code, err.exit),
            ("read_only", ExitCode::NeedsConfirmation)
        );
    }
}
