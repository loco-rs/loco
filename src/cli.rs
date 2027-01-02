//! command-line interface for running various tasks and commands
//! related to the application. It allows developers to interact with the
//! application via the command line.
//!
//! # Example
//!
//! ```rust,ignore (needs an app)
//! use myapp::app::App;
//! use loco_rs::cli;
//!
//! #[tokio::main]
//! async fn main() {
//!     cli::main::<App>().await
//! }
//! ```
#[cfg(loco_db)]
use {
    crate::boot::{run_db_of, RunDbCommand},
    crate::db,
};

#[cfg(debug_assertions)]
mod app_update;
mod credentials;
#[cfg(loco_db)]
mod dbconsole;
mod failure;
mod logs;
pub mod output;
pub mod schema;
mod skills;
mod spelling;
mod tree;
mod write_gate;

use futures_util::future::BoxFuture;
#[cfg(loco_db)]
pub(crate) use write_gate::record_start;
pub use write_gate::{require_write, Audit};
use write_gate::{Effect, Target};

#[cfg(all(feature = "console", loco_db))]
pub use crate::console::run_script;
pub use tree::format_templates_as_tree;
use tree::show_list_endpoints;
pub use tree::RoutesFormat;

use clap::{ArgAction, ArgGroup, CommandFactory, Parser, Subcommand, ValueHint};
#[cfg(any(debug_assertions, feature = "console"))]
use colored::Colorize;
use duct::cmd;
use output::{emit_error, CliError, ExitCode, OutputArgs, OutputFormat};
use std::fmt::Write;
use std::path::PathBuf;
use std::process::exit;

use crate::bgworker::{inspect::JobView, JobFilter, JobStatus, Queue};
use crate::config::Config;
#[cfg(debug_assertions)]
use crate::controller;
use crate::held::{self, Mode};
use crate::say::say;
use crate::{
    app::{
        object::{hooks_of, AnyApp},
        AppContext, Hooks,
    },
    boot::{
        self, create_app_of, create_context_of, list_middlewares_of, run_scheduler_of, run_task_of,
        start_of, ServeParams, StartMode,
    },
    doctor,
    environment::{resolve_from_env, Environment, DEFAULT_ENVIRONMENT},
    logger, task, Error,
};

fn environment_help() -> String {
    #[cfg(all(test, debug_assertions))]
    tests::BUILT.set(tests::BUILT.get() + 1);
    format!("Specify the environment [default: {DEFAULT_ENVIRONMENT}]")
}

#[derive(Parser)]
#[command(author, version, about = "The one-person framework for Rust", long_about = None)]
#[command(propagate_version = true)]
struct Playground {
    /// Specify the environment
    #[arg(short, long, global = true, help = environment_help())]
    environment: Option<String>,

    /// Run in production, or on a database of production.
    #[arg(long)]
    write: bool,
}

#[derive(Parser)]
#[command(author, version, about = "The one-person framework for Rust", long_about = None)]
#[command(propagate_version = true)]
#[command(disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[command(flatten)]
    output: OutputArgs,

    /// Specify the environment
    #[arg(short, long, global = true, help = environment_help())]
    environment: Option<String>,

    /// Allow a command that writes to run in production, or on a database of production.
    #[arg(long, global = true)]
    write: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Show the development log, or another log of JSON lines
    Logs {
        /// Read this file instead, or standard input for `-`: the log of an app
        /// in production, `docker logs app 2>&1 | cargo loco logs --file -`
        #[arg(long, value_name = "PATH")]
        file: Option<PathBuf>,
        /// Only entries from the last 90s, 5m, 2h or 1d
        #[arg(long, value_parser = logs::parse_since)]
        since: Option<chrono::Duration>,
        /// Only entries at least this severe
        #[arg(long, value_enum)]
        level: Option<logs::Level>,
        /// At most this many entries, the newest: 100 with `--json` and all of
        /// them as text when not given, 0 for all
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// Start an app
    #[command(group(ArgGroup::new("start_mode").args(&["worker", "server_and_worker", "all"])))]
    #[clap(visible_alias = "s", alias = "server")]
    Start {
        /// Start worker. Optionally provide tags to run specific jobs (e.g. --worker=tag1,tag2)
        #[arg(short, long, action, value_delimiter = ',', num_args = 0.., conflicts_with_all = &["server_and_worker", "all"])]
        worker: Option<Vec<String>>,
        /// Start the server and worker in the same process
        #[arg(short, long, action, conflicts_with_all = &["worker", "all"])]
        server_and_worker: bool,
        /// Start the server, worker, and scheduler in the same process
        #[arg(short, long, action, conflicts_with_all = &["worker", "server_and_worker"])]
        all: bool,
        /// Run the scheduler
        #[arg(long, action, conflicts_with = "all")]
        scheduler: bool,
        /// server bind address
        #[arg(short, long, action)]
        binding: Option<String>,
        /// server port address
        #[arg(short, long, action, value_parser = clap::value_parser!(i32).range(0..=65535))]
        port: Option<i32>,
        /// disable the banner display
        #[arg(short, long, action = ArgAction::SetTrue)]
        no_banner: bool,
    },
    #[cfg(loco_db)]
    /// Perform DB operations
    Db {
        /// Also log every SQL statement (by default only one line per migration
        /// is printed, unless the log level is `trace`)
        #[arg(short, long, global = true)]
        verbose: bool,
        #[command(subcommand)]
        command: DbCommands,
    },
    /// Manage the app's own files
    #[cfg(debug_assertions)]
    App {
        #[command(subcommand)]
        command: app_update::AppCommands,
    },
    /// Describe all application endpoints
    Routes {
        /// Only the routes of this controller (`-c posts` or `-c PostsController`)
        #[arg(short = 'c', long = "controller")]
        controller: Option<String>,
        /// Only the routes with this in their prefix, verb, path or action
        #[arg(short = 'g', long = "grep")]
        grep: Option<String>,
        /// A block per route: where it is drawn, its middleware, constraints
        #[arg(long)]
        expanded: bool,
        /// How to print them
        #[arg(long, value_enum, default_value_t = RoutesFormat::Table)]
        format: RoutesFormat,
    },
    /// Describe all application middlewares
    Middleware {
        // print out the middleware configurations.
        #[arg(short = 'c', long = "config", action)]
        show_config: bool,
    },
    /// Run a custom task
    #[clap(visible_alias = "t")]
    Task {
        /// Task name (identifier)
        name: Option<String>,
        /// Task args, passed through verbatim (e.g. <`my_task`> foo:bar
        /// file.txt --flag). `key:value` tokens are also readable with
        /// `Vars::cli_arg`.
        #[clap(trailing_var_arg = true, allow_hyphen_values = true)]
        params: Vec<String>,
    },
    /// Managing jobs queue.
    Jobs {
        #[command(subcommand)]
        command: JobsCommands,
    },
    /// Run the scheduler
    Scheduler {
        /// Run a specific job by its name.
        #[arg(short, long, action)]
        name: Option<String>,
        /// Run jobs that are associated with a specific tag.
        #[arg(short, long, action)]
        tag: Option<String>,
        /// Specify a path to a dedicated scheduler configuration file. by
        /// default load schedulers job setting from environment config.
        #[clap(value_parser)]
        #[arg(short = 'c', long = "config", action, value_hint = ValueHint::FilePath)]
        config_path: Option<PathBuf>,
        /// Show all configured jobs
        #[arg(short, long, action)]
        list: bool,
    },
    /// code generation creates a set of files and code templates based on a
    /// predefined set of rules.
    #[cfg(debug_assertions)]
    #[clap(visible_alias = "g")]
    Generate {
        /// What to generate
        #[command(subcommand)]
        component: ComponentArg,
    },
    /// Undo what `generate` wrote: delete its files and take its lines out of
    /// the files it wired them into.
    #[cfg(debug_assertions)]
    #[clap(visible_alias = "d")]
    #[command(after_help = format!("{}
  - Undo `cargo loco generate scaffold post title:string`:
      $ cargo loco destroy scaffold post

Every `generate` leaves a record in `.loco/generated/`; keep those in git. A file edited since
stops the command, and nothing is deleted, unless `--force` is given. Roll back a migration
(`cargo loco db rollback`) before destroying it.
", "Examples:".bold().underline()))]
    Destroy {
        /// The generator to undo, such as `model` or `scaffold`
        generator: String,
        /// The name it was given
        name: Option<String>,
        /// The fields it was given; they are not needed
        #[arg(hide = true)]
        fields: Vec<String>,
        /// Also delete files that were edited since
        #[arg(short, long)]
        force: bool,
    },
    /// Validate and diagnose configurations.
    Doctor {
        /// print out the current configurations.
        #[arg(short, long, action)]
        config: bool,
        /// Check that every file under `src/{controllers,jobs,tasks,mailers,
        /// initializers,models,migrations}` is declared with `mod`, and that
        /// every job, task, model and migration is registered.
        ///
        /// Run from the project root.
        #[arg(long, action, conflicts_with = "config")]
        wiring: bool,
    },
    /// Display the app version
    Version {},

    /// Encrypted credentials (`config/credentials/<env>.yml.enc`)
    Credentials {
        #[command(subcommand)]
        command: CredentialsCommands,
    },

    /// Describe every command, its arguments and what it prints (`--json`
    /// for the machine-readable form); `help <command>` shows one command's
    /// usage.
    Help {
        /// The command to show, e.g. `db migrate`.
        command: Vec<String>,
    },

    /// Inspect the configuration
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },

    /// Describe the app: models, columns, associations, scopes, routes, jobs
    /// and tasks
    Describe {},

    /// Write the generated files of the `loco` agent skill: `cli.md` from this
    /// command line, `app.md` from what `describe` prints
    Skills {
        /// Write nothing; fail when a file is missing or out of date
        #[arg(long)]
        check: bool,
    },

    /// Open a prompt over the app's models (Rhai: Rust-like, no compile step)
    #[cfg(all(feature = "console", loco_db))]
    #[clap(visible_alias = "c")]
    Console {
        /// Run in one transaction and roll it back on exit
        #[arg(short, long, conflicts_with_all = &["read_only", "write"])]
        sandbox: bool,
        /// Run in one read-only transaction. The default in production
        #[arg(long, conflicts_with = "write")]
        read_only: bool,
        /// Allow writes in production
        #[arg(long)]
        write: bool,
        /// Rows to print of an array or a query: 100 when not given (10 of a
        /// query printed as text), 0 for all
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// Evaluate one console expression and print its value
    #[cfg(all(feature = "console", loco_db))]
    #[command(after_help = format!("{}
  $ cargo loco eval 'Post::published().count()' --json
  {{\"ok\":true,\"value\":3,\"more\":0,\"sql\":[\"SELECT COUNT(*) ...\"],\"ms\":1.2}}", "Examples:".bold().underline()))]
    Eval {
        /// The expression
        expression: String,
        /// Allow writes. Without it the database refuses them
        #[arg(long)]
        write: bool,
        /// Rows to print of an array or a query: 100 when not given (10 of a
        /// query printed as text), 0 for all
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// Open the database's own prompt, `psql` or `sqlite3`, on the app's
    /// database. In production it opens only with `--write`
    #[cfg(loco_db)]
    Dbconsole {
        /// Give `psql` the password of the config, instead of letting it ask
        #[arg(short = 'p', long)]
        include_password: bool,
        /// How `sqlite3` prints rows
        #[arg(long, value_enum)]
        mode: Option<dbconsole::Mode>,
        /// Let `sqlite3` print the names of the columns
        #[arg(long)]
        header: bool,
        /// Allow writes in production
        #[arg(long)]
        write: bool,
    },
    /// Run the app's tests: `cargo test` with the arguments given
    #[cfg(debug_assertions)]
    #[command(after_help = format!("{}
  $ cargo loco test
  $ cargo loco test requests::posts
  $ cargo loco test -- --nocapture", "Examples:".bold().underline()))]
    Test {
        /// Passed to `cargo test` as they are
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Compile a Rust file against the app and run it, with `ctx` and `db` in
    /// scope
    #[cfg(all(feature = "console", loco_db))]
    #[command(after_help = format!("{}
  $ cargo loco runner scripts/backfill.rs --since 2024-01-01
  $ cargo loco runner 'println!(\"{{}}\", ctx.environment)'
  $ cargo loco runner - < scripts/backfill.rs", "Examples:".bold().underline()))]
    Runner {
        /// A Rust file, `-` for standard input, or the code itself
        source: String,
        /// Passed to the script as `args`
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Watch and restart the app
    #[clap(visible_alias = "w")]
    Watch {
        /// start worker
        #[arg(short, long, action, value_delimiter = ',', num_args = 0..)]
        worker: Option<Vec<String>>,
        /// start same-process server and worker
        #[arg(short, long, action)]
        server_and_worker: bool,
        /// Run the scheduler
        #[arg(long, action)]
        scheduler: bool,
    },
}

#[derive(Subcommand)]
enum CredentialsCommands {
    /// Edit the environment's credentials in `$VISUAL` / `$EDITOR`, creating
    /// the file and its key the first time. Needs a terminal unless
    /// `--from-file` is given.
    Edit {
        /// Replace the credentials with this YAML file (`-` for stdin)
        /// instead of opening an editor.
        #[arg(long, value_hint = ValueHint::FilePath)]
        from_file: Option<PathBuf>,
    },
    /// Print the decrypted credentials.
    Show,
    /// Print one decrypted credential.
    Fetch {
        /// Its name, with a dot between the levels (`smtp.password`)
        name: String,
    },
}

#[derive(Subcommand)]
enum ConfigCommands {
    /// Print the merged configuration for the environment, secrets shown as
    /// `[secret]`.
    Show,
}

#[cfg(debug_assertions)]
#[derive(Subcommand)]
enum ComponentArg {
    #[cfg(loco_db)]
    /// Generates a new model file for defining the data structure of your
    /// application, and test file logic.
    #[command(after_help = format!(
    "{}  
  - Generate empty model:
      $ cargo loco generate model post

  - Generate model with fields:
      $ cargo loco generate model post title:string! content:text

  - Generate model with references:
      $ cargo loco generate model movie long_title:string director:references award:references:prize_id
      # 'director:references' references the 'directors' table with 'director_id' on 'movies'
      # 'award:references:prize_id' references the 'awards' table with 'prize_id' on 'movies'

  - Generate model without timestamps:
      $ cargo loco generate model post title:string content:text --without-tz
",
    "Examples:".bold().underline()
))]
    Model {
        /// Name of the thing to generate
        name: String,

        /// Generate model without timestamps (`created_at`, `updated_at` columns)
        #[arg(long, action)]
        without_tz: bool,

        /// Model fields, eg. title:string hits:int
        #[clap(value_parser = parse_field)]
        fields: Vec<(String, String)>,
    },
    #[cfg(loco_db)]
    /// Generates a new migration file
    #[command(after_help = format!("{}
  - Create a new table:
      $ cargo loco generate migration CreatePosts title:string
      # Creates a migration to add a 'posts' table with a 'title' column of type string.

  - Add columns to an existing table:
      $ cargo loco generate migration AddNameAndAgeToUsers name:string age:int
      # Adds 'name' (string) and 'age' (integer) columns to the 'users' table.

  - Remove columns from a table:
      $ cargo loco generate migration RemoveNameAndAgeFromUsers name:string age:int
      # Removes 'name' and 'age' columns from the 'users' table.

  - Add a foreign key reference:
      $ cargo loco generate migration AddUserRefToPosts user:references
      # Adds a reference to the 'users' table in the 'posts' table.

  - Create a join table:
      $ cargo loco generate migration CreateJoinTablePostTag post tag position:int
      # Creates a join table 'posts_tags' with an additional 'position' column.

  - Create an empty migration:
      $ cargo loco generate migration FixUsersTable
      # Creates a blank migration file for custom edits to the 'users' table.

  - Create migration without timestamps:
      $ cargo loco generate migration CreatePosts title:string --without-tz
      # Creates a migration without timestamp columns

  - Create join table without timestamps:
      $ cargo loco generate migration CreateJoinTablePostTag post tag --without-tz
      # Creates a join table without timestamp columns

After running the migration, follow these steps to complete the process:
  - Apply the migration:
    $ cargo loco db migrate
", "Examples:".bold().underline()))]
    Migration {
        /// Name of the migration to generate
        name: String,

        /// Generate migration without timestamps (`created_at`, `updated_at` columns)
        #[arg(long, action)]
        without_tz: bool,

        /// Table fields, eg. title:string hits:int
        #[clap(value_parser = parse_field)]
        fields: Vec<(String, String)>,
    },
    #[cfg(loco_db)]
    /// Generates a CRUD scaffold, model and controller
    #[command(after_help = format!("{}
 $ cargo loco generate model post title:string! user:references

 $ cargo loco generate scaffold post title:string! user:references --without-tz

 $ cargo loco generate scaffold post title:string! --no-auth", "Examples:".bold().underline()))]
    Scaffold {
        /// Name of the thing to generate
        name: String,

        /// Generate scaffold without timestamps (`created_at`, `updated_at` columns)
        #[arg(long, action)]
        without_tz: bool,

        /// Let anyone reach the routes. By default they need a signed-in user,
        /// which takes an app with authentication.
        #[arg(long, action)]
        no_auth: bool,

        /// Model fields, eg. title:string hits:int
        #[clap(value_parser = parse_field)]
        fields: Vec<(String, String)>,
    },
    /// Generate a new controller with the given controller name, and test file.
    #[command(after_help = format!(
    "{}
  - Generate an empty controller:
      $ cargo loco generate controller posts

  - Generate a controller with actions. An app with pages gets one for each:
      $ cargo loco generate controller pages about contact

  - Generate `src/controllers/admin/posts.rs`, at `/admin/posts`:
      $ cargo loco generate controller admin/posts index

  - Generate a controller anyone can reach, in an app with authentication:
      $ cargo loco generate controller posts --no-auth
",
    "Examples:".bold().underline()
))]
    Controller {
        /// Name of the thing to generate
        name: String,

        /// Let anyone reach the routes. In an app with authentication every
        /// route needs a signed-in user by default; an app without it has only
        /// public routes.
        #[arg(long, action)]
        no_auth: bool,

        /// Actions
        actions: Vec<String>,
    },
    /// Generate a Task based on the given name
    #[command(after_help = format!("{}
  - Generate the task `posts:publish`, either way:
      $ cargo loco generate task posts publish
      $ cargo loco generate task posts:publish
", "Examples:".bold().underline()))]
    Task {
        /// Name of the thing to generate
        name: String,

        /// The tasks in the namespace of that name, eg. publish
        actions: Vec<String>,
    },
    /// Generate a scheduler jobs configuration template
    Scheduler {},
    #[cfg(loco_db)]
    /// Set up file attachments: the migration for their two tables and the
    /// route that serves them
    Attachments {},
    /// Generate a background job, queued with `perform_later`
    Job {
        /// Name of the thing to generate
        name: String,
    },
    /// Generate a mailer, with a method, two templates and a test for each mail
    #[command(after_help = format!("{}
  - Generate `src/mailers/user_mailer.rs` with the mail `welcome`:
      $ cargo loco generate mailer user welcome
", "Examples:".bold().underline()))]
    Mailer {
        /// Name of the thing to generate
        name: String,

        /// The mails it sends, eg. welcome
        actions: Vec<String>,
    },
    /// Generate a notifier: one notification delivered in the background to
    /// Slack, webhooks and email
    Notifier {
        /// Name of the thing to generate
        name: String,
    },
    /// Generate data loader
    Data {
        /// Name of the thing to generate
        name: String,
    },
    /// Generate sign-in with an email address and a password: the `User` and
    /// `Session` models, their migration, controllers and mailer
    #[cfg(loco_db)]
    Authentication {},
    /// Generate OAuth sign-in for a provider (github, google, or a generic
    /// OAuth2/OIDC provider): a controller, its config and the `oauth`
    /// feature.
    Oauth {
        /// Provider name, e.g. `github`, `google` or `okta`
        provider: String,
    },
    /// Generate a deployment infrastructure
    Deployment {
        /// The type of deployment to generate
        #[clap(value_enum)]
        kind: DeploymentKind,
    },

    /// Override templates and allows you to take control of them. You can
    /// always go back when deleting the local template.
    #[command(after_help = format!("{}
  - Override a Specific File:
      * cargo loco generate override scaffold/api/controller.t
      * cargo loco generate override migration/add_columns.t

  - Override All Files in a Folder:
      * cargo loco generate override scaffold/api
      * cargo loco generate override task

  - Override All templates:
      * cargo loco generate override .
