//! # Task Management Module
//!
//! This module defines the task management framework used to manage and execute
//! tasks in a web server application.
use std::collections::BTreeMap;

use std::{future::Future, io::IsTerminal, pin::Pin};

use crate::{app::AppContext, errors::Error, Result};

/// Struct representing a collection of task arguments.
///
/// A task sees its command line two ways. Pick one per task:
///
/// * [`Vars::cli_arg`] / [`Vars::cli`]: the `key:value` tokens, parsed for you.
/// * [`Vars::args`]: every token, verbatim and in order. Feed it to `clap`, or
///   use it as a file list (`cargo loco task import *.csv`).
///
/// A token such as `C:\data.csv` contains a colon, so it shows up in `cli` as
/// well as in `args()`. Tasks that take free-form arguments should read only
/// `args()`.
#[derive(Default)]
#[non_exhaustive]
pub struct Vars {
    /// The `key:value` cli arguments.
    pub cli: BTreeMap<String, String>,
    args: Vec<String>,
    pub(crate) consent: Consent,
}

/// An argument named like a secret (`password:..`) does not show its value.
impl std::fmt::Debug for Vars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let secret = |key: &str| crate::credentials::secret_key(key);
        let cli: BTreeMap<&str, &str> = self
            .cli
            .iter()
            .map(|(key, value)| (key.as_str(), if secret(key) { "[secret]" } else { value }))
            .collect();
        let args: Vec<String> = self
            .args
            .iter()
            .map(|arg| match arg.split_once(':') {
                Some((key, _)) if secret(key) => format!("{key}:[secret]"),
                _ => arg.clone(),
            })
            .collect();
        f.debug_struct("Vars")
            .field("cli", &cli)
            .field("args", &args)
            .finish_non_exhaustive()
    }
}

/// The secret on a line of standard input. Spaces belong to it; the line's end does not.
fn secret_line(key: &str, line: &str) -> Result<String> {
    let secret = line.trim_end_matches(['\n', '\r']);
    if secret.is_empty() {
        return Err(Error::Argument(format!(
            "`{key}:-` found no {key} on standard input"
        )));
    }
    Ok(secret.to_string())
}

/// What [`Vars::confirm`] may do. Only the command line asks: a test or a
/// scheduled run has nobody to answer, even when it has a terminal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Consent {
    #[default]
    NobodyToAsk,
    /// Set by the command line alone.
    #[cfg_attr(not(feature = "cli"), allow(dead_code))]
    Ask,
    /// `--yes` was given.
    Given,
}

impl Vars {
    /// Create [`Vars`] instance from cli arguments.
    ///
    /// # Arguments
    ///
    /// * `key` - A string representing the key.
    /// * `value` - A string representing the value.
    ///
    /// # Example
    ///
    /// ```
    /// use loco_rs::task::Vars;
    ///
    /// let args = vec![("key1".to_string(), "value".to_string())];
    /// let vars = Vars::from_cli_args(args);
    /// ```
    #[must_use]
    pub fn from_cli_args(args: Vec<(String, String)>) -> Self {
        Self {
            args: args.iter().map(|(k, v)| format!("{k}:{v}")).collect(),
            cli: args.into_iter().collect(),
            consent: Consent::default(),
        }
    }

    /// Create [`Vars`] from the raw tokens given after the task name.
    ///
    /// Every token is kept verbatim for [`Vars::args`]. Tokens of the form
    /// `key:value` are additionally available through [`Vars::cli_arg`];
    /// anything else (a glob result, a flag, a path) is not an error.
    ///
    /// # Example
    ///
    /// ```
    /// use loco_rs::task::Vars;
    ///
    /// let vars = Vars::from_args(vec!["a.txt".to_string(), "mode:fast".to_string()]);
    /// assert_eq!(vars.args(), ["a.txt", "mode:fast"]);
    /// assert_eq!(vars.cli_arg("mode").unwrap(), "fast");
    /// ```
    #[must_use]
    pub fn from_args(args: Vec<String>) -> Self {
        let cli = args
            .iter()
            .filter_map(|a| a.split_once(':'))
            .filter(|(k, _)| !k.is_empty())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Self {
            cli,
            args,
            consent: Consent::default(),
        }
    }