", "Examples:".bold().underline()))]
    Override {
        /// The path to a specific template or directory to copy.
        template_path: Option<String>,

        /// Show available templates to copy under the specified directory
        /// without actually coping them.
        #[arg(long, action)]
        info: bool,
    },
}

#[cfg(debug_assertions)]
impl ComponentArg {
    /// Only a deployment asks for `config`.
    fn into_gen_component(self, config: Option<&Config>) -> crate::Result<loco_gen::Component> {
        match self {
            #[cfg(loco_db)]
            Self::Model {
                name,
                without_tz,
                fields,
            } => Ok(loco_gen::Component::Model {
                name,
                with_tz: !without_tz,
                fields,
            }),
            #[cfg(loco_db)]
            Self::Migration {
                name,
                without_tz,
                fields,
            } => Ok(loco_gen::Component::Migration {
                name,
                with_tz: !without_tz,
                fields,
            }),
            #[cfg(loco_db)]
            Self::Scaffold {
                name,
                without_tz,
                no_auth,
                fields,
            } => {
                Ok(loco_gen::Component::Scaffold {
                    name,
                    with_tz: !without_tz,
                    fields,
                    // Adaptive: emit the React-SPA frontend only when this is a
                    // clientside app (its once-per-app `frontend/src/routes.tsx`
                    // exists). Headless/serverside apps get the typed backend only.
                    frontend: std::path::Path::new("frontend/src/routes.tsx").exists(),
                    auth: !no_auth,
                })
            }
            Self::Controller {
                name,
                no_auth,
                actions,
            } => Ok(loco_gen::Component::Controller {
                name,
                actions,
                auth: !no_auth,
            }),
            Self::Task { name, .. } => Ok(loco_gen::Component::Task { name }),
            Self::Scheduler {} => Ok(loco_gen::Component::Scheduler {}),
            #[cfg(loco_db)]
            Self::Attachments {} => Ok(loco_gen::Component::Attachments {}),
            Self::Job { name } => Ok(loco_gen::Component::Job { name }),
            Self::Mailer { name, actions } => Ok(loco_gen::Component::Mailer { name, actions }),
            Self::Notifier { name } => Ok(loco_gen::Component::Notifier { name }),
            Self::Data { name } => Ok(loco_gen::Component::Data { name }),
            #[cfg(loco_db)]
            Self::Authentication {} => Ok(loco_gen::Component::Authentication {}),
            Self::Oauth { provider } => Ok(loco_gen::Component::OAuth { provider }),
            Self::Deployment { kind } => {
                let config =
                    config.ok_or_else(|| Error::string("a deployment needs the config"))?;
                Ok(kind.to_generator_component(config))
            }
            Self::Override {
                template_path: _,
                info: _,
            } => Err(crate::Error::string(
                "Error: Override could not be generated.",
            )),
        }
    }
}

#[cfg(loco_db)]
#[derive(Subcommand)]
enum DbCommands {
    /// Create the database, unless it is there
    Create,
    /// Create the database if it is missing, then load the schema (or migrate) and
    /// seed an empty database, or migrate one that has recorded migrations. Drops nothing
    Prepare,
    /// Drop the database, and the queue's when it has one of its own
    Drop,
    /// Apply the pending migrations, or go to the version you give with `--to`
    Migrate {
        /// Migrate up or down to this version; `0` rolls everything back
        #[arg(long, value_name = "VERSION", value_parser = migration_version, conflicts_with_all = ["up", "down"])]
        to: Option<i64>,
        /// Apply this one migration
        #[arg(long, value_name = "VERSION", value_parser = migration_version, conflicts_with = "down")]
        up: Option<i64>,
        /// Roll back this one migration
        #[arg(long, value_name = "VERSION", value_parser = migration_version)]
        down: Option<i64>,
    },
    /// Apply the next pending migration, or add a number to apply several
    Forward {
        /// The number of migrations to apply
        #[arg(default_value_t = 1)]
        steps: u32,
    },
    /// Roll back the last migration, or add a number to roll back several
    /// (i.e. `rollback 2`)
    Rollback {
        /// The number of migrations to rollback [default: 1]
        steps: Option<u32>,
    },
    /// Roll back the last migrations and apply them again
    Redo {
        /// The number of migrations to redo
        #[arg(default_value_t = 1)]
        steps: u32,
    },
    /// Drop everything in the database, reapply all migrations and seed the database
    Reset {
        /// Leave the database without seeds
        #[arg(long)]
        no_seed: bool,
    },
    /// Migration status
    Status,
    /// Print the version of the last applied migration
    Version,
    /// End with status 1 when a migration is not applied, and name it
    AbortIfPendingMigrations,
    /// Truncate data in tables (without dropping)
    Truncate,
    /// Seed your database with initial data, or dump it with `Hooks::dump`.
    Seed {
        /// Clears all data in the database before seeding.
        #[arg(short, long)]
        reset: bool,
        /// Dumps the database through `Hooks::dump`.
        #[arg(short, long, conflicts_with = "reset")]
        dump: bool,
        /// The folder of seed files
        #[arg(long, default_value = "db/seeds")]
        from: PathBuf,
    },
    /// Dump the database schema to `db/schema.rs` (the default), or load it
    Schema {
        #[command(subcommand)]
        command: Option<SchemaCommands>,
    },
    /// Load the test fixtures into the database
    Fixtures {
        #[command(subcommand)]
        command: FixturesCommands,
    },
    /// Carry over the migration records of a database Loco 1.x migrated
    Migrations {
        #[command(subcommand)]
        command: MigrationsCommands,
    },
}

#[cfg(loco_db)]
#[derive(Subcommand, Debug, Clone)]
enum SchemaCommands {
    /// Write the database schema to `db/schema.rs`
    Dump,
    /// Empty the database and build it from `Hooks::schema`, recording the
    /// migrations the schema holds as applied
    Load,
}

#[cfg(loco_db)]
#[derive(Subcommand, Debug, Clone)]
enum FixturesCommands {
    /// Replace the rows of every table that has a fixture file
    Load {
        /// The fixture folder
        #[arg(long, default_value = "tests/fixtures")]
        from: PathBuf,
    },
}

#[cfg(loco_db)]
#[derive(Subcommand, Debug, Clone)]
enum MigrationsCommands {
    /// Record in `schema_migrations` the migrations `seaql_migrations` lists as
    /// applied, once every one of them is in the app
    Import {
        /// Print what would be recorded and change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Clear a migration that stopped half way, dropping an invalid index it left. Without
    /// a flag, only when nothing it did is in the database. When none stopped, `--applied`
    /// records the new name of a migration that was renamed after it ran
    Repair {
        /// Record it as applied: you did the rest of it by hand
        #[arg(long, conflicts_with = "reverted")]
        applied: bool,
        /// Record it as not applied: you undid what it did
        #[arg(long)]
        reverted: bool,
    },
}

/// A migration's version, as Rails takes it: `2024_01_02_030405` too.
#[cfg(loco_db)]
fn migration_version(typed: &str) -> Result<i64, String> {
    typed
        .replace('_', "")
        .parse()
        .ok()
        .filter(|version| *version >= 0)
        .ok_or_else(|| "a version is the number a migration's name starts with".to_string())
}

#[cfg(loco_db)]
impl From<DbCommands> for RunDbCommand {
    fn from(value: DbCommands) -> Self {
        match value {
            DbCommands::Migrate { to, up, down } => match (to, up, down) {
                (Some(version), ..) => Self::MigrateTo(version),
                (_, Some(version), _) => Self::MigrateUp(version),
                (.., Some(version)) => Self::MigrateDown(version),
                _ => Self::Migrate,
            },
            DbCommands::Forward { steps } => Self::Forward(steps),
            DbCommands::Version => Self::Version,
            DbCommands::AbortIfPendingMigrations => Self::AbortIfPendingMigrations,
            DbCommands::Rollback { steps } => Self::Down(steps),
            DbCommands::Redo { steps } => Self::Redo(steps),
            DbCommands::Reset { no_seed: true } => Self::MigrateReset,
            DbCommands::Reset { no_seed: false } => Self::Reset,
            DbCommands::Status => Self::Status,
            DbCommands::Truncate => Self::Truncate,
            DbCommands::Seed { reset, from, dump } => Self::Seed { reset, from, dump },
            DbCommands::Prepare => Self::Prepare,
            DbCommands::Create => {
                unreachable!("Create db should't handled in the global db commands")
            }
            DbCommands::Drop => unreachable!("drop runs before the app connects"),
            DbCommands::Schema { command } => match command {
                None | Some(SchemaCommands::Dump) => Self::Schema,
                Some(SchemaCommands::Load) => Self::SchemaLoad,
            },
            DbCommands::Fixtures {
                command: FixturesCommands::Load { from },
            } => Self::FixturesLoad(from),
            DbCommands::Migrations {
                command: MigrationsCommands::Import { dry_run },
            } => Self::MigrationsImport { dry_run },
            #[cfg(loco_db)]
            DbCommands::Migrations {
                command: MigrationsCommands::Repair { applied, reverted },
            } => Self::MigrationsRepair(match (applied, reverted) {
                (true, _) => Some(loco_orm::migrate::Mark::Applied),
                (_, true) => Some(loco_orm::migrate::Mark::Reverted),
                _ => None,
            }),
        }
    }
}

impl Commands {
    /// What the command does. No arm stands for "any other command", so a new
    /// one does not compile until it is listed here.
    #[allow(clippy::match_same_arms)]
    fn effect(&self) -> Effect {
        let changes = |name: &str| Effect::Changes(name.to_string());
        match self {
            Self::Logs { .. }
            | Self::Routes { .. }
            | Self::Middleware { .. }
            | Self::Doctor { .. }
            | Self::Version {}
            | Self::Help { .. }
            | Self::Describe {} => Effect::Reads,
            Self::Config { command } => match command {
                ConfigCommands::Show => Effect::Reads,
            },
            Self::Start { .. } | Self::Watch { .. } => Effect::RunsApp,
            // Against the test database.
            #[cfg(debug_assertions)]
            Self::Test { .. } => Effect::RunsApp,
            Self::Scheduler { list: true, .. } => Effect::Reads,
            // Runs the commands of any file, not only the deployed schedule.
            Self::Scheduler {
                config_path: Some(_),
                ..
            } => changes("scheduler --config"),
            Self::Scheduler { .. } => Effect::RunsApp,
            Self::Task { name: None, .. } => Effect::Reads,
            Self::Task {
                name: Some(name), ..
            } => Effect::Changes(format!("task {name}")),
            Self::Skills { check: true } => Effect::Reads,
            Self::Skills { check: false } => Effect::WritesFiles,
            #[cfg(debug_assertions)]
            Self::App {
                command: app_update::AppCommands::Update { .. },
            } => Effect::WritesFiles,
            #[cfg(debug_assertions)]
            Self::Generate { .. } | Self::Destroy { .. } => Effect::WritesFiles,
            Self::Credentials { command } => match command {
                CredentialsCommands::Edit { .. } => changes("credentials edit"),
                CredentialsCommands::Show | CredentialsCommands::Fetch { .. } => Effect::Reads,
            },
            // Read-only, or rolled back, unless `--write` is given.
            #[cfg(all(feature = "console", loco_db))]
            Self::Console { write: true, .. } => changes("console"),
            #[cfg(all(feature = "console", loco_db))]
            Self::Eval { write: true, .. } => changes("eval"),
            #[cfg(all(feature = "console", loco_db))]
            Self::Console { .. } | Self::Eval { .. } => Effect::Reads,
            // Refused in production, unless `--write` is given.
            #[cfg(loco_db)]
            Self::Dbconsole { write: true, .. } => changes("dbconsole"),
            #[cfg(loco_db)]
            Self::Dbconsole { .. } => Effect::Reads,
            // Runs any code against the app.
            #[cfg(all(feature = "console", loco_db))]
            Self::Runner { .. } => changes("runner"),
            #[cfg(loco_db)]
            Self::Db { command, .. } => match command {
                DbCommands::Create => changes("db create"),
                DbCommands::Prepare => changes("db prepare"),
                DbCommands::Drop => changes("db drop"),
                DbCommands::Migrate { .. } => changes("db migrate"),
                DbCommands::Forward { .. } => changes("db forward"),
                DbCommands::Rollback { .. } => changes("db rollback"),
                DbCommands::Redo { .. } => changes("db redo"),
                DbCommands::Reset { .. } => changes("db reset"),
                DbCommands::Truncate => changes("db truncate"),
                DbCommands::Seed {
                    reset: false,
                    dump: true,
                    ..
                } => Effect::WritesFiles,
                DbCommands::Seed { .. } => changes("db seed"),
                DbCommands::Status | DbCommands::Version | DbCommands::AbortIfPendingMigrations => {
                    Effect::Reads
                }
                DbCommands::Schema { command } => match command {
                    None | Some(SchemaCommands::Dump) => Effect::WritesFiles,
                    Some(SchemaCommands::Load) => changes("db schema load"),
                },
                DbCommands::Fixtures {
                    command: FixturesCommands::Load { .. },
                } => changes("db fixtures load"),
                DbCommands::Migrations {
                    command: MigrationsCommands::Import { dry_run },
                } => {
                    if *dry_run {
                        Effect::Reads
                    } else {
                        changes("db migrations import")
                    }
                }
                DbCommands::Migrations {
                    command: MigrationsCommands::Repair { .. },
                } => changes("db migrations repair"),
            },
            Self::Jobs { command } => match command {
                JobsCommands::List { .. } | JobsCommands::Show { .. } => Effect::Reads,
                JobsCommands::Dump { .. } => Effect::WritesFiles,
                JobsCommands::Cancel { .. } => changes("jobs cancel"),
                JobsCommands::Tidy {} => changes("jobs tidy"),
                JobsCommands::Purge { .. } => changes("jobs purge"),
                JobsCommands::Import { .. } => changes("jobs import"),
                JobsCommands::Retry { .. } => changes("jobs retry"),
                JobsCommands::Requeue { .. } => changes("jobs requeue"),
            },
        }
    }
}

/// Stop a production write that lacks `--write` or an actor, before anything
/// else happens. `typed` is what followed the program's name.
fn gate(
    cli: &mut Cli,
    environment: &Environment,
    typed: Vec<String>,
) -> Result<Option<Audit>, CliError> {
    gate_on(cli, environment, Target::of(environment).as_ref(), typed)
}

/// [`gate`] for a command that counts as one in production when there is a `target`.
fn gate_on(
    cli: &mut Cli,
    environment: &Environment,
    target: Option<&Target>,
    typed: Vec<String>,
) -> Result<Option<Audit>, CliError> {
    let mut write = cli.write;
    let passed = match &mut cli.command {
        Commands::Task { params, .. } => Some(params),
        #[cfg(all(feature = "console", loco_db))]
        Commands::Runner { args, .. } => Some(args),
        _ => None,
    };
    if let Some(passed) = passed {
        if let Some(flag) = misplaced_environment(passed) {
            return Err(CliError::usage(
                "misplaced_environment",
                format!(
                    "`{flag}` after the arguments goes to the task or script, and this would run in \
                     `{environment}`"
                ),
            )
            .hint(format!(
                "write it before the command: `cargo loco {flag} {}`",
                if matches!(cli.command, Commands::Task { .. }) {
                    "task .."
                } else {
                    "runner .."
                }
            )));
        }
        // A task's or a script's arguments are passed through, so `--write`
        // after its name arrives among them.
        if target.is_some() {
            let count = passed.len();
            passed.retain(|param| param != "--write");
            write |= passed.len() != count;
        }
    }
    // `console`, `eval` and `dbconsole` declare a `--write` of their own.
    #[cfg(all(feature = "console", loco_db))]
    if matches!(
        cli.command,
        Commands::Console { write: true, .. } | Commands::Eval { write: true, .. }
    ) {
        write = true;
    }
    #[cfg(loco_db)]
    if matches!(cli.command, Commands::Dbconsole { write: true, .. }) {
        write = true;
    }
    match (cli.command.effect(), target) {
        (Effect::Changes(name), Some(target)) => write_gate::check_on(
            target,
            &name,
            typed,
            write,
            crate::env_vars::var(crate::env_vars::ACTOR),
        )
        .map(Some),
        // It starts the app, which may then write.
        (_, Some(target)) if write && boots_to_read(&cli.command) => write_gate::check_on(
            target,
            &format!("{} --write", asked_command().join(" ")),
            typed,
            write,
            crate::env_vars::var(crate::env_vars::ACTOR),
        )
        .map(Some),
        _ => Ok(None),
    }
}

/// Whether `command` starts the app and changes nothing of it. In production the app is then
/// held to that too, unless `--write` lets it write while it starts.
fn boots_to_read(command: &Commands) -> bool {
    #[cfg(loco_db)]
    if matches!(command, Commands::Dbconsole { .. }) {
        return false;
    }
    // These have a session of their own.
    #[cfg(all(feature = "console", loco_db))]
    if matches!(command, Commands::Console { .. } | Commands::Eval { .. }) {
        return false;
    }
    #[cfg(debug_assertions)]
    if matches!(command, Commands::App { .. }) {
        return false;
    }
    let without_the_app = matches!(
        command,
        Commands::Logs { .. }
            | Commands::Help { .. }
            | Commands::Config { .. }
            | Commands::Credentials { .. }
    );
    matches!(command.effect(), Effect::Reads | Effect::WritesFiles)
        && !without_the_app
        && !reads_only_the_app(command)
}

/// The database of production that the command would change in an environment of another name.
/// Asked once, before anything runs, and not for a command that only reads.
#[cfg(loco_db)]
async fn production_target(
    cli: &Cli,
    environment: &Environment,
    config: &Config,
) -> Result<Option<Target>, CliError> {
    let writes = match &cli.command {
        #[cfg(feature = "console")]
        Commands::Console { read_only, .. } => !read_only,
        // It would open for writes.
        Commands::Dbconsole { .. } => true,
        command => matches!(command.effect(), Effect::Changes(_)),
    };
    if !writes || *environment == Environment::Production {
        return Ok(None);
    }
    database_target(cli.environment.is_some(), environment, config).await
}

/// The database of production in an `environment` of another name, which was `given` on the
/// command line.
#[cfg(loco_db)]
async fn database_target(
    given: bool,
    environment: &Environment,
    config: &Config,
) -> Result<Option<Target>, CliError> {
    // `-e` is all that says otherwise.
    let named = given && Environment::from(resolve_from_env()) == Environment::Production;
    let found = db::production_database(config, named).await?;
    Ok(found.map(|database| Target::Database(database, environment.clone())))
}

/// The `--environment` meant for Loco among the arguments of a task or script.
/// `-e` may be the task's own, so it counts only before an environment's name.
fn misplaced_environment(passed: &[String]) -> Option<String> {
    passed.iter().enumerate().find_map(|(i, arg)| {
        let value = passed.get(i + 1).map_or("", String::as_str);
        let names_one = ["production", "development", "test"].contains(&value);
        if arg.starts_with("--environment=") {
            Some(arg.clone())
        } else if arg == "--environment" || (arg == "-e" && names_one) {
            Some(format!("{arg} {value}").trim_end().to_string())
        } else {
            None
        }
    })
}

/// The words after the program's name.
fn typed() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// Record an allowed production write, with the code it runs, once the config
/// says which parameters to filter, and the app which columns it encrypts.
/// Nothing of the command has run yet.
fn record(
    audit: Option<&Audit>,
    hooks: AnyApp,
    config: &Config,
    code: Option<&str>,
) -> Result<(), CliError> {
    let Some(audit) = audit else { return Ok(()) };
    logger::filter::install(config.logger.filter_parameters.as_deref());
    #[cfg(loco_db)]
    logger::filter::add_encrypted_columns(hooks);
    #[cfg(not(loco_db))]
    let _ = hooks;
    audit.record(code)?;
    audit.announce();
    Ok(())
}

/// `cargo loco logs`, which reads a file and needs no app.
fn show_logs(command: &Commands, environment: &Environment, output: output::OutputArgs) {
    if let Commands::Logs {
        file,
        since,
        level,
        limit,
    } = command
    {
        let filter = logs::Filter {
            since: *since,
            level: *level,
            limit: *limit,
        };
        let code = logs::run(environment, file.as_deref(), &filter, output.format());
        exit(i32::from(code.code()));
    }
}

#[derive(clap::ValueEnum, Clone)]
pub enum DeploymentKind {
    Docker,
    Nginx,
    Lambda,
}

impl DeploymentKind {
    #[cfg(debug_assertions)]
    fn to_generator_component(&self, config: &Config) -> loco_gen::Component {
        let kind = match self {
            Self::Docker => {
                let is_client_side_rendering =
                    PathBuf::from("frontend").join("package.json").exists();

                loco_gen::DeploymentKind::Docker {
                    copy_paths: Self::runtime_asset_paths(config),
                    is_client_side_rendering,
                }
            }
            Self::Nginx => loco_gen::DeploymentKind::Nginx {
                host: config.server.host.clone(),
                port: config.server.port,
            },
            Self::Lambda => loco_gen::DeploymentKind::Lambda {
                db: cfg!(loco_db),
                include_paths: Self::runtime_asset_paths(config),
            },
        };
        loco_gen::Component::Deployment { kind }
    }

    /// Directories the app reads from disk at runtime (static assets / static
    /// file serving), so a deployment can carry them alongside the binary.
    /// Shared by the Docker generator (copies them into the image) and the
    /// Lambda generator (bundles them into the zip via cargo-lambda `include`).
    /// `config/` is not listed here — every deployment needs it, so the
    /// templates add it unconditionally.
    #[cfg(debug_assertions)]
    fn runtime_asset_paths(config: &Config) -> Vec<PathBuf> {
        let mut paths = vec![];
        // Every kind of app may have mail templates in it.
        let asset_folder = PathBuf::from(controller::views::engines::DEFAULT_ASSET_FOLDER);
        if asset_folder.exists() {
            paths.push(asset_folder.clone());
        }
        if let Some(static_assets) = &config.server.middlewares.static_assets {
            if loco_gen::is_inertia(std::path::Path::new(".")) {
                // `index.html`, beside the assets, is the HTML around every page.
                paths.push(PathBuf::from("frontend/dist"));
            }
            if !paths
                .iter()
                .any(|p| static_assets.folder.path.starts_with(p))
            {
                paths.push(static_assets.folder.path.clone());
            }
            if !static_assets.fallback.starts_with(asset_folder) {
                paths.push(PathBuf::from(&static_assets.fallback));
            }
        }
        if let Some(spa) = &config.server.middlewares.spa
            && !paths.iter().any(|p| spa.path.starts_with(p))
        {
            paths.push(spa.path.clone());
        }
        paths
    }
}

/// A thousand years: a time further back is not one a database keeps.
const MOST_DAYS: i64 = 365_000;

/// What `jobs purge` deletes without `--status`: finished jobs only. Queued
/// and processing jobs are deleted only when named explicitly.
fn default_purge_statuses() -> Vec<JobStatus> {
    vec![
        JobStatus::Failed,
        JobStatus::Cancelled,
        JobStatus::Completed,
    ]
}

#[derive(Subcommand)]
enum JobsCommands {
    /// Lists jobs, newest first.
    List {
        /// Only jobs on this queue
        #[arg(long)]
        queue: Option<String>,
        /// Only jobs in these statuses, comma separated
        #[arg(long, use_value_delimiter = true)]
        status: Option<Vec<JobStatus>>,
        /// At most this many jobs, 0 for all
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Shows one job: its arguments, attempts and last error.
    Show {
        /// The job's id
        id: String,
    },
    /// Cancels jobs with the specified names, setting their status to
    /// `cancelled`.
    Cancel {
        /// Names of jobs to cancel.
        #[arg(long)]
        name: String,
    },
    /// Deletes jobs that are either completed or cancelled.
    Tidy {},
    /// Deletes jobs based on their age in days.
    Purge {
        /// Deletes jobs older than the specified maximum age in days.
        #[arg(long, default_value_t = 90, value_parser = clap::value_parser!(i64).range(0..=MOST_DAYS))]
        max_age: i64,
        /// Statuses to delete, comma separated. Defaults to the finished
        /// ones (completed, failed, cancelled); queued and processing jobs
        /// are only deleted when named here.
        #[arg(long, use_value_delimiter = true)]
        status: Option<Vec<JobStatus>>,
        /// Saves the details of jobs into a file before deleting them.
        #[arg(long)]
        dump: Option<PathBuf>,
    },
    /// Saves the details of all jobs to files in the specified folder.
    Dump {
        /// Limits the jobs being saved to those with specific criteria like
        /// completed or queued.
        #[arg(long, use_value_delimiter = true)]
        status: Option<Vec<JobStatus>>,
        /// Folder to save the job files (default: current directory).
        #[arg(short, long, default_value = ".")]
        folder: PathBuf,
    },
    /// Imports jobs from a file.
    Import {
        /// Path to the file containing job details to import.
        #[arg(short, long)]
        file: PathBuf,
    },
    /// Moves failed jobs back to `queued` so they run again.
    ///
    /// Distinct from `requeue`, which only rescues jobs stranded in
    /// `processing` by a crashed worker and cannot touch a failed one.
    Retry {
        /// Retry only this job. Omit to retry every failed job.
        #[arg(long)]
        id: Option<String>,
    },
    /// Change `processing` status to `queue`.
    Requeue {
        /// Only jobs `processing` for more than this many minutes. With 0, all of
        /// them, those a live worker is running too.
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(i64).range(0..=MOST_DAYS * 24 * 60))]
        from_age: i64,
    },
}

/// A model field: `name:type`, or `name` alone for a string, as in Rails.
#[cfg(all(debug_assertions, loco_db))]
fn parse_field(s: &str) -> std::result::Result<(String, String), String> {
    let (name, spec) = s.split_once(':').unwrap_or((s, ""));
    if name.is_empty() {
        return Err(format!("expected `name:type`, found no name in `{s}`"));
    }
    Ok((name.to_string(), spec.to_string()))
}

#[cfg(loco_db)]
/// The app's context, for the code in `examples/playground.rs`.
///
/// That code may write anything, so in production, and on a database of production, it runs only
/// with `--write` and `LOCO_ACTOR`, and is recorded, as `cargo loco runner` is. Without them this
/// ends the process with exit status 3.
///
/// # Errors
///
/// When the config does not load or the app does not start.
pub async fn playground<H: Hooks>() -> crate::Result<AppContext> {
    playground_of(hooks_of::<H>()).await
}

#[cfg(loco_db)]
pub(crate) fn playground_of(hooks: AnyApp) -> BoxFuture<'static, crate::Result<AppContext>> {
    Box::pin(playground_in(hooks))
}

#[cfg(loco_db)]
async fn playground_in(hooks: AnyApp) -> crate::Result<AppContext> {
    let cli = Playground::parse();
    let given = cli.environment.is_some();
    let environment: Environment = cli.environment.unwrap_or_else(resolve_from_env).into();

    let config = hooks.load_config(&environment).await?;
    let audit = match gate_playground(hooks, given, &environment, &config, cli.write).await {
        Ok(audit) => audit,
        Err(err) => exit(i32::from(emit_error(OutputFormat::Text, &err).code())),
    };
    let app_context = create_context_of(hooks, &environment, config).await?;

    if !hooks.init_logger(&app_context)? {
        logger::init_of(hooks, &app_context.config.logger)?;
    }
    audit.iter().for_each(Audit::log);

    Ok(app_context)
}

/// Records the run of the playground where it counts as a write to production, or refuses it.
#[cfg(loco_db)]
async fn gate_playground(
    hooks: AnyApp,
    given: bool,
    environment: &Environment,
    config: &Config,
    write: bool,
) -> Result<Option<Audit>, CliError> {
    let target = match Target::of(environment) {
        Some(target) => Some(target),
        None => database_target(given, environment, config).await?,
    };
    let Some(target) = target else {
        return Ok(None);
    };
    let args = std::iter::once("playground".to_string())
        .chain(typed())
        .collect();
    let actor = crate::env_vars::var(crate::env_vars::ACTOR);
    let audit = write_gate::check_on(&target, "playground", args, write, actor).map_err(|err| {
        if write {
            return err;
        }
        err.hint(target.hint("rerun with `cargo playground -- --write`"))
    })?;
    record(Some(&audit), hooks, config, None)?;
    Ok(Some(audit))
}

/// The future of [`main`], boxed: what an app's own `app::main` returns.
///
/// [`main`] is generic over the app, so it is compiled where it is named. Named in the app's
/// library, a change to the app compiles no more than the library; the binary is only linked.
///
/// ```rust,ignore (needs an app)
/// // src/app.rs
/// pub fn main() -> cli::Main {
///     Box::pin(cli::main::<App>())
/// }
///
/// // src/bin/main.rs
/// #[tokio::main]
/// async fn main() -> loco_rs::Result<()> {
///     myapp::app::main().await
/// }
/// ```
pub type Main = std::pin::Pin<Box<dyn std::future::Future<Output = crate::Result<()>>>>;

/// # Main CLI Function
///
/// The `main` function is the entry point for the command-line interface (CLI)
/// of the application. It parses command-line arguments, interprets the
/// specified commands, and performs corresponding actions. This function is
/// generic over `H`, the application hooks; the migrations come from
/// [`Hooks::migrations`].
///
/// # Errors
///
/// Returns an any error indicating success or failure during the CLI execution.
///
/// # Example
///
/// ```rust,ignore (needs an app)
/// use myapp::app::App;
/// use loco_rs::cli;
///
/// #[tokio::main]
/// async fn main()  {
///     cli::main::<App>().await
/// }
/// ```
#[cfg(loco_db)]
pub async fn main<H: Hooks>() -> crate::Result<()> {
    main_of(hooks_of::<H>()).await
}

#[cfg(loco_db)]
pub(crate) fn main_of(hooks: AnyApp) -> BoxFuture<'static, crate::Result<()>> {
    Box::pin(main_in(hooks))
}

#[cfg(loco_db)]
async fn main_in(hooks: AnyApp) -> crate::Result<()> {
    run_cli(&hooks.app_version(), |cli| Box::pin(main_with(hooks, cli))).await
}

/// What a command reports on success: the JSON fields printed under
/// `--json` (next to `"ok": true`) and the text printed otherwise. A command
/// that streams its own output returns [`Reply::silent`].
pub struct Reply {
    /// Fields of the `--json` object.
    pub json: serde_json::Value,
    /// What a person reads; empty when the command already printed.
    pub text: String,
}

impl Reply {
    /// A command that printed with `say!`: under `--json` the lines it said
    /// are the `output` field.
    #[must_use]
    pub fn said() -> Self {
        Self {
            json: serde_json::json!({ "output": output::said() }),
            text: String::new(),
        }
    }

    /// A command whose output is its own (a server, a watcher).
    #[must_use]
    pub fn silent() -> Self {
        Self {
            json: serde_json::Value::Null,
            text: String::new(),
        }
    }
}

/// The command line, in our spelling or Rails'. What [`Parser::try_parse_from`]
/// does, but the tree of commands is built once for both.
fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Cli, clap::Error> {
    let mut command = <Cli as clap::CommandFactory>::command();
    let args = spelling::split_command(&command, args);
    let mut matches = command.try_get_matches_from_mut(args)?;
    <Cli as clap::FromArgMatches>::from_arg_matches_mut(&mut matches)
        .map_err(|err| err.format(&mut command))
}

/// Parses the arguments, runs `run`, and reports the result by the output
/// contract: JSON or text, and the exit status of [`ExitCode`]. Exits the
/// process on a failure, so the app's `main` needs nothing but this call.
async fn run_cli<F, Fut>(version: &str, run: F) -> crate::Result<()>
where
    F: FnOnce(Cli) -> Fut,
    Fut: std::future::Future<Output = Result<Reply, CliError>>,
{
    let mut cli = match parse(std::env::args_os()) {
        Ok(cli) => cli,
        Err(err) => usage_error(&err, version),
    };
    // `task name key:value --json`: the task's trailing arguments swallow
    // the output flags, so take them back.
    if let Commands::Task { params, .. } = &mut cli.command {
        params.retain(|p| match p.as_str() {
            "--json" => {
                cli.output.json = true;
                false
            }
            "--yes" | "-y" => {
                cli.output.yes = true;
                false
            }
            _ => true,
        });
    }
    // The same for `cargo loco test`; what follows a `--` is the test binary's.
    #[cfg(debug_assertions)]
    if let Commands::Test { args } = &mut cli.command {
        let own = args.iter().position(|a| a == "--").unwrap_or(args.len());
        if let Some(at) = args[..own].iter().position(|a| a == "--json") {
            args.remove(at);
            cli.output.json = true;
        }
    }
    let format = cli.output.format();
    output::set_json_mode(matches!(format, OutputFormat::Json));
    if matches!(format, OutputFormat::Json) {
        output::claim_stdout();
        colored::control::set_override(false);
    }
    if !matches!(
        cli.command,
        Commands::Start { .. } | Commands::Scheduler { .. }
    ) {
        output::end_on_closed_pipe();
    }
    let result = run(cli).await;
    crate::bgworker::in_process::finish().await;
    match result {
        Ok(reply) => {
            print_reply(format, &reply);
            Ok(())
        }
        Err(err) => {
            let err = failure::complete(err, &asked_command());
            exit(i32::from(emit_error(format, &err).code()))
        }
    }
}

/// Ends a process that is still there a little after its shutdown limit.
/// Stopping is over by then, but tokio waits without a limit for a thread that
/// is busy with blocking work (a command of the scheduler is one), so `main`
/// may never return.
fn exit_after_shutdown(ctx: &AppContext) {
    let limit = std::time::Duration::from_millis(ctx.config.shutdown_timeout);
    tokio::spawn(async move {
        boot::shutdown_signal().await;
        crate::bgworker::in_process::stopping();
        std::thread::spawn(move || {
            std::thread::sleep(limit + std::time::Duration::from_secs(4));
            tracing::warn!("blocking work is still running after the shutdown limit; exiting");
            exit(0);
        });
    });
}

fn print_reply(format: OutputFormat, reply: &Reply) {
    match format {
        OutputFormat::Json => output::print_line(&output::success_json(&reply.json).to_string()),
        OutputFormat::Text => {
            if crate::say::writes_json_log() {
                say!("{}", reply.text);
            } else if !reply.text.is_empty() {
                output::print_line(&reply.text);
            }
        }
    }
}

/// A bad command line: `--help` and `--version` print and exit 0; anything
/// else is a usage error, JSON when `--json` was among the arguments.
fn usage_error(err: &clap::Error, version: &str) -> ! {
    use clap::error::ErrorKind;
    if std::env::args().any(|a| a == "--json") {
        match err.kind() {
            ErrorKind::DisplayHelp => {
                let reply = help_document(&asked_command(), version);
                print_reply(OutputFormat::Json, &reply);
                exit(0);
            }
            ErrorKind::DisplayVersion => {
                print_reply(OutputFormat::Json, &version_reply(version));
                exit(0);
            }
            _ => {}
        }
        #[cfg(loco_db)]
        if let Some(err) = feature_off(err) {
            exit(i32::from(emit_error(OutputFormat::Json, &err).code()));
        }
        let code = emit_error(OutputFormat::Json, &failure::usage(err, &asked_command()));
        exit(i32::from(code.code()));
    }
    #[cfg(loco_db)]
    if let Some(err) = feature_off(err) {
        exit(i32::from(emit_error(OutputFormat::Text, &err).code()));
    }
    err.exit()
}

/// [`missing_feature`] for a command line that clap refused.
#[cfg(loco_db)]
fn feature_off(err: &clap::Error) -> Option<CliError> {
    use clap::error::{ContextKind, ContextValue};
    match err.get(ContextKind::InvalidSubcommand) {
        Some(ContextValue::String(command)) if asked_command().is_empty() => {
            missing_feature(command, cfg!(feature = "console"))
        }
        _ => None,
    }
}

/// The command `--help` was asked of: `["db", "migrate"]`.
fn asked_command() -> Vec<String> {
    let mut command = Cli::command();
    let args = spelling::split_command(&command, std::env::args_os());
    let mut path = Vec::new();
    for arg in args.iter().skip(1).filter_map(|arg| arg.to_str()) {
        if let Some(sub) = command.find_subcommand(arg).cloned() {
            path.push(sub.get_name().to_string());
            command = sub;
        }
    }
    path
}

/// What `help --json` prints: of every command, or of the one at `path` and
/// those under it.
fn help_document(path: &[String], version: &str) -> Reply {
    Reply {
        json: schema::document(&Cli::command(), version, &path.join(" ")),
        text: String::new(),
    }
}

/// The commands that run before the app boots: they must work when the
/// config cannot load (a credential it needs is what `credentials edit`
/// adds) and need no database.
async fn before_boot(
    hooks: AnyApp,
    command: &Commands,
    environment: &Environment,
    output: &OutputArgs,
    audit: Option<&Audit>,
) -> Result<Option<Reply>, CliError> {
    match command {
        #[cfg(debug_assertions)]
        Commands::App { command } => Ok(Some(app_update::run(command, *output)?)),
        #[cfg(debug_assertions)]
        Commands::Test { args } => run_tests(args, output.format()).map(Some),
        Commands::Credentials { command } => Ok(Some(match command {
            CredentialsCommands::Edit { from_file } => {
                if let Some(audit) = audit {
                    audit.record(None)?;
                    audit.announce();
                }
                credentials::edit(environment, from_file.as_deref(), output.yes)?
            }
            CredentialsCommands::Show => credentials::show(environment)?,
            CredentialsCommands::Fetch { name } => credentials::fetch(environment, name)?,
        })),
        Commands::Config {
            command: ConfigCommands::Show,
        } => {
            let config = load_config(hooks, environment).await?;
            Ok(Some(credentials::config_show(&config, environment)?))
        }
        Commands::Help { command } => Ok(Some(help_reply(hooks, command)?)),
        _ => Ok(None),
    }
}

/// `cargo loco help [command..]`.
fn help_reply(hooks: AnyApp, path: &[String]) -> Result<Reply, CliError> {
    let mut cmd = Cli::command();
    // An alias (`help g`) is the command's own name in the document.
    let mut named = Vec::new();
    for name in path {
        let Some(sub) = cmd.find_subcommand(name).cloned() else {
            return Err(
                CliError::not_found("unknown_command", format!("no command `{name}`"))
                    .hint("run `cargo loco help --json` to list the commands"),
            );
        };
        named.push(sub.get_name().to_string());
        cmd = sub;
    }
    Ok(Reply {
        text: cmd.render_long_help().to_string(),
        ..help_document(&named, &hooks.app_version())
    })
}