    /// Every argument given after the task name, verbatim and in order.
    ///
    /// # Example
    ///
    /// ```
    /// use loco_rs::task::Vars;
    ///
    /// let vars = Vars::from_args(vec!["--dry-run".to_string(), "a.txt".to_string()]);
    /// assert_eq!(vars.args(), ["--dry-run", "a.txt"]);
    /// ```
    #[must_use]
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Retrieves the value associated with the given key from the `cli` list.
    ///
    /// # Errors
    ///
    /// Returns an error if the key does not exist.
    ///
    /// # Example
    ///
    /// ```
    /// use loco_rs::task::Vars;
    ///
    /// let args = vec![("key1".to_string(), "value".to_string())];
    /// let vars = Vars::from_cli_args(args);
    ///
    /// assert!(vars.cli_arg("key1").is_ok());
    /// assert!(vars.cli_arg("not-exists").is_err());
    /// ```
    pub fn cli_arg(&self, key: &str) -> Result<&str> {
        self.cli.get(key).map(String::as_str).ok_or_else(|| {
            Error::Argument(format!(
                "the argument `{key}` is missing: add `{key}:<value>`"
            ))
        })
    }

    /// [`cli_arg`](Self::cli_arg) for a secret: `password:-` reads it from the first line of standard input. The
    /// arguments of a process are in the shell's history, and any user of the machine can list them.
    ///
    /// ```sh
    /// cargo loco task user:create email:ann@example.com password:- < password.txt
    /// ```
    ///
    /// # Errors
    ///
    /// When the key does not exist, or `-` finds nothing to read.
    pub async fn secret_arg(&self, key: &str) -> Result<String> {
        let given = self.cli_arg(key)?;
        if given != "-" {
            return Ok(given.to_string());
        }
        if std::io::stdin().is_terminal() {
            crate::say::say!("{key}:");
        }
        // Read on a blocking thread: stdin blocks until the line is there.
        let line = tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).map(|_| line)
        })
        .await
        .map_err(|err| Error::string(&err.to_string()))??;
        secret_line(key, &line)
    }

    /// Asks `question` before a task does what cannot be undone, and returns
    /// when the answer is yes. `--yes` answers without asking.
    ///
    /// ```rust,ignore (needs an app)
    /// vars.confirm(&format!("Delete {}?", user.email)).await?;
    /// user.destroy().await?;
    /// ```
    ///
    /// # Errors
    ///
    /// - [`Error::NeedsConfirmation`] when nobody can be asked: under `--json`,
    ///   without a terminal, or in a test or a scheduled run. The command
    ///   exits with status 3.
    /// - When the answer is anything but `y` or `yes`.
    pub async fn confirm(&self, question: &str) -> Result<()> {
        self.confirm_here(question).await
    }

    /// Boxed, so that an app does not compile what asking takes.
    fn confirm_here<'a>(
        &'a self,
        question: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        let terminal = !crate::say::json_mode()
            && std::io::stdin().is_terminal()
            && std::io::stdout().is_terminal();
        // Read on a blocking thread: stdin blocks until the user types.
        Box::pin(self.confirm_with(question, terminal, async {
            tokio::task::spawn_blocking(|| {
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).map(|_| line)
            })
            .await
            .map_err(|err| Error::string(&err.to_string()))?
            .map_err(Error::from)
        }))
    }

    async fn confirm_with(
        &self,
        question: &str,
        terminal: bool,
        answer: impl Future<Output = Result<String>> + Send,
    ) -> Result<()> {
        if self.consent == Consent::Given {
            return Ok(());
        }
        if self.consent == Consent::NobodyToAsk || !terminal {
            return Err(Error::NeedsConfirmation(question.to_string()));
        }
        crate::say::say!("{question} [y/N]");
        match answer.await?.trim().to_lowercase().as_str() {
            "y" | "yes" => Ok(()),
            _ => Err(Error::coded(
                "not_confirmed",
                "not confirmed, so nothing was done",
                "answer `y`, or pass --yes",
            )),
        }
    }
}

/// Information about a task, including its name and details.
#[allow(clippy::module_name_repetitions)]
#[derive(Debug)]
pub struct TaskInfo {
    pub name: String,
    pub detail: String,
}

/// A trait defining the behavior of a task.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Task`",
    label = "this type must implement `Task`",
    note = "generate one with `cargo loco generate task <name>`, then register it in `Hooks::tasks`"
)]
pub trait Task: Send + Sync {
    /// Get information about the task.
    fn task(&self) -> TaskInfo;
    /// Execute the task with the provided application context and variables.
    fn run(&self, app_context: &AppContext, vars: &Vars)
        -> impl Future<Output = Result<()>> + Send;
}

/// What the registry stores: [`Task`] with its future boxed, so tasks of
/// different types share one map.
trait DynTask: Send + Sync {
    fn info(&self) -> TaskInfo;
    fn run_boxed<'a>(
        &'a self,
        app_context: &'a AppContext,
        vars: &'a Vars,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

impl<T: Task> DynTask for T {
    fn info(&self) -> TaskInfo {
        self.task()
    }