/// The `db` commands that act before the app context exists, because the context
/// connects to the database. `Some` when the command is then done.
#[cfg(loco_db)]
async fn database_before_boot(
    hooks: AnyApp,
    command: &Commands,
    environment: &Environment,
    config: &Config,
    audit: Option<&Audit>,
) -> Result<Option<Reply>, CliError> {
    let Commands::Db { command, .. } = command else {
        return Ok(None);
    };
    match command {
        // PostgreSQL: the database is missing, so `db::create` connects to the
        // maintenance database.
        DbCommands::Create => {
            logger::init_of(hooks, &config.logger)?;
            audit.into_iter().for_each(Audit::log);
            // As in Rails, a database that is there is no error.
            let uri = &config.database.uri;
            let created = db::create_if_missing(uri).await?;
            let queue = db::create_queue_database(config).await?;
            Ok(Some(Reply {
                json: serde_json::json!({ "created": created.is_some() }),
                text: [
                    Some(created.unwrap_or_else(|| db::already_exists(uri))),
                    queue,
                ]
                .into_iter()
                .flatten()
                .map(|line| line + "\n")
                .collect(),
            }))
        }
        // `db drop` never connects to the database it drops.
        DbCommands::Drop => {
            logger::init_of(hooks, &config.logger)?;
            audit.into_iter().for_each(Audit::log);
            let dropped = db::drop_all(config, environment).await?;
            Ok(Some(Reply {
                json: serde_json::json!({ "dropped": true }),
                text: format!("{}\n", dropped.join("\n")),
            }))
        }
        // `db prepare` creates the database first.
        DbCommands::Prepare => {
            if let Some(created) = db::create_if_missing(&config.database.uri).await? {
                say!("{created}");
            }
            if let Some(created) = db::create_queue_database(config).await? {
                say!("{created}");
            }
            Ok(None)
        }
        // These build a schema; SQLite makes the file they need.
        DbCommands::Migrate { .. }
        | DbCommands::Reset { .. }
        | DbCommands::Seed { .. }
        | DbCommands::Schema {
            command: Some(SchemaCommands::Load),
        } => Ok(None),
        // To the others an empty database is no answer, and connecting would leave
        // one behind. PostgreSQL refuses the connection by itself.
        _ => {
            db::refuse_missing_file(&config.database.uri).await?;
            Ok(None)
        }
    }
}

/// The logger the command runs with.
#[cfg(loco_db)]
fn init_command_logger(hooks: AnyApp, cli: &Cli, app_context: &AppContext) -> Result<(), CliError> {
    // Under `--json` the app's own logger is skipped, and ours writes its
    // console lines to stderr: stdout holds the one object.
    let quiet = prints_only_its_result(&cli.command);
    if quiet || (!cli.output.json && hooks.init_logger(app_context)?) {
        return Ok(());
    }
    match &cli.command {
        #[cfg(feature = "console")]
        Commands::Console { .. } => logger::init_for_console(hooks, &app_context.config.logger)?,
        // `db` prints one line per migration; the SQL only with `--verbose` (or `trace`).
        Commands::Db { verbose, .. } => {
            logger::init_for_db_command(hooks, &app_context.config.logger, *verbose)?;
        }
        command => {
            logger::init_for_command(
                hooks,
                app_context,
                matches!(command, Commands::Start { .. }),
            )?;
        }
    }
    Ok(())
}

/// The config of the context a command starts with. The server builds a context
/// of its own, so the rest of this one (a pool, its connections, the route
/// table) is let go, and not kept for as long as the server runs.
#[allow(clippy::needless_pass_by_value, reason = "the context ends here")]
fn config_alone(app_context: AppContext) -> Config {
    app_context.config.clone()
}

/// A job the worker stopped waiting for can still hold a thread, and the process
/// would wait for it: end the process after a moment.
fn exit_despite_stopped_jobs() {
    #[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
    if crate::bgworker::process::jobs_were_stopped() {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(1));
            std::process::exit(0);
        });
    }
}

/// `doctor` says it too, but a server that ignores a variable of Rails says so
/// where it is seen.
fn warn_of_rails_variables(config: &Config) {
    if let Some(unread) = doctor::check_rails_variables(config) {
        tracing::warn!("{}", unread.description.unwrap_or(unread.message));
    }
}

/// The app's configuration.
async fn load_config(hooks: AnyApp, environment: &Environment) -> Result<Config, CliError> {
    let config = hooks.load_config(environment).await;
    config.map_err(|err| failure::config(err, environment))
}

/// The configuration of `command`; none when it does not load and the command
/// can do without.
async fn config_for(
    hooks: AnyApp,
    command: &Commands,
    environment: &Environment,
) -> Result<Option<Config>, CliError> {
    match load_config(hooks, environment).await {
        Err(err) if needs_no_config(command) => {
            tracing::debug!(%err, "going on without the configuration");
            Ok(None)
        }
        config => config.map(Some),
    }
}

/// The commands that read the app or write its source, and ask no setting. A
/// variable that is not set, or an environment that is not there, is not
/// their concern.
const fn needs_no_config(command: &Commands) -> bool {
    #[cfg(debug_assertions)]
    if let Commands::Generate { component } = command {
        return !matches!(component, ComponentArg::Deployment { .. });
    }
    #[cfg(debug_assertions)]
    if matches!(command, Commands::Destroy { .. }) {
        return true;
    }
    matches!(
        command,
        Commands::Routes { .. }
            | Commands::Version {}
            | Commands::Describe {}
            | Commands::Skills { .. }
            | Commands::Watch { .. }
            | Commands::Doctor { wiring: true, .. }
            | Commands::Scheduler { list: true, .. }
    )
}

/// `cargo loco scheduler --list`.
async fn scheduler_reply(
    hooks: AnyApp,
    environment: &Environment,
    config: Option<Config>,
    config_path: Option<&PathBuf>,
    name: Option<String>,
    tag: Option<String>,
) -> Result<Reply, CliError> {
    let configured = match config {
        Some(config) => Ok(config.scheduler),
        // The rest of the file is what does not load: read the schedule alone.
        None => match hooks.load_config(environment).await {
            Err(Error::MissingEnvVars { .. }) => {
                Config::scheduler_alone(environment, &environment.config_folder())
            }
            config => config.map(|config| config.scheduler),
        },
    };
    let scheduler = boot::scheduler_of(hooks, environment, || configured, config_path, name, tag)?;
    scheduler.check_schedules().map_err(Error::from)?;
    Ok(Reply {
        json: scheduler.to_json(),
        text: scheduler.to_string(),
    })
}

/// The code `eval` and `runner` are about to run, for the audit record.
#[cfg(all(loco_db, feature = "console"))]
fn code_to_run(command: &Commands) -> Result<Option<String>, CliError> {
    Ok(match command {
        Commands::Eval { expression, .. } => Some(expression.clone()),
        Commands::Runner { source, .. } => Some(crate::console::runner_source(source)?),
        _ => None,
    })
}

#[cfg(all(loco_db, not(feature = "console")))]
#[allow(clippy::unnecessary_wraps)]
const fn code_to_run(_command: &Commands) -> Result<Option<String>, CliError> {
    Ok(None)
}

/// What `command` may change: the code of `console` and `eval`, and the app as it starts.
/// `allowed` is that `--write` was given and recorded.
fn session_mode(command: &Commands, production: bool, allowed: bool) -> Mode {
    match command {
        #[cfg(all(feature = "console", loco_db))]
        Commands::Console {
            sandbox,
            read_only,
            write,
            ..
        } => {
            let default = Mode::by_default(production);
            crate::console::console_mode(default, *sandbox, *read_only, *write)
        }
        #[cfg(all(feature = "console", loco_db))]
        Commands::Eval { write, .. } => {
            crate::console::console_mode(Mode::by_default(production), false, !write, *write)
        }
        command if production && !allowed && boots_to_read(command) => Mode::ReadOnly,
        _ => Mode::ReadWrite,
    }
}

/// What a command that may not write was refused and has not said itself: its error. What the
/// command answered is printed first, except under `--json`, which prints one object.
async fn with_refusals(
    result: Result<Reply, CliError>,
    format: OutputFormat,
) -> Result<Reply, CliError> {
    if matches!(&result, Err(error) if error.exit == ExitCode::NeedsConfirmation) {
        return result;
    }
    let Some(refused) = held::refused_unsaid().await else {
        return result;
    };
    if let (Ok(reply), OutputFormat::Text) = (&result, format) {
        print_reply(format, reply);
    }
    Err(refused)
}

/// Refuses to `start` an unsafe production config before anything connects.
/// For `doctor` it returns the failed check, to show if the app cannot boot:
/// a database that is down must not hide it.
fn check_production_config(
    command: &Commands,
    environment: &Environment,
    config: &Config,
) -> crate::Result<Option<doctor::Check>> {
    match command {
        Commands::Start { .. } => {
            crate::config::refuse_unsafe(config, environment)?;
            Ok(None)
        }
        Commands::Doctor { .. } if *environment == Environment::Production => {
            Ok(Some(doctor::check_production_safety(config)).filter(|check| !check.valid()))
        }
        _ => Ok(None),
    }
}

/// The app's context. `middleware` and `doctor` have something to say without
/// the database, so they get one when it cannot be reached.
#[cfg(loco_db)]
async fn context_for(
    hooks: AnyApp,
    command: &Commands,
    environment: &Environment,
    config: Config,
    pinned: boot::Pinned,
) -> Result<AppContext, CliError> {
    let offline = matches!(
        command,
        Commands::Middleware { .. } | Commands::Doctor { .. }
    )
    .then(|| config.clone());
    // Connecting would create the SQLite file that `doctor` looks for.
    let missing = match offline {
        Some(_) => db::refuse_missing_file(&config.database.uri).await,
        None => Ok(()),
    };
    let context = match missing {
        Ok(()) => Box::pin(boot::create_context_on(hooks, environment, config, pinned)).await,
        Err(missing) => Err(missing),
    };
    // Not a reason to go on without the database, and it says more than the error does.
    if context.is_err()
        && let Some(refused) = held::refused_at_start().await
    {
        return Err(refused);
    }
    let (Err(error), Some(config)) = (&context, offline) else {
        return Ok(context?);
    };
    tracing::debug!(%error, "going on without the database");
    let offline = boot::Pinned::Offline;
    Ok(
        Box::pin(boot::create_context_on(hooks, environment, config, offline))
            .await
            .or(context)?,
    )
}

#[cfg(loco_db)]
async fn main_with(hooks: AnyApp, cli: Cli) -> Result<Reply, CliError> {
    let uses_tables = match &cli.command {
        Commands::Task { .. }
        | Commands::Db {
            command: DbCommands::Seed { .. } | DbCommands::Fixtures { .. },
            ..
        } => true,
        #[cfg(feature = "console")]
        Commands::Eval { .. } => true,
        _ => false,
    };
    let environment = cli.environment.clone().unwrap_or_else(resolve_from_env);
    let format = cli.output.format();
    let reply = with_refusals(Box::pin(run_command(hooks, cli)).await, format).await;
    match reply {
        Err(error) if uses_tables && db::names_missing_table(&error.message) => {
            Err(unprepared(hooks, &environment.into(), &error)
                .await
                .unwrap_or(error))
        }
        // A session refused the write, not the file.
        Err(error) if error.code != "read_only" && db::names_readonly_file(&error.message) => {
            Err(readonly_file(hooks, &environment.into())
                .await
                .unwrap_or(error))
        }
        reply => reply,
    }
}

/// What to say when a statement could not write to the database's file, which SQLite does not name.
#[cfg(loco_db)]
async fn readonly_file(hooks: AnyApp, environment: &Environment) -> Option<CliError> {
    let config = hooks.load_config(environment).await.ok()?;
    let uri = &config.database.uri;
    uri.starts_with("sqlite:").then(|| {
        failure::database_file(
            &loco_orm::migrate::DbConfig::primary(uri).database(),
            "it cannot be written",
        )
    })
}

/// What to say instead of `error`, about a missing table, when the database has none yet.
#[cfg(loco_db)]
async fn unprepared(
    hooks: AnyApp,
    environment: &Environment,
    error: &CliError,
) -> Option<CliError> {
    let config = hooks.load_config(environment).await.ok()?;
    let clock = crate::clock::Clock::default();
    let db = db::open(&config.database, &clock).await.ok()?;
    db::is_unprepared(hooks, &db).await.then(|| {
        CliError::new(
            "database_not_prepared",
            format!(
                "the database is not prepared, no migration has run: {}",
                error.message
            ),
        )
        .hint("run `cargo loco db prepare`: it creates the tables and seeds a new database")
    })
}

#[cfg(loco_db)]
#[allow(clippy::too_many_lines)]
async fn run_command(hooks: AnyApp, mut cli: Cli) -> Result<Reply, CliError> {
    let environment: Environment = cli
        .environment
        .clone()
        .unwrap_or_else(resolve_from_env)
        .into();

    show_logs(&cli.command, &environment, cli.output);

    let mut audit = gate(&mut cli, &environment, typed())?;
    if let Some(reply) = before_boot(
        hooks,
        &cli.command,
        &environment,
        &cli.output,
        audit.as_ref(),
    )
    .await?
    {
        return Ok(reply);
    }

    if reads_only_the_app(&cli.command) {
        let config = config_for(hooks, &cli.command, &environment).await?;
        if let Some(config) = &config {
            logger::init_of(hooks, &config.logger)?;
        }
        return Box::pin(without_connecting(hooks, cli.command, &environment, config)).await;
    }

    let config = load_config(hooks, &environment).await?;
    if writes_log(&cli.command) {
        crate::say::write_json_log(&config.logger);
    }
    let target = Box::pin(production_target(&cli, &environment, &config)).await?;
    if target.is_some() {
        audit = gate_on(&mut cli, &environment, target.as_ref(), typed())?;
    }
    let code = code_to_run(&cli.command)?;
    record(audit.as_ref(), hooks, &config, code.as_deref())?;

    if let Some(reply) =
        database_before_boot(hooks, &cli.command, &environment, &config, audit.as_ref()).await?
    {
        return Ok(reply);
    }

    if let Commands::Dbconsole {
        include_password,
        mode,
        header,
        write,
    } = cli.command
    {
        db::refuse_missing_file(&config.database.uri).await?;
        let options = dbconsole::Options {
            include_password,
            mode,
            header,
            read_only: (target.is_some() || environment == Environment::Production) && !write,
            never_ask: matches!(cli.output.format(), OutputFormat::Json),
        };
        if options.never_ask {
            dbconsole::run_and_wait(&config.database.uri, &options)?;
            return Ok(Reply::silent());
        }
        exit(dbconsole::run(&config.database.uri, &options)?);
    }
    // `runner` compiles a program that boots the app itself.
    #[cfg(feature = "console")]
    if let Commands::Runner { source, args } = &cli.command {
        let code = code.unwrap_or_default();
        return run_program(
            hooks,
            &environment,
            source,
            &code,
            args,
            cli.output.format(),
        );
    }
    #[cfg(feature = "console")]
    if let Some(target) = &target
        && audit.is_none()
    {
        crate::say::say_err!("the console writes nothing to {}", target.describe());
    }
    // A session that may not write is one transaction from the start, so what
    // the app does while it starts is inside it too.
    let production = target.is_some() || environment == Environment::Production;
    let mode = session_mode(&cli.command, production, audit.is_some());
    held::hold(mode, production);
    let pinned = mode
        .protection()
        .map_or(boot::Pinned::No, boot::Pinned::Protected);
    let unsafe_config = check_production_config(&cli.command, &environment, &config)?;
    let app_context = context_for(hooks, &cli.command, &environment, config, pinned).await;
    let app_context = app_context.inspect_err(|_| {
        if let Some(check) = &unsafe_config {
            crate::say::say_err!("{check}");
        }
    })?;
    let refused = held::refused_at_start().await;
    #[cfg(feature = "console")]
    let prompts = matches!(cli.command, Commands::Console { .. });
    #[cfg(not(feature = "console"))]
    let prompts = false;
    match &refused {
        // A prompt goes on, and ends with the status of a refusal.
        Some(refused) if prompts => crate::say::say_err!("{}", refused.message),
        Some(refused) => return Err(refused.clone()),
        None => {}
    }

    #[cfg(feature = "console")]
    let format = cli.output.format();
    init_command_logger(hooks, &cli, &app_context)?;
    audit.iter().for_each(Audit::log);

    let task_span = create_root_span(&environment);
    let _guard = task_span.enter();

    match cli.command {
        Commands::Start {
            worker,
            server_and_worker,
            all,
            scheduler,
            binding,
            port,
            no_banner,
        } => {
            let start_mode = start_mode_from_flags(all, server_and_worker, worker, scheduler);

            let boot = create_app_of(hooks, start_mode, &environment, config_alone(app_context));
            let boot_result = Box::pin(boot).await?;
            let serve_params = ServeParams {
                port: port.unwrap_or(boot_result.app_context.config.server.port),
                binding: binding
                    .unwrap_or_else(|| boot_result.app_context.config.server.binding.clone()),
            };
            warn_of_rails_variables(&boot_result.app_context.config);
            exit_after_shutdown(&boot_result.app_context);
            start_of(hooks, boot_result, serve_params, no_banner).await?;
            exit_despite_stopped_jobs();
            Ok(Reply::silent())
        }
        Commands::Db { command, .. } => {
            let command = command.into();
            #[cfg(debug_assertions)]
            let dumped = matches!(command, RunDbCommand::Schema);
            run_db_of(hooks, &app_context, command).await?;
            #[cfg(debug_assertions)]
            if dumped && loco_gen::schema::wire(std::path::Path::new("."))? {
                say!("`Hooks::schema` in src/app.rs returns it, for `cargo loco db schema load`");
            }
            Ok(Reply::said())
        }
        #[cfg(feature = "console")]
        Commands::Console { limit, .. } => {
            let refused = refused.is_some();
            crate::console::console(hooks, app_context, mode, limit, audit, refused).await?;
            Ok(Reply::silent())
        }
        #[cfg(feature = "console")]
        Commands::Eval {
            expression, limit, ..
        } => crate::console::eval(hooks, app_context, expression, mode, limit, format).await,
        command => dispatch_common(hooks, command, &environment, app_context, cli.output.yes).await,
    }
}

/// `cargo loco runner`. The program's exit status is the command's own; under
/// `--json` what it prints is `output`, and a failure is 1 like any other.
#[cfg(all(feature = "console", loco_db))]
fn run_program(
    hooks: AnyApp,
    environment: &Environment,
    source: &str,
    code: &str,
    args: &[String],
    format: OutputFormat,
) -> Result<Reply, CliError> {
    let json = matches!(format, OutputFormat::Json);
    let (status, printed) = crate::console::runner(hooks, environment, source, code, args, json)?;
    if !json {
        exit(status);
    }
    if status != 0 {
        let _ = std::io::Write::write_all(&mut std::io::stderr(), printed.as_bytes());
        return Err(CliError::new(
            "runner_failed",
            format!("the program ended with status {status}"),
        )
        .hint("what it printed is on stderr"));
    }
    Ok(Reply {
        json: serde_json::json!({ "output": printed.lines().collect::<Vec<_>>() }),
        text: String::new(),
    })
}

/// `cargo loco test`: `cargo test`, whose exit status is the command's own.
#[cfg(debug_assertions)]
fn run_tests(args: &[String], format: OutputFormat) -> Result<Reply, CliError> {
    let status = std::process::Command::new("cargo")
        .arg("test")
        .args(args)
        .status()
        .map_err(|err| CliError::new("tests_failed", format!("cannot run `cargo test`: {err}")))?;
    if status.success() {
        return Ok(Reply::silent());
    }
    // Killed by a signal: no code.
    let code = status.code().unwrap_or(1);
    let unusable = code == 1 && !cargo_test_takes(args);
    if matches!(format, OutputFormat::Text) {
        // It said on stderr what is wrong.
        exit(if unusable { 2 } else { code });
    }
    if unusable {
        return Err(
            CliError::usage("usage", "`cargo test` cannot use these arguments")
                .hint("what it said of them is on stderr; `cargo test --help` lists its own"),
        );
    }
    Err(CliError::new(
        "tests_failed",
        format!("`cargo test` ended with status {code}"),
    )
    .hint("what it printed is on stderr"))
}