    fn run_boxed<'a>(
        &'a self,
        app_context: &'a AppContext,
        vars: &'a Vars,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(self.run(app_context, vars))
    }
}

/// Managing and running tasks.
#[derive(Default)]
pub struct Tasks {
    registry: BTreeMap<String, Box<dyn DynTask>>,
}

impl Tasks {
    /// List all registered tasks with their information.
    #[must_use]
    pub fn list(&self) -> Vec<TaskInfo> {
        self.registry.values().map(|t| t.info()).collect::<Vec<_>>()
    }

    /// List of all tasks names
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.registry
            .values()
            .map(|t| t.info().name)
            .collect::<Vec<_>>()
    }

    /// Run a registered task by name with provided variables
    ///
    /// The task runs on `app_context`'s database.
    ///
    /// # Errors
    ///
    /// Returns a [`Result`] if an task finished with error. mostly if the given
    /// task is not found or an error to run the task.s
    pub async fn run(&self, app_context: &AppContext, task: &str, vars: &Vars) -> Result<()> {
        let task = self
            .registry
            .get(task)
            .ok_or_else(|| Error::TaskNotFound(task.to_string()))?;
        app_context
            .job_scope(|| task.run_boxed(app_context, vars))
            .await
    }

    /// Register a new task to the registry.
    pub fn register(&mut self, task: impl Task + 'static) {
        crate::doctor::record_task(std::any::type_name_of_val(&task));
        let name = task.task().name;
        self.registry.insert(name, Box::new(task));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_cfg;

    #[test]
    fn debug_shows_no_secret_argument() {
        let args = ["email:a@b.c", "password:hunter2", "plain"];
        let vars = Vars::from_args(args.map(String::from).to_vec());
        let shown = format!("{vars:?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(
            shown.contains("a@b.c") && shown.contains("plain"),
            "{shown}"
        );
        assert!(shown.contains("password:[secret]"), "{shown}");
    }

    #[tokio::test]
    async fn a_secret_argument_is_the_value_or_a_line_of_input() {
        let vars = Vars::from_args(vec!["password:hunter2".to_string()]);
        assert_eq!(vars.secret_arg("password").await.unwrap(), "hunter2");
        assert!(vars.secret_arg("token").await.is_err());
        assert_eq!(
            secret_line("password", " two words \r\n").unwrap(),
            " two words "
        );
        assert!(secret_line("password", "\n").is_err());
        assert!(secret_line("password", "").is_err());
    }

    #[tokio::test]
    async fn test_vars_from_cli_args() {
        let args = vec![
            ("key1".to_string(), "value1".to_string()),
            ("key2".to_string(), "value2".to_string()),
        ];
        let vars = Vars::from_cli_args(args);

        assert_eq!(vars.cli.len(), 2);
        assert_eq!(vars.cli.get("key1"), Some(&"value1".to_string()));
        assert_eq!(vars.cli.get("key2"), Some(&"value2".to_string()));
    }

    #[test]
    fn from_args_is_lenient_and_keeps_everything() {
        let vars = Vars::from_args(
            ["a.txt", "--force", "k:v", "url:http://x:80", ":x"]
                .map(String::from)
                .to_vec(),
        );
        assert_eq!(vars.args().len(), 5);
        assert_eq!(vars.args()[1], "--force");
        assert_eq!(vars.cli.len(), 2);
        assert_eq!(vars.cli_arg("k").unwrap(), "v");
        assert_eq!(vars.cli_arg("url").unwrap(), "http://x:80");
        assert!(vars.cli_arg("a.txt").is_err());
    }

    #[test]
    fn from_cli_args_populates_args() {
        let vars = Vars::from_cli_args(vec![("k".into(), "v".into())]);
        assert_eq!(vars.args(), ["k:v"]);
    }

    #[tokio::test]
    async fn test_vars_cli_arg() {
        let args = vec![("key1".to_string(), "value1".to_string())];
        let vars = Vars::from_cli_args(args);

        assert_eq!(vars.cli_arg("key1").unwrap(), "value1");
        assert!(vars.cli_arg("not-exists").is_err());
    }

    #[tokio::test]
    async fn test_tasks_registry() {
        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::Foo);
        tasks.register(tests_cfg::task::ParseArgs);

        assert_eq!(tasks.names().len(), 2);
        assert!(tasks.names().contains(&"foo".to_string()));
        assert!(tasks.names().contains(&"parse_args".to_string()));
    }

    #[tokio::test]
    async fn test_tasks_list() {
        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::Foo);
        tasks.register(tests_cfg::task::ParseArgs);

        let task_infos = tasks.list();
        assert_eq!(task_infos.len(), 2);

        let names: Vec<String> = task_infos.iter().map(|info| info.name.clone()).collect();
        let details: Vec<String> = task_infos.iter().map(|info| info.detail.clone()).collect();

        assert!(names.contains(&"foo".to_string()));
        assert!(names.contains(&"parse_args".to_string()));
        assert!(details.contains(&"run foo task".to_string()));
        assert!(details.contains(&"Validate the paring args".to_string()));
    }

    /// `--yes` never asks; without it, a task that cannot ask fails, and so
    /// does one whose question is not answered with yes.
    #[tokio::test]
    async fn a_task_asks_unless_yes_is_given() {
        let answer = |text: &'static str| async move { Ok(text.to_string()) };
        let mut vars = Vars::default();
        for (consent, terminal) in [(Consent::Ask, false), (Consent::NobodyToAsk, true)] {
            vars.consent = consent;
            assert!(matches!(
                vars.confirm_with("Delete?", terminal, answer("yes")).await,
                Err(Error::NeedsConfirmation(question)) if question == "Delete?"
            ));
        }
        vars.consent = Consent::Ask;
        assert!(vars
            .confirm_with("Delete?", true, answer("yes\n"))
            .await
            .is_ok());
        assert!(vars
            .confirm_with("Delete?", true, answer("Y\n"))
            .await
            .is_ok());
        for no in ["", "\n", "no\n", "yess\n"] {
            let refused = vars.confirm_with("Delete?", true, answer(no)).await;
            assert!(refused.is_err(), "{no:?}");
        }

        vars.consent = Consent::Given;
        let unasked = async { panic!("asked although --yes was given") };
        assert!(vars.confirm_with("Delete?", true, unasked).await.is_ok());
    }

    #[tokio::test]
    async fn test_tasks_run_success() {
        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::Foo);

        let app_context = tests_cfg::app::get_app_context().await;
        let vars = Vars::default();

        let result = tasks.run(&app_context, "foo", &vars).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_tasks_run_failure() {
        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::ParseArgs);

        let app_context = tests_cfg::app::get_app_context().await;
        let vars = Vars::default();

        // ParseArgs will fail with "invalid args" if app != "loco" or refresh != true
        let result = tasks.run(&app_context, "parse_args", &vars).await;
        assert!(result.is_err());

        if let Err(Error::Message(msg)) = result {
            assert_eq!(msg, "invalid args");
        } else {
            panic!("Expected Error::Message variant");
        }
    }

    #[tokio::test]
    async fn test_tasks_run_with_args() {
        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::ParseArgs);

        let app_context = tests_cfg::app::get_app_context().await;
        let args = vec![
            ("test".to_string(), "true".to_string()),
            ("app".to_string(), "loco".to_string()),
        ];
        let vars = Vars::from_cli_args(args);

        // ParseArgs will succeed when app == "loco" and test == "true"
        let result = tasks.run(&app_context, "parse_args", &vars).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_tasks_run_not_found() {
        let tasks = Tasks::default();
        let app_context = tests_cfg::app::get_app_context().await;
        let vars = Vars::default();

        let result = tasks.run(&app_context, "non_existent_task", &vars).await;
        assert!(result.is_err());

        match result {
            Err(Error::TaskNotFound(task_name)) => {
                assert_eq!(task_name, "non_existent_task");
            }
            _ => panic!("Expected Error::TaskNotFound variant"),
        }
    }

    #[tokio::test]
    async fn test_task_registration_and_override() {
        // Create a custom task that will override Foo
        struct CustomFoo;

        impl Task for CustomFoo {
            fn task(&self) -> TaskInfo {
                TaskInfo {
                    name: "foo".to_string(),
                    detail: "Updated foo task".to_string(),
                }
            }

            async fn run(&self, _app_context: &AppContext, _vars: &Vars) -> Result<()> {
                Ok(())
            }
        }

        let mut tasks = Tasks::default();
        tasks.register(tests_cfg::task::Foo);
        assert_eq!(tasks.names().len(), 1);

        // Register a new task with the same name
        tasks.register(CustomFoo);

        // Should still have only one task (overwritten)
        assert_eq!(tasks.names().len(), 1);

        let task_infos = tasks.list();
        assert_eq!(task_infos[0].detail, "Updated foo task");
    }
}