/// Whether `cargo test` can read `args`. With `--help` it reads them and runs nothing.
#[cfg(debug_assertions)]
fn cargo_test_takes(args: &[String]) -> bool {
    std::process::Command::new("cargo")
        .arg("test")
        .args(args.iter().take_while(|a| *a != "--"))
        .arg("--help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The commands whose output is a log: the server, and what a deployment runs
/// before it. The others answer whoever typed them.
const fn writes_log(command: &Commands) -> bool {
    #[cfg(loco_db)]
    if let Commands::Db { command, .. } = command {
        return !matches!(
            command,
            DbCommands::Status
                | DbCommands::Version
                | DbCommands::Schema {
                    command: None | Some(SchemaCommands::Dump)
                }
                | DbCommands::Migrations { .. }
        );
    }
    matches!(
        command,
        Commands::Start { .. } | Commands::Scheduler { list: false, .. }
    )
}

/// The commands that read the app and its files. They connect to nothing, so
/// they work while the database is down or does not exist yet.
const fn reads_only_the_app(command: &Commands) -> bool {
    #[cfg(debug_assertions)]
    if matches!(
        command,
        Commands::Generate { .. } | Commands::Destroy { .. }
    ) {
        return true;
    }
    matches!(
        command,
        Commands::Routes { .. }
            | Commands::Version {}
            | Commands::Describe {}
            | Commands::Skills { .. }
            | Commands::Watch { .. }
            | Commands::Scheduler { list: true, .. }
            | Commands::Doctor { config: true, .. }
            | Commands::Doctor { wiring: true, .. }
    )
}

#[cfg(debug_assertions)]
impl ComponentArg {
    /// The generator and the name `cargo loco destroy` finds its work by.
    fn target(&self) -> (&'static str, Option<String>) {
        let (generator, name) = match self {
            #[cfg(loco_db)]
            Self::Model { name, .. } => ("model", name),
            #[cfg(loco_db)]
            Self::Migration { name, .. } => ("migration", name),
            #[cfg(loco_db)]
            Self::Scaffold { name, .. } => ("scaffold", name),
            Self::Controller { name, .. } => ("controller", name),
            Self::Task { name, .. } => ("task", name),
            Self::Job { name } => ("job", name),
            Self::Mailer { name, .. } => ("mailer", name),
            Self::Notifier { name } => ("notifier", name),
            Self::Data { name } => ("data", name),
            Self::Oauth { provider } => ("oauth", provider),
            Self::Deployment { kind } => {
                let kind = match kind {
                    DeploymentKind::Docker => "docker",
                    DeploymentKind::Nginx => "nginx",
                    DeploymentKind::Lambda => "lambda",
                };
                return ("deployment", Some(kind.to_string()));
            }
            Self::Scheduler {} => return ("scheduler", None),
            #[cfg(loco_db)]
            Self::Attachments {} => return ("attachments", None),
            #[cfg(loco_db)]
            Self::Authentication {} => return ("authentication", None),
            Self::Override { template_path, .. } => return ("override", template_path.clone()),
        };
        (generator, Some(name.clone()))
    }
}

/// Runs a command of [`reads_only_the_app`].
#[cfg_attr(not(debug_assertions), allow(clippy::unused_async))]
async fn without_connecting(
    hooks: AnyApp,
    command: Commands,
    environment: &Environment,
    config: Option<Config>,
) -> Result<Reply, CliError> {
    match command {
        Commands::Scheduler {
            name,
            config_path,
            tag,
            ..
        } => {
            return scheduler_reply(hooks, environment, config, config_path.as_ref(), name, tag)
                .await;
        }
        Commands::Routes {
            controller,
            grep,
            expanded,
            format,
        } => {
            let (routes, check) = show_list_endpoints(
                hooks,
                environment,
                &crate::controller::routing::RouteFilter { controller, grep },
                expanded,
                format,
            );
            route_errors(&check)?;
            return Ok(Reply {
                json: routes,
                text: String::new(),
            });
        }
        #[cfg(debug_assertions)]
        Commands::Generate { component } => {
            handle_generate_command(hooks, component, config.as_ref())?;
        }
        #[cfg(debug_assertions)]
        Commands::Destroy {
            generator,
            name,
            force,
            fields,
        } => {
            let names = destroyed_names(&generator, name, &fields);
            return destroy_all(hooks, &generator, &names, force, environment).await;
        }
        Commands::Doctor { config: true, .. } => {
            let config = match config {
                Some(config) => config,
                None => load_config(hooks, environment).await?,
            };
            let shown = config
                .masked_in_force(environment)
                .map_err(|e| CliError::new("config_error", e.to_string()))?;
            say!("{}", serde_yaml::to_string(&shown).map_err(Error::from)?);
            say!("Environment: {environment}");
            return Ok(Reply {
                json: serde_json::json!({
                    "environment": environment.to_string(),
                    "config": shown,
                }),
                text: String::new(),
            });
        }
        Commands::Doctor { .. } => {
            let root = std::env::current_dir().map_err(Error::from)?;
            return doctor_reply(&doctor::wiring_checks(hooks, &root));
        }
        Commands::Version {} => {
            return Ok(version_reply(&hooks.app_version()));
        }
        Commands::Describe {} => {
            let app = crate::describe::describe_of(hooks);
            #[cfg(loco_db)]
            for note in doctor::unlisted_model_notes(hooks) {
                crate::say::say_err!("note: {note}");
            }
            return Ok(Reply {
                json: serde_json::to_value(&app).map_err(Error::from)?,
                text: app.to_text(),
            });
        }
        Commands::Skills { check } => {
            let app = crate::describe::describe_of(hooks);
            let root = std::env::current_dir().map_err(Error::from)?;
            return skills::run(&root, Cli::command(), &app, check);
        }
        Commands::Watch {
            worker,
            server_and_worker,
            scheduler,
        } => {
            watch(environment, worker, server_and_worker, scheduler).await?;
        }
        // Every other command takes the app context.
        _ => {
            return Err(Error::string("internal error: this command needs the app context").into());
        }
    }
    Ok(Reply::said())
}

/// `cargo watch -s 'cargo loco start'`, until it ends or a signal stops both.
async fn watch(
    environment: &Environment,
    worker: Option<Vec<String>>,
    server_and_worker: bool,
    scheduler: bool,
) -> Result<(), CliError> {
    let mut cmd_str = String::from("cargo loco start");

    let environment = environment.to_string();
    if environment != resolve_from_env() {
        let named = shlex::try_quote(&environment)
            .map_err(|err| CliError::usage("invalid_environment", err.to_string()))?;
        cmd_str.push_str(" --environment ");
        cmd_str.push_str(&named);
    }
    if let Some(worker_tags) = worker {
        if worker_tags.is_empty() {
            cmd_str.push_str(" --worker");
        } else {
            write!(cmd_str, " --worker={}", worker_tags.join(","))
                .expect("Failed to write to string");
        }
    } else if server_and_worker {
        cmd_str.push_str(" --server-and-worker");
    }
    if scheduler {
        cmd_str.push_str(" --scheduler");
    }

    let failed = |err: std::io::Error| {
        if err.kind() == std::io::ErrorKind::NotFound {
            CliError::new(
                "cargo_watch_missing",
                "cannot find the program `cargo-watch`",
            )
            .hint("run `cargo install cargo-watch`")
        } else {
            CliError::new("watch_failed", format!("`cargo-watch` failed: {err}")).hint(format!(
                "run `{cmd_str}` alone to see why the app does not start"
            ))
        }
    };
    // Listened to before `cargo-watch` is there, so that no signal leaves it behind.
    let mut stop = std::pin::pin!(boot::shutdown_signal());
    if futures_util::poll!(stop.as_mut()).is_ready() {
        return Ok(());
    }
    let watcher = std::sync::Arc::new(
        cmd("cargo-watch", ["-s", &cmd_str])
            .start()
            .map_err(failed)?,
    );
    let waited = watcher.clone();
    let mut ended = tokio::task::spawn_blocking(move || waited.wait().map(|_| ()));
    tokio::select! {
        ended = &mut ended => return ended.map_err(std::io::Error::other).flatten().map_err(failed),
        () = stop => {}
    }
    stop_watching(&watcher);
    // A second signal does not wait for the app to finish.
    tokio::select! {
        _ = &mut ended => {}
        () = boot::shutdown_signal() => {
            let _ = watcher.kill();
        }
    }
    Ok(())
}

/// `cargo-watch` ends the app when it is asked to stop, not when it is killed.
#[cfg(unix)]
fn stop_watching(watcher: &duct::Handle) {
    use duct::unix::HandleExt;
    let _ = watcher.send_signal(tokio::signal::unix::SignalKind::terminate().as_raw_value());
}

#[cfg(not(unix))]
fn stop_watching(watcher: &duct::Handle) {
    let _ = watcher.kill();
}

/// The checks of `cargo loco doctor`: printed, and a failure when one failed.
fn doctor_reply(checks: &[doctor::Check]) -> Result<Reply, CliError> {
    for check in checks {
        say!("{check}");
    }
    let prepare = checks
        .iter()
        .flat_map(|check| {
            check
                .description
                .as_ref()
                .into_iter()
                .chain([&check.message])
        })
        .any(|text| text.contains(doctor::PREPARE));
    let failed: Vec<&str> = checks
        .iter()
        .filter(|c| !c.valid())
        .map(|c| c.message.as_str())
        .collect();
    if !failed.is_empty() {
        return Err(CliError::new(
            "doctor_failed",
            format!("{} check(s) failed: {}", failed.len(), failed.join("; ")),
        )
        .hint(if prepare {
            "run `cargo loco db prepare` to create the database and its tables, then rerun \
             `cargo loco doctor`"
        } else {
            "fix the checks marked above, then rerun `cargo loco doctor`"
        }));
    }
    Ok(Reply {
        json: serde_json::json!({
            "checks": checks.iter().map(|c| serde_json::json!({
                "status": match c.status {
                    doctor::CheckStatus::Ok => "ok",
                    doctor::CheckStatus::NotOk => "not_ok",
                    doctor::CheckStatus::NotConfigure => "not_configured",
                },
                "message": c.message,
                "description": c.description,
            })).collect::<Vec<_>>(),
        }),
        text: String::new(),
    })
}

/// The conflicts a boot would refuse, after the table was printed.
fn route_errors(check: &crate::controller::routing::RouteCheck) -> Result<(), CliError> {
    if check.is_ok() {
        return Ok(());
    }
    Err(CliError::new("route_errors", check.error_message())
        .hint("the app does not start until they are fixed in src/routes.rs"))
}

/// The error for a command that this build leaves out, when `command` is one.
#[cfg(loco_db)]
fn missing_feature(command: &str, built: bool) -> Option<CliError> {
    if built || !["console", "eval", "runner"].contains(&command) {
        return None;
    }
    let message = format!("`{command}` needs the `console` cargo feature, which is off");
    Some(CliError::usage("feature_off", message).hint(
        "add `console = [\"loco-rs/console\"]` under `[features]` in Cargo.toml, and build with \
         `--features console` or name it in `default`",
    ))
}

/// Handles every CLI command whose behavior does not depend on the database
/// feature, given an
/// already-initialized [`AppContext`]. Shared by both the database and
/// no-database flavors of [`main`].
#[allow(clippy::too_many_lines)]
#[allow(clippy::cognitive_complexity)]
async fn dispatch_common(
    hooks: AnyApp,
    command: Commands,
    environment: &Environment,
    app_context: AppContext,
    yes: bool,
) -> Result<Reply, CliError> {
    match command {
        Commands::Middleware { show_config } => {
            return Ok(middleware_reply(
                &list_middlewares_of(hooks, &app_context)?,
                show_config,
            ));
        }
        Commands::Task { name, params } => {
            let mut vars = task::Vars::from_args(params);
            vars.consent = if yes {
                task::Consent::Given
            } else {
                task::Consent::Ask
            };
            run_task_of(hooks, &app_context, name.as_ref(), &vars).await?;
        }
        Commands::Jobs { command } => {
            return handle_job_command(command, &app_context).await;
        }
        Commands::Scheduler {
            name,
            config_path,
            tag,
            // `without_connecting` answers `--list`.
            list: _,
        } => {
            exit_after_shutdown(&app_context);
            run_scheduler_of(hooks, &app_context, config_path.as_ref(), name, tag, false).await?;
        }
        Commands::Doctor { .. } => {
            // Which checks apply follows from the environment, not from a
            // separate flag that could disagree with it.
            let production = environment == &Environment::Production;
            let checks: Vec<doctor::Check> = doctor::run_all_of(hooks, &app_context, production)
                .await?
                .into_values()
                .collect();
            return doctor_reply(&checks);
        }
        // `Start` and (with a database) `Db` are handled by the caller before
        // delegating here. Map them to an explicit error instead of a
        // wildcard arm so the match stays exhaustive against future
        // `Commands` variants.
        Commands::Logs { .. } | Commands::Start { .. } => {
            return Err(Error::string(
                "internal error: `Start` command must be handled by the caller, not \
                 `dispatch_common`",
            )
            .into());
        }
        #[cfg(all(feature = "console", loco_db))]
        Commands::Console { .. } | Commands::Eval { .. } | Commands::Runner { .. } => {
            return Err(Error::string(
                "internal error: the console commands must be handled by the caller, not \
                 `dispatch_common`",
            )
            .into());
        }
        #[cfg(loco_db)]
        Commands::Db { .. } => {
            return Err(Error::string(
                "internal error: `Db` command must be handled by the caller, not \
                 `dispatch_common`",
            )
            .into());
        }
        // `before_boot` and `without_connecting` have answered the others.
        _ => {
            return Err(Error::string(
                "internal error: this command does not take the app context",
            )
            .into());
        }
    }
    Ok(Reply::said())
}

/// `cargo loco version`.
fn version_reply(version: &str) -> Reply {
    Reply {
        json: serde_json::json!({ "version": version }),
        text: version.to_string(),
    }
}

/// A layer's config: only with `--config`, and masked.
fn layer_config(layer: &boot::MiddlewareInfo, show_config: bool) -> serde_json::Value {
    if !show_config {
        return serde_json::Value::Null;
    }
    let mut config = serde_json::from_str::<serde_json::Value>(&layer.detail).unwrap_or_default();
    crate::credentials::mask(
        &mut config,
        &crate::credentials::Credentials::default(),
        &crate::config::Sources::default(),
    );
    config
}

/// `cargo loco middleware`: the layers the app serves, outermost first,
/// numbered; the disabled ones after.
fn middleware_reply(layers: &[boot::MiddlewareInfo], show_config: bool) -> Reply {
    use std::fmt::Write as _;
    let mut text = String::new();
    let mut position = 0;
    let mut items = Vec::new();
    for layer in layers.iter().filter(|m| m.enabled) {
        position += 1;
        let detail = match layer_config(layer, show_config) {
            serde_json::Value::Null => String::new(),
            config => config.to_string(),
        };
        let _ = writeln!(text, "{position:>2}. {:<22} {detail}", layer.id);
        items.push(serde_json::json!({
            "position": position,
            "name": layer.id,
            "enabled": true,
            "config": layer_config(layer, show_config),
        }));
    }
    for layer in layers.iter().filter(|m| !m.enabled) {
        let _ = writeln!(text, "    {:<22} (disabled)", layer.id);
        items.push(serde_json::json!({
            "position": null,
            "name": layer.id,
            "enabled": false,
            "config": layer_config(layer, show_config),
        }));
    }
    Reply {
        json: serde_json::json!({ "middleware": items }),
        text: text.trim_end().to_string(),
    }
}

#[cfg(not(loco_db))]
pub async fn main<H: Hooks>() -> crate::Result<()> {
    main_of(hooks_of::<H>()).await
}

#[cfg(not(loco_db))]
pub(crate) fn main_of(hooks: AnyApp) -> BoxFuture<'static, crate::Result<()>> {
    Box::pin(main_in(hooks))
}

#[cfg(not(loco_db))]
async fn main_in(hooks: AnyApp) -> crate::Result<()> {
    run_cli(&hooks.app_version(), |cli| Box::pin(main_with(hooks, cli))).await
}

#[cfg(not(loco_db))]
async fn main_with(hooks: AnyApp, cli: Cli) -> Result<Reply, CliError> {
    let format = cli.output.format();
    with_refusals(Box::pin(run_command(hooks, cli)).await, format).await
}

#[cfg(not(loco_db))]
#[allow(clippy::too_many_lines)]
async fn run_command(hooks: AnyApp, mut cli: Cli) -> Result<Reply, CliError> {
    let environment: Environment = cli
        .environment
        .clone()
        .unwrap_or_else(resolve_from_env)
        .into();

    show_logs(&cli.command, &environment, cli.output);

    let audit = gate(&mut cli, &environment, typed())?;
    if let Some(reply) = before_boot(
        hooks,
        &cli.command,
        &environment,
        &cli.output,
        audit.as_ref(),
    )
    .await?
    {
        return Ok(reply);
    }

    if reads_only_the_app(&cli.command) {
        let config = config_for(hooks, &cli.command, &environment).await?;
        if let Some(config) = &config {
            logger::init_of(hooks, &config.logger)?;
        }
        return Box::pin(without_connecting(hooks, cli.command, &environment, config)).await;
    }

    let config = load_config(hooks, &environment).await?;
    if writes_log(&cli.command) {
        crate::say::write_json_log(&config.logger);
    }
    record(audit.as_ref(), hooks, &config, None)?;
    let unsafe_config = check_production_config(&cli.command, &environment, &config)?;
    let production = environment == Environment::Production;
    let mode = session_mode(&cli.command, production, audit.is_some());
    held::hold(mode, production);
    let app_context = create_context_of(hooks, &environment, config).await;
    if let Some(refused) = held::refused_at_start().await {
        return Err(refused);
    }
    let app_context = app_context.inspect_err(|_| {
        unsafe_config
            .iter()
            .for_each(|check| crate::say::say_err!("{check}"))
    })?;

    // Under `--json` the app's own logger is skipped, and ours writes its
    // console lines to stderr: stdout holds the one object.
    let quiet = prints_only_its_result(&cli.command);
    if !quiet && (cli.output.json || !hooks.init_logger(&app_context)?) {
        logger::init_for_command(
            hooks,
            &app_context,
            matches!(cli.command, Commands::Start { .. }),
        )?;
    }
    audit.iter().for_each(Audit::log);

    let task_span = create_root_span(&environment);
    let _guard = task_span.enter();

    match cli.command {
        Commands::Start {
            worker,
            server_and_worker,
            all,
            scheduler,
            binding,
            port,
            no_banner,
        } => {
            let start_mode = start_mode_from_flags(all, server_and_worker, worker, scheduler);

            let boot_result =
                create_app_of(hooks, start_mode, &environment, config_alone(app_context)).await?;
            let serve_params = ServeParams {
                port: port.unwrap_or(boot_result.app_context.config.server.port),
                binding: binding
                    .unwrap_or_else(|| boot_result.app_context.config.server.binding.clone()),
            };
            warn_of_rails_variables(&boot_result.app_context.config);
            exit_after_shutdown(&boot_result.app_context);
            start_of(hooks, boot_result, serve_params, no_banner).await?;
            exit_despite_stopped_jobs();
            Ok(Reply::silent())
        }
        command => dispatch_common(hooks, command, &environment, app_context, cli.output.yes).await,
    }
}

#[cfg(debug_assertions)]
impl From<loco_gen::Error> for CliError {
    fn from(err: loco_gen::Error) -> Self {
        failure::generator(err)
    }
}

impl From<Error> for CliError {
    #[allow(clippy::too_many_lines)] // One arm for each error.
    fn from(err: Error) -> Self {
        #[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
        if let Some(failure) = crate::bgworker::unreachable::QueueUnreachable::of(&err) {
            return Self::new("queue_unreachable", failure.to_string()).hint(failure.hint());
        }
        match err {
            // The backtrace is for the log, not for the message.
            Error::WithBacktrace { inner, .. } => (*inner).into(),
            Error::Argument(message) => Self::usage("invalid_argument", message)
                .hint("`cargo loco task` lists the tasks and what they take"),
            Error::NoConfig {
                environment,
                folder,
            } => failure::no_config(&environment, &folder),
            Error::YAMLFile(..) => Self::new("invalid_config", err.to_string()),
            Error::MissingEnvVars { file, names, .. } => Self::new(
                "missing_env_vars",
                format!(
                    "{} reads environment variables that are not set: {}",
                    file.display(),
                    names.join(", ")
                ),
            )
            .hint("set them, give `get_env` a `default=`, or add them to .env (not in production)"),
            #[cfg(debug_assertions)]
            Error::Generators(err) => failure::generator(err),
            #[cfg(feature = "redis")]
            Error::Cache(err) if cache_unreachable(&err) => {
                Self::new("cache_unreachable", format!("the Redis cache: {err}"))
                    .hint("start the Redis server, or correct `cache.uri` in config/<env>.yaml")
            }
            Error::TaskNotFound(name) => {
                Self::not_found("task_not_found", format!("no task named `{name}`"))
                    .hint("run `cargo loco task` to list the tasks")
            }
            Error::NeedsConfirmation(question) => Self::needs_confirmation(question),
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::Validation(_)) => {
                Self::new("validation_failed", err.to_string())
                    .hint("correct the values it names and run the command again")
            }
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::NotFound { .. }) => {
                Self::not_found("record_not_found", err.to_string())
                    .hint("check the id or the value it was looked up by")
            }
            Error::NotFound => Self::not_found("record_not_found", "no record was found")
                .hint("check the id or the value it was looked up by"),
            Error::IO(err) => failure::io(&err),
            Error::Scheduler(err) => failure::scheduler(err),
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::DatabaseFile { .. }) => match *err {
                loco_orm::Error::DatabaseFile { path, message } => {
                    failure::database_file(&path, &message)
                }
                err => failure::unnamed(err.to_string()),
            },
            #[cfg(loco_db)]
            Error::Orm(err) if connect_failure(&err).is_some() => {
                let reason = connect_failure(&err).map(|failure| failure.reason);
                Self::new("database_unreachable", err.to_string()).hint(connect_hint(reason))
            }
            #[cfg(loco_db)]
            Error::Orm(err) if db::is_denied(&err) => {
                Self::new("permission_denied", err.to_string()).hint(
                    "the user in `database.uri` lacks that right: as the owner of the database or \
                     a superuser, grant it, for a schema with `GRANT USAGE, CREATE ON SCHEMA \
                     public TO <user>`",
                )
            }
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::NoDatabase { .. }) => {
                use loco_orm::error::ConnectReason::UnknownDatabase;
                Self::new("database_unreachable", err.to_string())
                    .hint(connect_hint(Some(UnknownDatabase)))
            }
            #[cfg(loco_db)]
            Error::Orm(err)
                if matches!(
                    *err,
                    loco_orm::Error::ProtectedEnvironment { .. }
                        | loco_orm::Error::EnvironmentMismatch { .. }
                        | loco_orm::Error::NoEnvironmentInSchema
                ) =>
            {
                Self::new(crate::errors::PROTECTED, err.to_string())
                    .exit(output::ExitCode::NeedsConfirmation)
                    .hint("check that `database.uri` names the database you mean")
            }
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::PendingMigrations { .. }) => {
                Self::new("pending_migrations", err.to_string()).hint("run `cargo loco db migrate`")
            }
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::UnknownMigrationVersion { .. }) => {
                Self::not_found("unknown_migration", err.to_string())
                    .hint("`cargo loco db status` lists the versions")
            }
            #[cfg(loco_db)]
            Error::Orm(err) if matches!(*err, loco_orm::Error::MigrationDirty { .. }) => {
                Self::new("migration_dirty", err.to_string()).hint(REPAIR_HINT)
            }
            #[cfg(loco_db)]
            Error::Any(err) if err.is::<db::MigrationFailed>() => {
                let failed = err.downcast_ref::<db::MigrationFailed>();
                if failed.is_some_and(|failed| failed.stopped) {
                    Self::new("migration_dirty", err.to_string()).hint(REPAIR_HINT)
                } else if failed.is_some_and(db::MigrationFailed::is_denied) {
                    Self::new("permission_denied", err.to_string())
                        .hint("grant the user in `database.uri` that right and run it again")
                } else if failed.is_some_and(db::MigrationFailed::is_blocked) {
                    Self::new("migration_failed", err.to_string())
                        .hint("something else held the lock: run the command again")
                } else {
                    Self::new("migration_failed", err.to_string())
                        .hint("correct the migration and run the command again")
                }
            }
            Error::Message(m) if m == "queue not configured" => {
                Self::new("not_configured", m).hint("add a `queue:` block to config/<env>.yaml")
            }
            Error::Any(err) => failure::named(err),
            other => failure::unnamed(other.to_string()),
        }
    }
}

/// Whether the cache's Redis did not take the connection, or dropped it.
#[cfg(feature = "redis")]
fn cache_unreachable(err: &crate::cache::CacheError) -> bool {
    use crate::cache::CacheError;
    match err {
        CacheError::RedisConnectionError(_) => true,
        CacheError::Redis(err) => {
            err.is_io_error()
                || err.is_connection_dropped()
                || err.kind() == redis::ErrorKind::InvalidClientConfig
        }
        _ => false,
    }
}

/// What to do about a migration that stopped half way.
#[cfg(loco_db)]
const REPAIR_HINT: &str = "run `cargo loco db migrations repair`: it says what the migration did \
                           and what is left";

#[cfg(loco_db)]
fn connect_failure(err: &loco_orm::Error) -> Option<&loco_orm::error::ConnectFailure> {
    match err {
        loco_orm::Error::ConnectionNotEstablished(failure) => Some(failure),
        _ => None,
    }
}

/// What to do about a database that did not take the connection.
#[cfg(loco_db)]
pub(crate) const fn connect_hint(reason: Option<loco_orm::error::ConnectReason>) -> &'static str {
    use loco_orm::error::ConnectReason;
    match reason {
        Some(ConnectReason::UnknownDatabase) => {
            "run `cargo loco db prepare` to create it and its tables"
        }
        Some(ConnectReason::Authentication) => {
            "check the user and password in `database.uri` (config/<env>.yaml)"
        }
        Some(ConnectReason::TooManyClients) => {
            "stop other clients, or lower `database.max_connections` (config/<env>.yaml)"
        }
        _ => "start the database server, or correct `database.uri` in config/<env>.yaml",
    }
}

/// Whether the command's text output is one value for a program to read, so
/// log lines on standard output would corrupt it.
const fn prints_only_its_result(command: &Commands) -> bool {
    #[cfg(all(feature = "console", loco_db))]
    if matches!(command, Commands::Eval { .. }) {
        return true;
    }
    let _ = command;
    false
}

fn create_root_span(environment: &Environment) -> tracing::Span {
    tracing::span!(tracing::Level::DEBUG, "app", environment = %environment)
}

/// Resolves the [`StartMode`] from the `Commands::Start` CLI flags. Shared by
/// the database and no-database flavors of `main`.
fn start_mode_from_flags(
    all: bool,
    server_and_worker: bool,
    worker: Option<Vec<String>>,
    scheduler: bool,
) -> StartMode {
    if all || (server_and_worker && scheduler) {
        StartMode::All
    } else if server_and_worker {
        StartMode::ServerAndWorker
    } else if let Some(tags) = worker {
        if scheduler {
            StartMode::WorkerAndScheduler { tags }
        } else {
            StartMode::WorkerOnly { tags }
        }
    } else if scheduler {
        StartMode::ServerAndScheduler
    } else {
        StartMode::ServerOnly
    }
}

fn job_table(jobs: &[JobView]) -> String {
    let mut out = format!(
        "{:<26}  {:<24}  {:<12}  {:<10}  {:>8}  ERROR",
        "ID", "NAME", "QUEUE", "STATUS", "ATTEMPTS"
    );
    for job in jobs {
        let _ = write!(
            out,
            "\n{:<26}  {:<24}  {:<12}  {:<10}  {:>8}  {}",
            job.id,
            job.name,
            job.queue,
            job.status.to_string(),
            job.attempts,
            job.error_line(60)
        );
    }
    out
}

fn job_details(job: &JobView) -> String {
    let time = |t: Option<chrono::DateTime<chrono::Utc>>| {
        t.map_or_else(|| "-".to_string(), |t| t.to_rfc3339())
    };
    let mut out = format!(
        "id:       {}\nname:     {}\nqueue:    {}\nstatus:   {}\nattempts: {}\npriority: {}\ntags:     \
         {}\nrun at:   {}\ncreated:  {}\nupdated:  {}\nrequest:  {}\nargs:     {}",
        job.id,
        job.name,
        job.queue,
        job.status,
        job.attempts,
        job.priority,
        job.tags.join(", "),
        job.run_at.to_rfc3339(),
        time(job.created_at),
        time(job.updated_at),
        job.request_id.as_deref().unwrap_or("-"),
        job.args
    );
    if let Some(error) = &job.last_error {
        let _ = write!(out, "\nlast error:\n{error}");
    }
    if let Some(backtrace) = &job.backtrace {
        let _ = write!(out, "\nbacktrace:\n{backtrace}");
    }
    out
}

async fn handle_job_command(
    command: JobsCommands,
    app_context: &AppContext,
) -> Result<Reply, CliError> {
    let Some(queue) = app_context.queue_provider.clone() else {
        return Err(CliError::new("not_configured", "queue not configured")
            .hint("set `queue:` in the environment's config file"));
    };
    let failed = |err: Error| match CliError::from(err) {
        err if err.code == failure::UNNAMED => CliError::new("queue_error", err.message),
        err => err,
    };

    match &command {
        JobsCommands::List {
            queue: name,
            status,
            limit,
        } => {
            let filter = JobFilter {
                queue: name.clone(),
                status: status.clone(),
                // The queue reads them all to sort them: count what is left out.
                limit: None,
                ..JobFilter::default()
            };
            let mut jobs = queue.list_jobs(&filter).await.map_err(failed)?;
            let all = jobs.len();
            if *limit > 0 {
                jobs.truncate(*limit);
            }
            let more = all - jobs.len();
            let jobs: Vec<JobView> = jobs.iter().map(JobView::from).collect();
            let mut text = job_table(&jobs);
            if more > 0 {
                let _ = write!(text, "\n{more} older jobs left out; `--limit 0` shows all");
            }
            Ok(Reply {
                text,
                json: serde_json::json!({ "jobs": jobs, "more": more }),
            })
        }
        JobsCommands::Show { id } => {
            let job = queue.get_job(id).await.map_err(failed)?.ok_or_else(|| {
                CliError::not_found("job_not_found", format!("no job with id `{id}`"))
                    .hint("run `cargo loco jobs list` to list jobs")
            })?;
            let job = JobView::from(&job);
            Ok(Reply {
                text: job_details(&job),
                json: serde_json::json!({ "job": job }),
            })
        }
        other => run_job_operation(other, &queue).await,
    }
}

/// The operations on the queue.
async fn run_job_operation(command: &JobsCommands, queue: &Queue) -> Result<Reply, CliError> {
    match command {
        // Answered by the caller.
        JobsCommands::List { .. } | JobsCommands::Show { .. } => {}
        JobsCommands::Cancel { name } => {
            let waiting = JobFilter {
                status: Some(vec![JobStatus::Queued]),
                name: Some(name.clone()),
                limit: Some(1),
                ..JobFilter::default()
            };
            if queue.list_jobs(&waiting).await?.is_empty() {
                return Err(CliError::not_found(
                    "job_not_found",
                    format!("no job named `{name}` is waiting"),
                )
                .hint("run `cargo loco jobs list --status queued` to list them"));
            }
            queue.cancel_jobs(name).await?;
        }
        JobsCommands::Tidy {} => {
            queue
                .clear_by_status(vec![JobStatus::Completed, JobStatus::Cancelled])
                .await?;
        }
        JobsCommands::Purge {
            max_age,
            status,
            dump,
        } => {
            let status = status.clone().unwrap_or_else(default_purge_statuses);
            let dumped = match dump {
                Some(path) => Some(
                    queue
                        .dump(path.as_path(), Some(&status), Some(*max_age))
                        .await
                        .map_err(|err| unwritable(&err, path))?,
                ),
                None => None,
            };
            queue.clear_jobs_older_than(*max_age, &status).await?;
            if let Some(path) = dumped {
                return Ok(dump_reply(&path));
            }
        }
        JobsCommands::Dump { status, folder } => {
            let dumped = queue.dump(folder.as_path(), status.as_ref(), None).await;
            let path = dumped.map_err(|err| unwritable(&err, folder))?;
            return Ok(dump_reply(&path));
        }
        JobsCommands::Import { file } => {
            let imported = queue.import(file.as_path()).await;
            imported.map_err(|err| no_jobs(err, file))?;
        }
        JobsCommands::Retry { id } => {
            let retried = queue.retry_failed(id.as_deref()).await?;
            if let Some(id) = id.as_ref().filter(|_| retried == 0) {
                return Err(CliError::not_found(
                    "job_not_found",
                    format!("no failed job with id `{id}`"),
                )
                .hint("run `cargo loco jobs list --status failed` to list them"));
            }
            return Ok(Reply {
                json: serde_json::json!({ "retried": retried }),
                text: format!("{retried} job(s) moved back to the queue"),
            });
        }
        JobsCommands::Requeue { from_age } => queue.requeue(from_age).await?,
    }
    Ok(Reply::silent())
}

/// A file that does not hold jobs. Only where it goes wrong: the error of serde
/// quotes the value, which can be an argument of a job.
fn no_jobs(err: Error, file: &std::path::Path) -> CliError {
    let Error::YAML(err) = &err else {
        return err.into();
    };
    let at = err.location().map_or_else(String::new, |at| {
        format!(": see line {}, column {}", at.line(), at.column())
    });
    CliError::usage(
        "invalid_jobs_file",
        format!("`{}` is not a file of jobs{at}", file.display()),
    )
    .hint("it takes what `cargo loco jobs dump` writes")
}

/// A folder that the file of jobs cannot be written to.
fn unwritable(err: &Error, folder: &std::path::Path) -> CliError {
    let err = match err {
        Error::IO(err) if folder.exists() && !folder.is_dir() => {
            return CliError::usage(
                "not_a_folder",
                format!("cannot write to `{}`: {err}", folder.display()),
            )
            .hint("name a folder; the file in it gets a name of its own");
        }
        Error::IO(err) => format!("cannot write to `{}`: {err}", folder.display()),
        err => err.to_string(),
    };
    CliError::new("jobs_dump_failed", err)
        .hint("check that you may write there; no job was deleted")
}

fn dump_reply(path: &std::path::Path) -> Reply {
    Reply {
        json: serde_json::json!({ "path": path }),
        text: format!("Jobs successfully dumped to: {}", path.display()),
    }
}

#[cfg(debug_assertions)]
fn handle_generate_command(
    hooks: AnyApp,
    component: ComponentArg,
    config: Option<&Config>,
) -> Result<(), CliError> {
    use std::path::Path;
    // Rails' `generate task posts publish` is the task `posts:publish`.
    if let ComponentArg::Task { name, actions } = &component
        && !actions.is_empty()
    {
        for (at, action) in actions.iter().enumerate() {
            if !actions[..at].contains(action) {
                let task = ComponentArg::Task {
                    name: format!("{name}:{action}"),
                    actions: Vec::new(),
                };
                handle_generate_command(hooks, task, config)?;
            }
        }
        return Ok(());
    }
    if let ComponentArg::Override {
        template_path,
        info,
    } = component
    {
        match (template_path, info) {
            // If no template path is provided, display the available templates,
            // ignoring the `--info` flag.
            (None, true | false) => {
                let templates = loco_gen::template::collect();
                say!("{}", format_templates_as_tree(templates));
            }
            // If a template path is provided and `--info` is enabled,
            // display the templates from the specified path.
            (Some(path), true) => {
                let templates =
                    loco_gen::template::collect_files_path(Path::new(&path)).map_err(|e| {
                        CliError::not_found("template_not_found", format!("{path}: {e}"))
                            .hint("run `cargo loco generate override` to list them")
                    })?;
                say!("{}", format_templates_as_tree(templates));
            }
            // If a template path is provided and `--info` is disabled,
            // copy the template to the default local template path.
            (Some(path), false) => {
                let before = loco_gen::destroy::Snapshot::take(Path::new("."))?;
                before.can_record("override", Some(&path))?;
                let copied_files = loco_gen::copy_template(
                    Path::new(&path),
                    Path::new(loco_gen::template::DEFAULT_LOCAL_TEMPLATE),
                )?;
                before.record("override", Some(&path), |_| {})?;
                if copied_files.is_empty() {
                    say!("{}", "No templates were found to copy.".red());
                } else {
                    say!(
                        "{}",
                        "The following templates were successfully copied:".green()
                    );
                    for f in copied_files {
                        say!(" * {}", f.display());
                    }
                }
            }
        }
    } else {
        let (generator, name) = component.target();
        let before = loco_gen::destroy::Snapshot::take(Path::new("."))?;
        before.can_record(generator, name.as_deref())?;
        let get_result = loco_gen::generate(
            &loco_gen::new_generator(),
            component.into_gen_component(config)?,
            &loco_gen::AppInfo {
                app_name: hooks.app_name().to_string(),
                // `new_generator()` builds an `RRgen` without a working
                // directory, so it writes relative to the cwd — the app root,
                // since that is where `cargo loco` runs.
                working_dir: ".".into(),
            },
        )?;
        let messages = loco_gen::collect_messages(&get_result);
        say!("{messages}");
        before.record(generator, name.as_deref(), |files| {
            loco_gen::format::files(Path::new("."), files);
        })?;
    }
    Ok(())
}

/// The names a `destroy` is about: `destroy task posts publish` is the task
/// `posts:publish`. The fields of the other generators are not needed.
#[cfg(debug_assertions)]
fn destroyed_names(
    generator: &str,
    name: Option<String>,
    fields: &[String],
) -> Vec<Option<String>> {
    match name {
        Some(namespace) if generator == "task" && !fields.is_empty() => fields
            .iter()
            .map(|action| Some(format!("{namespace}:{action}")))
            .collect(),
        name => vec![name],
    }
}

/// [`destroy_generated`] for each of `names`, as one reply.
#[cfg(debug_assertions)]
async fn destroy_all(
    hooks: AnyApp,
    generator: &str,
    names: &[Option<String>],
    force: bool,
    environment: &Environment,
) -> Result<Reply, CliError> {
    let mut text = Vec::new();
    let mut json = Vec::new();
    for name in names {
        let done = destroy_generated(hooks, generator, name.as_deref(), force, environment);
        let reply = done.await?;
        text.push(reply.text);
        json.push(reply.json);
    }
    Ok(Reply {
        json: merged(json),
        text: text.join("\n"),
    })
}

/// `cargo loco destroy`: takes back a recorded `generate`.
#[cfg(debug_assertions)]
#[cfg_attr(
    not(loco_db),
    allow(
        clippy::unused_async,
        clippy::extra_unused_type_parameters,
        unused_variables
    )
)]
async fn destroy_generated(
    hooks: AnyApp,
    generator: &str,
    name: Option<&str>,
    force: bool,
    environment: &Environment,
) -> Result<Reply, CliError> {
    use loco_gen::destroy::{self, DestroyError};

    let root = std::path::Path::new(".");
    let failed = |err: DestroyError| match err {
        DestroyError::NotGenerated { .. } => CliError::not_found("not_generated", err.to_string())
            .hint(format!(
                "see `{}/` for what can be undone",
                destroy::RECORDS
            )),
        DestroyError::Edited(_) => CliError::new("generated_files_edited", err.to_string())
            .hint("nothing was deleted; add `--force` to delete them all the same")
            .exit(output::ExitCode::NeedsConfirmation),
        DestroyError::Needed { ref later, .. } => {
            CliError::new("generated_files_needed", err.to_string())
                .hint(format!("run `cargo loco destroy {later}` first"))
        }
        DestroyError::Other(err) => CliError::from(err),
    };

    let created = destroy::created_by(root, generator, name).map_err(failed)?;
    #[cfg(loco_db)]
    if created
        .iter()
        .any(|file| file.starts_with("src/migrations/"))
    {
        // Without its file, an applied migration can no longer be rolled back.
        let config = load_config(hooks, environment).await?;
        let ctx = Box::pin(boot::create_context_of(hooks, environment, config)).await?;
        let applied: Vec<String> = db::status_of(hooks, &ctx.db)
            .await?
            .into_iter()
            .filter(|migration| migration.applied_at.is_some())
            .filter(|migration| {
                created.iter().any(|file| {
                    // `src/migrations/m20250131_120000_create_posts.rs`
                    let digits = file.chars().filter(char::is_ascii_digit).take(14);
                    digits.collect::<String>() == migration.version.to_string()
                })
            })
            .map(|migration| migration.name)
            .collect();
        if !applied.is_empty() {
            return Err(CliError::new(
                "migration_applied",
                format!("the database has applied {}", applied.join(", ")),
            )
            .hint("roll it back first: `cargo loco db rollback`"));
        }
    }

    let done = destroy::destroy(root, generator, name, force).map_err(failed)?;
    let mut text = String::new();
    for (did, files) in [
        ("removed", &done.deleted),
        ("restored", &done.restored),
        ("edited by hand, check it", &done.left),
    ] {
        for file in files {
            text += &["* ", file, " (", did, ")\n"].concat();
        }
    }
    Ok(Reply {
        json: serde_json::json!({
            "deleted": done.deleted,
            "restored": done.restored,
            "left": done.left,
        }),
        text: text.trim_end().to_string(),
    })
}

/// One object with the lists of all of `replies`.
#[cfg(debug_assertions)]
fn merged(replies: Vec<serde_json::Value>) -> serde_json::Value {
    let mut merged = serde_json::Map::new();
    for reply in replies {
        let serde_json::Value::Object(lists) = reply else {
            continue;
        };
        for (name, list) in lists {
            let all = merged
                .entry(name)
                .or_insert_with(|| serde_json::Value::Array(Vec::new()));
            if let (Some(all), serde_json::Value::Array(list)) = (all.as_array_mut(), list) {
                all.extend(list);
            }
        }
    }
    merged.into()
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use clap::Parser;
    use rstest::rstest;

    thread_local! {
        /// How often this thread built the tree of commands.
        pub(super) static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn the_tree_of_commands_is_built_once_per_run() {
        for line in ["app routes", "app db:migrate", "app no-such-command"] {
            let before = BUILT.get();
            let _ = super::parse(line.split(' ').map(Into::into));
            assert_eq!(BUILT.get() - before, 1, "{line}");
        }
    }

    /// Redis is reached at the first use, so its errors come from there.
    #[cfg(feature = "redis")]
    #[tokio::test]
    async fn a_redis_that_is_down_has_a_hint() {
        let queue = |uri: &str| crate::config::RedisQueueConfig {
            uri: uri.to_string(),
            dangerously_flush: false,
            queues: None,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: crate::config::RedisRetentionConfig::default(),
        };
        let wait = std::time::Duration::from_secs(1);
        let down = queue("redis://me:s3cret@127.0.0.1:9");
        let down = crate::bgworker::redis::create_provider(&down, wait)
            .await
            .unwrap();
        let err = CliError::from(down.ping().await.unwrap_err());
        assert_eq!(err.code, "queue_unreachable");
        assert!(err.message.contains("redis://127.0.0.1:9"), "{err}");
        assert!(!err.message.contains("s3cret"), "{err}");
        assert!(err.hint.unwrap().starts_with("start the queue's server"));

        let Err(err) = crate::bgworker::redis::create_provider(&queue("s3cret"), wait).await else {
            panic!("`s3cret` is no URI");
        };
        let err = CliError::from(err);
        assert_eq!(err.code, "queue_unreachable");
        assert!(!err.message.contains("s3cret"), "{err}");
        assert!(err.hint.unwrap().starts_with("correct `queue.uri`"));

        let cache = crate::cache::CacheError::RedisConnectionError(bb8::RunError::TimedOut);
        let err = CliError::from(Error::from(cache));
        assert_eq!(err.code, "cache_unreachable");
        assert!(err.hint.unwrap().contains("`cache.uri`"));
    }

    /// The command reference in the agent skill is this parser's. Set
    /// `LOCO_UPDATE_SKILLS=1` (as `cargo xtask agent-skill` does) to rewrite it.
    #[cfg(all(feature = "console", loco_db))]
    #[test]
    fn the_skill_describes_this_command_line() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../skills/loco/cli.md");
        let now = skills::cli_reference(Cli::command());
        if std::env::var_os("LOCO_UPDATE_SKILLS").is_some() {
            std::fs::write(&path, &now).expect("writes the reference");
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap_or_default(),
            now,
            "skills/loco/cli.md is stale: run `cargo xtask agent-skill`"
        );
    }

    /// A generated app without a database has fewer commands; `loco new` gives it
    /// its own copy of the reference. With its queue in a database it has the
    /// `db` commands, so the template has a branch for either.
    #[cfg(all(feature = "cli", not(feature = "console")))]
    #[test]
    fn the_skill_of_an_app_without_a_database_describes_this_command_line() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../loco-new/base_template/skills/cli.md.t");
        let template = std::fs::read_to_string(&path).expect("reads the template");
        let (from, to) = if cfg!(loco_db) {
            (" -%}\n", "{% else -%}\n")
        } else {
            ("{% else -%}\n", "{% endif -%}\n")
        };
        let start = template.find(from).expect("the branch starts") + from.len();
        let end = start + template[start..].find(to).expect("the branch ends");
        let now = skills::cli_reference(Cli::command());
        if std::env::var_os("LOCO_UPDATE_SKILLS").is_some() {
            let written = format!("{}{now}{}", &template[..start], &template[end..]);
            std::fs::write(&path, written).expect("writes the reference");
            return;
        }
        assert_eq!(
            &template[start..end],
            now,
            "{} is stale: run `cargo xtask agent-skill`",
            path.display()
        );
    }

    /// The hand-written pages of the skill.
    #[cfg(all(feature = "console", loco_db))]
    fn skill_pages() -> Vec<(String, String)> {
        let root = &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let generated = ["cli.md", "api-index.md", "orm-index.md"];
        let mut pages: Vec<_> = ["skills/loco", "skills/loco/recipes"]
            .iter()
            .flat_map(|dir| std::fs::read_dir(root.join(dir)).expect("lists the skill"))
            .map(|entry| entry.expect("reads the entry").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .filter(|path| !generated.iter().any(|name| path.ends_with(name)))
            .collect();
        pages.push(root.join("loco-new/base_template/README.md.t"));
        pages.sort();
        pages
            .into_iter()
            .map(|path| {
                let text = std::fs::read_to_string(&path).expect("reads the page");
                (path.display().to_string(), text)
            })
            .collect()
    }

    /// Every `cargo loco ..` of a page: the ones in inline code, and the lines of
    /// a code block up to a comment.
    #[cfg(all(feature = "console", loco_db))]
    fn commands_in(text: &str) -> Vec<(usize, String)> {
        let inline = regex::Regex::new(r"`(cargo loco(?: [^`]*)?)`").expect("a pattern");
        let mut found = Vec::new();
        let mut in_block = false;
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") {
                in_block = !in_block;
            } else if in_block {
                let command = line.trim();
                if command.starts_with("cargo loco") {
                    let end = command.find(" #").unwrap_or(command.len());
                    found.push((at + 1, command[..end].trim().to_string()));
                }
            } else {
                found.extend(
                    inline
                        .captures_iter(line)
                        .map(|command| (at + 1, command[1].to_string())),
                );
            }
        }
        found
    }

    /// The command lines a documented one stands for: `a|b` is one of each,
    /// `<name>` is a value, `[..]` can be left out. `<thing>` is what
    /// `generate` takes, and `<field:type>` a column.
    #[cfg(all(feature = "console", loco_db))]
    fn spelled_out(command: &str) -> Vec<Vec<String>> {
        let optional = regex::Regex::new(r"\[([^\]]*)\]").expect("a pattern");
        let placeholder = regex::Regex::new(r"<[^>]*>").expect("a pattern");
        let command = optional.replace_all(command, "$1").replace("...", "");
        let command = command
            .replace("<thing>", "model")
            .replace("<field:type>", "title:string");
        let command = placeholder.replace_all(&command, "value");
        let words = shlex::split(&command).expect("closed quotes");
        let mut lines = vec![Vec::new()];
        for word in words.into_iter().skip(1) {
            let choices: Vec<_> = word.split('|').map(str::to_string).collect();
            lines = lines
                .into_iter()
                .flat_map(|line: Vec<String>| {
                    choices.iter().map(move |choice| {
                        let mut line = line.clone();
                        line.push(choice.clone());
                        line
                    })
                })
                .collect();
        }
        lines
    }

    /// A command an agent reads in the skill has to be one this parser takes. A
    /// command named without its arguments (`cargo loco generate model`) is fine.
    #[cfg(all(feature = "console", loco_db))]
    #[test]
    fn the_skill_names_commands_that_exist() {
        use clap::error::ErrorKind;

        let mut wrong = Vec::new();
        let mut checked = 0;
        for (page, text) in skill_pages() {
            for (line, command) in commands_in(&text) {
                for words in spelled_out(&command) {
                    checked += 1;
                    match Cli::try_parse_from(&words).map_err(|error| error.kind()) {
                        Ok(_)
                        | Err(
                            ErrorKind::MissingRequiredArgument
                            | ErrorKind::DisplayHelp
                            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
                            | ErrorKind::MissingSubcommand,
                        ) => {}
                        Err(kind) => wrong.push(format!("{page}:{line}: `{command}`: {kind}")),
                    }
                }
            }
        }
        assert!(checked > 100, "only {checked} commands found");
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A flag named on its own (`--wiring`) has to be one some command takes.
    #[cfg(all(feature = "console", loco_db))]
    #[test]
    fn the_skill_names_flags_that_exist() {
        /// Flags of `loco new`, which `loco-new` checks.
        const NEW: [&str; 6] = ["db", "bg", "assets", "embedded-assets", "kamal", "name"];

        fn flags(command: &clap::Command, into: &mut std::collections::BTreeSet<String>) {
            for arg in command.get_arguments() {
                into.extend(arg.get_long().map(str::to_string));
            }
            for sub in command.get_subcommands() {
                flags(sub, into);
            }
        }
        let mut known = std::collections::BTreeSet::new();
        flags(&Cli::command(), &mut known);
        known.extend(NEW.map(str::to_string));

        let named = regex::Regex::new(r"`--([a-z][a-z-]*)[^`]*`").expect("a pattern");
        let mut wrong = Vec::new();
        for (page, text) in skill_pages() {
            for flag in named.captures_iter(&text) {
                if !known.contains(&flag[1]) {
                    wrong.push(format!("{page}: `--{}`", &flag[1]));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Clap only validates the command tree when it is built, and nothing else
    /// in the suite builds the whole thing. Without this, a duplicated long
    /// flag or a conflicting short reaches users as a runtime panic on first
    /// run.
    #[test]
    fn command_tree_is_well_formed() {
        Cli::command().debug_assert();
        Playground::command().debug_assert();
    }

    #[cfg(loco_db)]
    fn db_command(args: &[&str]) -> RunDbCommand {
        match Cli::try_parse_from(args).expect("parses").command {
            Commands::Db { command, .. } => command.into(),
            _ => panic!("expected db"),
        }
    }

    #[test]
    fn a_namespace_of_tasks_is_destroyed_by_its_actions() {
        let words =
            |words: &[&str]| -> Vec<String> { words.iter().map(ToString::to_string).collect() };
        let names = |generator: &str, fields: &[&str]| {
            destroyed_names(generator, Some("posts".to_string()), &words(fields))
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("task", &["publish", "tidy"]),
            ["posts:publish", "posts:tidy"]
        );
        assert_eq!(names("task", &[]), ["posts"]);
        assert_eq!(names("scaffold", &["title:string"]), ["posts"]);
        assert_eq!(destroyed_names("scheduler", None, &[]), [None]);
    }

    #[cfg(loco_db)]
    #[test]
    fn commands_take_their_rails_spelling() {
        let split = |args: &str| {
            spelling::split_command(&Cli::command(), args.split(' ').map(Into::into))
                .into_iter()
                .map(|arg| arg.into_string().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        };
        for (typed, ours) in [
            ("loco db:migrate", "loco db migrate"),
            ("loco db:schema:load", "loco db schema load"),
            (
                "loco -e test db:fixtures:load",
                "loco -e test db fixtures load",
            ),
            (
                "loco --environment test jobs:list",
                "loco --environment test jobs list",
            ),
            (
                "loco --json db:rollback STEP=2",
                "loco --json db rollback 2",
            ),
            ("loco db:migrate:status", "loco db status"),
            ("loco db:migrate:redo STEP=3", "loco db redo 3"),
            ("loco db:seed:replant", "loco db seed --reset"),
            ("loco db:setup", "loco db prepare"),
            ("loco db:migrate VERSION=1", "loco db migrate --to=1"),
            (
                "loco db:migrate:up VERSION=2024_01_01_000001",
                "loco db migrate --up 2024_01_01_000001",
            ),
            ("loco db:migrate:down VERSION=1", "loco db migrate --down 1"),
            ("loco db:migrate:reset", "loco db reset --no-seed"),
            ("loco db:forward STEP=2", "loco db forward 2"),
            ("loco db:truncate_all", "loco db truncate"),
            ("loco db:version", "loco db version"),
            (
                "loco db:abort_if_pending_migrations",
                "loco db abort-if-pending-migrations",
            ),
            (
                "loco credentials:fetch smtp.password",
                "loco credentials fetch smtp.password",
            ),
            ("loco generate:model post", "loco generate model post"),
        ] {
            assert_eq!(split(typed), ours);
            assert!(
                Cli::try_parse_from(split(typed).split(' ')).is_ok(),
                "{typed} does not parse"
            );
        }
        // Only the command is split: names and fields keep their colons.
        for same in [
            "loco task posts:publish id:1",
            "loco posts:publish",
            "loco generate model post title:string",
            "loco -edb:migrate version",
        ] {
            assert_eq!(split(same), same);
        }
        let parse = |args: &str| Cli::try_parse_from(args.split(' ')).unwrap().command;
        for start in ["loco server", "loco s"] {
            assert!(matches!(parse(start), Commands::Start { .. }));
        }
        assert!(matches!(parse("loco g task x"), Commands::Generate { .. }));
        assert!(matches!(
            parse("loco d model post title:string"),
            Commands::Destroy { force: false, .. }
        ));
    }

    #[cfg(loco_db)]
    #[test]
    fn db_commands_take_their_rails_names() {
        assert!(matches!(
            db_command(&["loco", "db", "rollback"]),
            RunDbCommand::Down(None)
        ));
        assert!(matches!(
            db_command(&["loco", "db", "rollback", "3"]),
            RunDbCommand::Down(Some(3))
        ));
        assert!(matches!(
            db_command(&["loco", "db", "prepare"]),
            RunDbCommand::Prepare
        ));
        assert!(matches!(
            db_command(&["loco", "db", "schema"]),
            RunDbCommand::Schema
        ));
        assert!(matches!(
            db_command(&["loco", "db", "schema", "dump"]),
            RunDbCommand::Schema
        ));
        assert!(matches!(
            db_command(&["loco", "db", "schema", "load"]),
            RunDbCommand::SchemaLoad
        ));
        match db_command(&["loco", "db", "fixtures", "load"]) {
            RunDbCommand::FixturesLoad(from) => assert_eq!(from, PathBuf::from("tests/fixtures")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            db_command(&["loco", "db", "migrations", "import"]),
            RunDbCommand::MigrationsImport { dry_run: false }
        ));
        let drop = Cli::try_parse_from(["loco", "db", "drop"]).expect("parses");
        assert!(matches!(
            drop.command,
            Commands::Db {
                command: DbCommands::Drop,
                ..
            }
        ));
    }

    #[cfg(all(feature = "console", loco_db))]
    #[rstest]
    #[case::eval(&["loco", "eval", "1"], false)]
    #[case::eval_write(&["loco", "eval", "1", "--write"], true)]
    #[case::console(&["loco", "console"], false)]
    #[case::console_write(&["loco", "console", "--write"], true)]
    #[case::runner(&["loco", "runner", "script.rs"], true)]
    fn console_writes_need_the_flag(#[case] args: &[&str], #[case] writes: bool) {
        let cli = Cli::try_parse_from(args).expect("parses");
        assert_eq!(matches!(cli.command.effect(), Effect::Changes(_)), writes);
    }

    #[cfg(loco_db)]
    #[rstest]
    #[case::create("create", true)]
    #[case::prepare("prepare", true)]
    #[case::drop("drop", true)]
    #[case::rollback("rollback", true)]
    #[case::schema_load("schema load", true)]
    #[case::fixtures("fixtures load", true)]
    #[case::schema_dump("schema dump", false)]
    #[case::status("status", false)]
    #[case::migrations_import("migrations import", true)]
    #[case::migrations_import_dry_run("migrations import --dry-run", false)]
    fn database_writes_need_the_flag(#[case] command: &str, #[case] writes: bool) {
        let args = ["loco", "db"].into_iter().chain(command.split(' '));
        let cli = Cli::try_parse_from(args).expect("parses");
        assert_eq!(matches!(cli.command.effect(), Effect::Changes(_)), writes);
    }

    #[cfg(loco_db)]
    #[rstest]
    #[case::after(&["loco", "db", "migrate", "--verbose"], true)]
    #[case::before(&["loco", "db", "-v", "migrate"], true)]
    #[case::absent(&["loco", "db", "migrate"], false)]
    fn db_verbose_flag_parses_in_either_position(#[case] args: &[&str], #[case] want: bool) {
        let cli = Cli::try_parse_from(args).expect("parses");
        match cli.command {
            Commands::Db { verbose, .. } => assert_eq!(verbose, want),
            _ => panic!("expected db"),
        }
    }

    #[test]
    fn purge_without_status_never_targets_unfinished_jobs() {
        let statuses = default_purge_statuses();
        assert!(!statuses.contains(&JobStatus::Queued));
        assert!(!statuses.contains(&JobStatus::Processing));
        assert_eq!(statuses.len(), 3);
    }

    #[rstest]
    #[case::default(false, false, None, false, StartMode::ServerOnly)]
    #[case::all(true, false, None, false, StartMode::All)]
    #[case::server_and_worker(false, true, None, false, StartMode::ServerAndWorker)]
    #[case::server_worker_scheduler(false, true, None, true, StartMode::All)]
    #[case::scheduler(false, false, None, true, StartMode::ServerAndScheduler)]
    #[case::worker(false, false, Some(vec![]), false, StartMode::WorkerOnly { tags: vec![] })]
    #[case::worker_and_scheduler(
        false, false, Some(vec!["mail".to_string()]), true,
        StartMode::WorkerAndScheduler { tags: vec!["mail".to_string()] }
    )]
    // `--all` outranks every other combination.
    #[case::all_wins(true, true, Some(vec![]), true, StartMode::All)]
    fn start_flags_pick_a_mode(
        #[case] all: bool,
        #[case] server_and_worker: bool,
        #[case] worker: Option<Vec<String>>,
        #[case] scheduler: bool,
        #[case] expected: StartMode,
    ) {
        assert_eq!(
            start_mode_from_flags(all, server_and_worker, worker, scheduler),
            expected
        );
    }

    /// The record is written before the app starts, which is what reads the
    /// names of its encrypted columns otherwise. In a process of its own, for
    /// the environment and the output.
    #[cfg(loco_db)]
    #[test]
    fn an_encrypted_column_is_not_in_the_audit_record() {
        const CHILD: &str = "LOCO_TEST_RECORDS_A_WRITE";
        struct App;
        impl Hooks for App {
            fn app_name() -> &'static str {
                "encrypted_column"
            }
            fn migrations() -> crate::orm::migrate::Migrations {
                crate::orm::migrate::Migrations::new().__encrypted_columns(&["diary"])
            }
            fn routes(_routes: &mut crate::controller::RouteSet) {}
        }
        if std::env::var_os(CHILD).is_some() {
            let config = crate::tests_cfg::config::test_config();
            let hooks = crate::app::object::hooks_of::<App>();
            let code = "sql(\"UPDATE patients SET diary = 'canary'\")";
            for (command, code) in [
                ("task patient:create diary:canary", None),
                ("eval", Some(code)),
            ] {
                let audit = require_write(command, true, &Environment::Production).unwrap();
                record(audit.as_ref(), hooks, &config, code).unwrap();
            }
            return;
        }
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let file = dir.root.join("audit.jsonl");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("cli::tests::an_encrypted_column_is_not_in_the_audit_record")
            .env(CHILD, "1")
            .env(crate::env_vars::ACTOR, "ada")
            .env(crate::env_vars::AUDIT_LOG, &file)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        let records = std::fs::read_to_string(&file).unwrap();
        assert_eq!(records.lines().count(), 2, "{records}");
        assert_eq!(records.matches("[FILTERED]").count(), 2, "{records}");
        assert!(stderr.contains("audit: actor="), "{stderr}");
        for said in [records.as_str(), &stderr] {
            assert!(!said.contains("canary"), "{said}");
        }
    }

    #[cfg(loco_db)]
    /// `start` makes a context to set up the logger with, and the server makes
    /// its own: the first one's pool must not stay open next to the second's.
    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_server_keeps_one_context() {
        use std::sync::{Mutex, Weak};

        use crate::{app::SharedStore, boot::ServeParams, controller::RouteSet};

        static MADE: Mutex<Vec<Weak<SharedStore>>> = Mutex::new(Vec::new());
        static KEPT: Mutex<Option<usize>> = Mutex::new(None);

        struct App;
        impl Hooks for App {
            fn app_name() -> &'static str {
                "one_context"
            }
            async fn load_config(_environment: &Environment) -> crate::Result<Config> {
                let mut config = crate::tests_cfg::config::test_config();
                config.database.uri = "sqlite::memory:".to_string();
                Ok(config)
            }
            fn init_logger(_ctx: &AppContext) -> crate::Result<bool> {
                Ok(true)
            }
            async fn after_context(ctx: AppContext) -> crate::Result<AppContext> {
                MADE.lock()
                    .unwrap()
                    .push(std::sync::Arc::downgrade(&ctx.shared_store));
                Ok(ctx)
            }
            fn routes(_routes: &mut RouteSet) {}
            async fn serve(
                _app: axum::Router,
                _ctx: &AppContext,
                _params: &ServeParams,
            ) -> crate::Result<()> {
                let kept = MADE.lock().unwrap();
                *KEPT.lock().unwrap() = Some(kept.iter().filter_map(Weak::upgrade).count());
                // A `start` that ends well may end the process, and the other tests with it.
                Err(crate::Error::string("served"))
            }
        }

        let cli = Cli::try_parse_from(["loco", "start", "--no-banner", "-e", "test"]).unwrap();
        assert!(
            Box::pin(main_with(crate::app::object::hooks_of::<App>(), cli))
                .await
                .is_err()
        );
        assert_eq!(*KEPT.lock().unwrap(), Some(1));
    }

    #[cfg(all(debug_assertions, loco_db))]
    #[test]
    fn a_field_is_a_name_and_a_type() {
        let field = |s: &str| parse_field(s).unwrap();
        assert_eq!(
            field("award:references:prize_id"),
            ("award".to_string(), "references:prize_id".to_string())
        );
        // As in Rails, the type may be left out.
        assert_eq!(field("name"), ("name".to_string(), String::new()));
        assert!(parse_field(":string").unwrap_err().contains("name:type"));
    }

    #[test]
    fn task_takes_raw_trailing_args() {
        let cli = Cli::try_parse_from([
            "loco",
            "task",
            "import",
            "a.txt",
            "b.txt",
            "mode:fast",
            "--dry-run",
            "-x",
        ])
        .expect("raw args parse");
        let Commands::Task { name, params } = cli.command else {
            panic!("expected task command")
        };
        assert_eq!(name.as_deref(), Some("import"));
        assert_eq!(params, ["a.txt", "b.txt", "mode:fast", "--dry-run", "-x"]);
    }

    #[test]
    fn task_without_args_still_parses() {
        let cli = Cli::try_parse_from(["loco", "task", "seed_data"]).unwrap();
        let Commands::Task { params, .. } = cli.command else {
            panic!("expected task command")
        };
        assert!(params.is_empty());
    }

    #[test]
    fn routes_with_errors_fail() {
        async fn show() -> crate::Result<axum::response::Response> {
            crate::controller::format::empty()
        }
        let mut routes = crate::controller::routing::RouteSet::new();
        routes.get("/a", show).name("a");
        assert!(route_errors(&routes.check()).is_ok());
        routes.get("/b", show).name("a");
        let err = route_errors(&routes.check()).unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.exit),
            ("route_errors", output::ExitCode::Error)
        );
        assert!(err.message.contains("the name `a` is taken twice"));
        assert!(err.message.contains(".name("), "{}", err.message);
    }

    #[cfg(loco_db)]
    #[test]
    fn a_command_behind_a_feature_that_is_off_names_it() {
        for command in ["console", "eval", "runner"] {
            let err = missing_feature(command, false).expect("the feature is off");
            assert!(err.message.contains(command), "{}", err.message);
            assert!(err.hint.unwrap().contains("--features console"));
            assert!(missing_feature(command, true).is_none());
        }
        assert!(missing_feature("consoel", false).is_none());
    }

    #[test]
    fn removed_flags_are_usage_errors() {
        for args in [
            &["loco", "doctor", "--production"][..],
            &["loco", "generate", "controller", "posts", "--api"],
            &["loco", "generate", "controller", "posts", "--auth"],
            &["loco", "generate", "scaffold", "post", "--html"],
        ] {
            let err = Cli::try_parse_from(args).err().expect("the flag is gone");
            assert_eq!(err.exit_code(), 2, "{args:?}");
        }
    }

    // ---- the CLI output contract (see `cli::output`) -------------------

    fn cli_leaves() -> Vec<String> {
        schema::leaves(&Cli::command())
            .into_iter()
            .map(|(path, _)| path)
            .collect()
    }

    /// Every command says what it prints: a new command without a `Spec` in
    /// `cli/schema.rs` fails here, and so does a `Spec` for a command that
    /// no longer exists.
    #[test]
    fn every_command_has_a_spec_and_every_spec_a_command() {
        let leaves = cli_leaves();
        assert!(leaves.len() > 20, "{leaves:?}");
        for path in &leaves {
            assert!(
                schema::find(path).is_some(),
                "`cargo loco {path}` has no output spec: add one to src/cli/schema.rs"
            );
        }
        for spec in schema::SPECS {
            let family = spec.path.strip_suffix(" *");
            let used = leaves.iter().any(|leaf| match family {
                Some(f) => leaf.split(' ').next() == Some(f),
                None => leaf == spec.path,
            });
            assert!(used, "spec `{}` matches no command", spec.path);
        }
    }

    /// What every command does, from a sample of how it is typed. A new
    /// command fails here until it is listed: `writes` for one that changes
    /// data, the queue or credentials, which production asks `--write` for.
    #[cfg(all(loco_db, feature = "console", debug_assertions))]
    #[test]
    fn every_command_says_what_it_changes() {
        let samples = "
            reads   version
            reads   help
            reads   routes
            reads   middleware
            reads   doctor
            reads   describe
            reads   logs
            reads   config show
            reads   credentials show
            reads   credentials fetch smtp.password
            writes  credentials edit
            app     start
            app     watch
            app     scheduler
            reads   scheduler --list
            writes  scheduler --config a.yaml
            reads   scheduler --config a.yaml --list
            reads   task
            writes  task prune
            files   skills
            reads   skills --check
            files   app update
            files   generate *
            files   destroy scaffold post
            reads   console
            reads   console --sandbox
            reads   console --read-only
            writes  console --write
            reads   dbconsole
            writes  dbconsole --write
            app     test
            app     test --release
            reads   eval 1
            writes  eval 1 --write
            writes  runner script.rs
            reads   db status
            writes  db create
            writes  db prepare
            writes  db drop
            reads   db version
            reads   db abort-if-pending-migrations
            writes  db migrate
            writes  db migrate --to 0
            writes  db migrate --up 1
            writes  db migrate --down 1
            writes  db forward
            writes  db rollback
            writes  db redo
            writes  db reset
            writes  db reset --no-seed
            writes  db truncate
            writes  db seed
            writes  db seed --reset
            files   db seed --dump
            files   db schema
            files   db schema dump
            writes  db schema load
            writes  db fixtures load
            writes  db migrations import
            reads   db migrations import --dry-run
            writes  db migrations repair
            reads   jobs list
            reads   jobs show 1
            files   jobs dump
            writes  jobs cancel --name a
            writes  jobs tidy
            writes  jobs purge
            writes  jobs purge --dump out
            writes  jobs import --file a.yaml
            writes  jobs retry --id 1
            writes  jobs requeue
        ";
        let samples: Vec<(&str, &str)> = samples
            .lines()
            .filter_map(|line| line.trim().split_once(' '))
            .map(|(effect, command)| (effect, command.trim()))
            .collect();
        for leaf in cli_leaves() {
            assert!(
                samples.iter().any(|(_, command)| {
                    command.strip_suffix('*').map_or_else(
                        || *command == leaf || command.starts_with(&format!("{leaf} ")),
                        |family| leaf.starts_with(family),
                    )
                }),
                "add `cargo loco {leaf}` here with what it does"
            );
        }
        for (expected, command) in samples {
            let command = command.replace('*', "task a");
            let args = ["loco"].into_iter().chain(command.split(' '));
            let cli = Cli::try_parse_from(args).unwrap_or_else(|e| panic!("{command}: {e}"));
            let effect = match cli.command.effect() {
                Effect::Reads => "reads",
                Effect::WritesFiles => "files",
                Effect::RunsApp => "app",
                Effect::Changes(name) => {
                    assert!(command.starts_with(&name), "{command}: {name}");
                    "writes"
                }
            };
            assert_eq!(effect, expected, "{command}");
        }
    }

    #[test]
    fn a_task_takes_write_after_its_name() {
        let parse =
            || Cli::try_parse_from(["loco", "task", "prune", "a:b", "--write"]).expect("parses");
        let typed = || vec!["task".to_string(), "prune".to_string()];
        let mut cli = parse();
        let error = gate(&mut cli, &Environment::Production, typed());
        // Nothing names the actor here, so the flag was seen and that is next.
        if crate::env_vars::var(crate::env_vars::ACTOR).is_none() {
            assert_eq!(error.unwrap_err().code, "actor_required");
        }
        let Commands::Task { params, .. } = cli.command else {
            panic!("a task");
        };
        assert_eq!(params, ["a:b"]);
    }

    /// In production they start the app held to reading, unless `--write` was allowed.
    #[test]
    fn a_command_that_only_reads_starts_the_app_read_only() {
        let parse = |args: &str| {
            let words = std::iter::once("loco").chain(args.split(' '));
            Cli::try_parse_from(words).expect("parses")
        };
        for (args, reads) in [
            ("doctor", true),
            ("middleware", true),
            ("task", true),
            ("jobs list", true),
            ("jobs dump", true),
            #[cfg(loco_db)]
            ("db status", true),
            #[cfg(loco_db)]
            ("db version", true),
            #[cfg(loco_db)]
            ("db schema dump", true),
            #[cfg(loco_db)]
            ("db seed --dump", true),
            #[cfg(loco_db)]
            ("db seed", false),
            #[cfg(loco_db)]
            ("db migrate", false),
            ("task prune", false),
            ("jobs purge", false),
            ("start", false),
            ("scheduler", false),
            // These do not start it.
            ("routes", false),
            ("scheduler --list", false),
            ("config show", false),
        ] {
            let command = parse(args).command;
            let held =
                |production, allowed| session_mode(&command, production, allowed) == Mode::ReadOnly;
            assert_eq!(held(true, false), reads, "{args}");
            assert!(!held(true, true), "{args} --write");
            assert!(!held(false, false), "{args} in development");

            let mut cli = parse(&format!("{args} --write"));
            let gated = gate(&mut cli, &Environment::Production, vec![args.to_string()]);
            let refused = gated.err().map(|err| err.code);
            if reads && crate::env_vars::var(crate::env_vars::ACTOR).is_none() {
                assert_eq!(refused.as_deref(), Some("actor_required"), "{args} --write");
            }
        }
    }

    /// The task would get it, and run in development.
    #[test]
    fn an_environment_after_a_task_is_refused() {
        for (args, refused) in [
            (&["a:b", "-e", "production"][..], true),
            (&["a:b", "--environment", "staging"], true),
            (&["a:b", "--environment=staging"], true),
            (&["a:b", "-e", "s/a/b/"], false),
            (&["environment:x"], false),
        ] {
            let words = ["loco", "task", "prune"].iter().chain(args);
            let mut cli = Cli::try_parse_from(words).expect("parses");
            let result = gate(&mut cli, &Environment::Development, Vec::new());
            assert_eq!(result.is_err(), refused, "{args:?}");
            if let Err(error) = result {
                assert_eq!(error.code, "misplaced_environment");
            }
        }
        let mut cli = Cli::try_parse_from(["loco", "-e", "production", "task", "prune"]).unwrap();
        assert_eq!(cli.environment.as_deref(), Some("production"));
        assert!(gate(&mut cli, &Environment::Development, Vec::new()).is_ok());
    }

    /// `--json` and `--yes` work on every command, and `--environment` is
    /// global: they are declared once, globally, and clap carries them down.
    #[test]
    fn every_command_takes_json_yes_and_environment() {
        let root = Cli::command();
        for flag in ["json", "yes", "environment"] {
            let arg = root
                .get_arguments()
                .find(|a| a.get_long() == Some(flag))
                .unwrap_or_else(|| panic!("no --{flag}"));
            assert!(arg.is_global_set(), "--{flag} must be global");
        }
        for (path, _) in schema::leaves(&root) {
            let args: Vec<&str> = path.split(' ').collect();
            let mut argv = vec!["loco"];
            argv.extend(&args);
            argv.extend(["--json", "--yes"]);
            // Required arguments are missing, so a parse error is expected;
            // an *unknown flag* error is not.
            if let Err(err) = Cli::try_parse_from(&argv) {
                let message = err.to_string();
                assert!(
                    !message.contains("unexpected argument '--json'")
                        && !message.contains("unexpected argument '--yes'"),
                    "`{path}` rejects --json/--yes: {message}"
                );
            }
        }
    }

    /// Only a command that declares itself interactive may prompt, and it
    /// must name how to run without a terminal; a streaming command prints
    /// no object, so it has no fields.
    #[test]
    fn specs_are_consistent() {
        for spec in schema::SPECS {
            if spec.interactive {
                assert!(
                    spec.non_interactive.is_some(),
                    "{} has no escape",
                    spec.path
                );
            } else {
                assert!(spec.non_interactive.is_none(), "{}", spec.path);
            }
            if spec.streaming {
                assert!(spec.fields.is_empty(), "{}", spec.path);
            }
            for (name, ty) in spec.fields {
                assert!(*name != "ok", "{}: `ok` is implied", spec.path);
                assert!(
                    ["string", "boolean", "array", "object", "number", "any"].contains(ty),
                    "{}.{name}: {ty}",
                    spec.path
                );
            }
        }
        let codes: Vec<u8> = schema::exit_codes().iter().map(|c| c.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4]);
    }

    /// `help --json` lists every command with its arguments and schema.
    #[test]
    fn help_json_lists_every_command() {
        let doc = schema::document(&Cli::command(), "test", "");
        let listed: Vec<String> = doc["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(listed, cli_leaves());
        for cmd in doc["commands"].as_array().unwrap() {
            assert!(cmd["output"].is_object(), "{cmd}");
            assert!(cmd["args"].is_array());
        }
        #[cfg(loco_db)]
        {
            let migrate = doc["commands"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["name"] == "db seed")
                .unwrap();
            let args: Vec<&str> = migrate["args"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|a| a["long"].as_str())
                .collect();
            assert!(
                args.contains(&"reset") && args.contains(&"from"),
                "{args:?}"
            );
            assert!(doc["global_args"].as_array().unwrap().len() >= 3);
        }
    }

    /// The arguments that `--help` prints, each with its default and whether it is needed.
    fn printed_arguments(help: &str) -> std::collections::BTreeMap<String, (Vec<String>, bool)> {
        let name = regex::Regex::new(r"^ {2,6}(?:-\w, )?--([\w-]+)|^ {2}([<\[])([A-Z_]+)[>\]]")
            .expect("a pattern");
        let default = regex::Regex::new(r"\[default: ([^\]]*)\]").expect("a pattern");
        let mut found = std::collections::BTreeMap::new();
        let mut last: Option<String> = None;
        for line in help.lines().skip_while(|line| !line.starts_with("Usage:")) {
            // The headings of the sections, and the examples below them.
            if !line.is_empty() && !line.starts_with(' ') {
                last = None;
            }
            if let Some(name) = name.captures(line) {
                let (arg, needed) = name.get(1).map_or_else(
                    || (name[3].to_lowercase(), &name[2] == "<"),
                    |long| (long.as_str().to_string(), false),
                );
                found.insert(arg.clone(), (Vec::new(), needed));
                last = Some(arg);
            }
            if let Some((defaults, _)) = last.as_ref().and_then(|last| found.get_mut(last)) {
                defaults.extend(
                    default
                        .captures_iter(line)
                        .map(|found| found[1].to_string()),
                );
            }
        }
        found.remove("help");
        found.remove("version");
        found
    }

    /// `help --json` names the arguments that `--help` does, with the same defaults.
    #[test]
    fn help_as_json_has_the_arguments_of_help() {
        let root = Cli::command();
        let mut built = Cli::command();
        built.build();
        let doc = schema::document(&root, "1.0.0", "");
        for command in doc["commands"].as_array().unwrap() {
            let path = command["name"].as_str().unwrap();
            let mut cmd = &built;
            for name in path.split(' ') {
                cmd = cmd.find_subcommand(name).unwrap();
            }
            let help = cmd.clone().render_long_help().to_string();
            let as_json: std::collections::BTreeMap<_, _> = doc["global_args"]
                .as_array()
                .unwrap()
                .iter()
                .chain(command["args"].as_array().unwrap())
                .map(|arg| {
                    let defaults: Vec<String> =
                        serde_json::from_value(arg["default"].clone()).unwrap();
                    let named = arg["positional"] == true;
                    let name = if named {
                        arg["value_name"][0]
                            .as_str()
                            .unwrap_or_else(|| arg["name"].as_str().unwrap())
                            .to_lowercase()
                    } else {
                        arg["long"].as_str().unwrap().to_string()
                    };
                    let defaults = if arg["takes_value"] == true {
                        defaults
                    } else {
                        vec![]
                    };
                    (name, (defaults, named && arg["required"] == true))
                })
                .collect();
            assert_eq!(as_json, printed_arguments(&help), "{path}:\n{help}");
        }
    }

    /// Whatever fails, the report has a code of its own and a next step.
    #[test]
    fn every_error_gets_a_code_and_a_hint() {
        let command = ["db".to_string(), "abort-if-pending-migrations".to_string()];
        let complete = |err: Error| failure::complete(err.into(), &command);
        let plain = complete(Error::string("boom"));
        assert_eq!(plain.code, "db_abort_if_pending_migrations_failed");
        assert!(plain.hint.unwrap().contains("db status"));
        for err in [
            Error::string("boom"),
            Error::Argument("no".into()),
            Error::Worker("gone".into()),
            Error::from(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
            Error::from(std::io::Error::other("odd")),
            Error::string("boom").bt(),
            Error::InternalServerError,
        ]
        .map(CliError::from)
        {
            for command in [&command[..], &[]] {
                let err = failure::complete(err.clone(), command);
                assert_ne!(err.code, "error");
                assert!(err.hint.is_some_and(|hint| !hint.is_empty()));
            }
        }
        // A task names its own.
        let own = CliError::usage("bad_date", "no date").hint("2024-01-31");
        assert_eq!(CliError::from(Error::wrap(own.clone())), own);
    }

    #[test]
    fn error_codes_are_snake_case() {
        for err in [
            CliError::from(Error::TaskNotFound("x".into())),
            CliError::from(Error::string("boom")),
            CliError::from(Error::NeedsConfirmation("q".into())),
            CliError::needs_confirmation("q"),
        ] {
            let pattern_ok = err
                .code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            assert!(pattern_ok && !err.message.is_empty(), "{err:?}");
        }
    }
}
