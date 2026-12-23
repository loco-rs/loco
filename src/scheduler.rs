//! # Scheduler Module
//! TBD

use std::{
    collections::HashMap,
    fmt, io,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{app::Hooks, environment::Environment, task::Tasks};

mod cron;

static RE_IS_CRON_SYNTAX: OnceLock<Regex> = OnceLock::new();

fn get_re_is_cron_syntax() -> &'static Regex {
    RE_IS_CRON_SYNTAX.get_or_init(|| Regex::new(r"^[\*\d]").unwrap())
}

/// Errors that may occur while operating the scheduler.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("schedulers not configured")]
    Empty,

    #[error("task `{0}` not found")]
    TaskNotFound(String),

    #[error("Scheduler config file not found in path: '{}'", path.display())]
    ConfigNotFound { path: PathBuf, error: io::Error },

    #[error("Invalid scheduler config schema. err: '{}'", error.as_display())]
    InvalidConfigSchema { error: serde_yaml::Error },

    #[error("Invalid cron {cron}. err: '{}'", error.as_display())]
    InvalidCronSyntax { cron: String, error: String },

    #[error(transparent)]
    IO(#[from] std::io::Error),
}

/// Result type used in the module, with a custom error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Configuration structure for the scheduler.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// A list of jobs to be scheduled.
    pub jobs: HashMap<String, Job>,
    /// The default output setting for the jobs.
    #[serde(default)]
    pub output: Output,
}

/// Representing a single job in the scheduler.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    /// The command to run.
    /// In case of task: it should be a task name and also task arguments
    pub run: String,
    #[serde(default)]
    pub shell: bool,
    #[serde(default)]
    pub run_on_start: bool,
    #[serde(rename = "schedule")]
    /// The cron expression defining the job's schedule.
    ///
    /// The format is as follows:
    /// sec   min   hour   day of month   month   day of week   year
    /// * *     *      *              *       *             *
    pub cron: String,
    /// Tags for tagging the job.
    pub tags: Option<Vec<String>>,
    /// Output settings for the job.
    pub output: Option<Output>,
}

impl fmt::Display for Scheduler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "#      job_name       run_on_start      schedule               tags               run"
        )?;

        let mut job_names: Vec<&String> = self.jobs.keys().collect();
        job_names.sort();

        for (index, &job_name) in job_names.iter().enumerate() {
            if let Some(job) = self.jobs.get(job_name) {
                writeln!(
                    f,
                    "{:<6} {:<15} {:<12} {:<22} {:<18} {:?}",
                    index + 1,
                    job_name,
                    job.run_on_start,
                    job.cron,
                    job.tags
                        .as_ref()
                        .map_or_else(|| "-".to_string(), |tags| tags.join(", ")),
                    job.run,
                )?;
            }
        }

        Ok(())
    }
}

/// Representing the scheduler itself.
#[derive(Clone, Debug)]
pub struct Scheduler {
    pub jobs: HashMap<String, Job>,
    binary_path: PathBuf,
    default_output: Output,
    environment: Environment,
}

/// Specification used to filter all scheduler job with the given Spec.
#[derive(Debug)]
pub struct Spec {
    pub name: Option<String>,
    pub tag: Option<String>,
}

/// Enum representing the scheduler job output.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub enum Output {
    /// Silent output, the STDOUT or STDERR of the job will not view out.
    #[serde(rename = "silent")]
    Silent,
    /// The STDOUT or STDERR of the job will view propagated
    #[default]
    #[serde(rename = "stdout")]
    STDOUT,
}

/// Structure representing the job command.
#[derive(Clone, Debug)]
pub struct JobDescription {
    /// The command to execute.
    pub command: String,
    /// The output setting for the job.
    pub output: Output,
    /// The environment in which the job will run.
    pub environment: Environment,
}

impl Job {
    /// Prepares a command description based on the job's configuration.
    ///
    /// [`JobDescription::run`] executes the description through a shell. The
    /// scheduler prepares a separate process to execute native tasks directly.
    #[must_use]
    pub fn prepare_command(
        &self,
        binary_path: &Path,
        default_output: &Output,
        environment: &Environment,
    ) -> JobDescription {
        let command = if self.shell {
            self.run.clone()
        } else {
            [
                binary_path.display().to_string(),
                "task".to_string(),
                self.run.clone(),
            ]
            .join(" ")
        };

        JobDescription {
            command,
            output: self
                .output
                .clone()
                .unwrap_or_else(|| default_output.clone()),
            environment: environment.clone(),
        }
    }

    fn task_arguments(&self) -> io::Result<Vec<String>> {
        shlex::split(&self.run).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid quoting in scheduler task",
            )
        })
    }

    fn prepare_process(
        &self,
        binary_path: &Path,
        environment: &Environment,
    ) -> io::Result<duct::Expression> {
        if self.shell {
            Ok(shell_process(&self.run))
        } else {
            // `--write`: a configured task is meant to run, in production too;
            // the audit record names the scheduler unless `LOCO_ACTOR` does.
            let write = (*environment == Environment::Production).then(|| "--write".to_string());
            let task = duct::cmd(
                binary_path,
                write
                    .into_iter()
                    .chain(std::iter::once("task".to_string()))
                    .chain(self.task_arguments()?),
            );
            Ok(task)
        }
    }
}

impl JobDescription {
    /// Executes this command string through the platform shell.
    ///
    /// Native scheduler jobs use a separate direct process path.
    ///
    /// # Errors
    ///
    /// In addition to all the IO errors possible
    pub fn run(&self) -> io::Result<std::process::Output> {
        tracing::info!(command = &self.command, "execute job command");
        self.run_process(&shell_process(&self.command))
    }

    fn run_process(&self, process: &duct::Expression) -> io::Result<std::process::Output> {
        let mut exec_job = process.env("LOCO_ENV", self.environment.to_string());
        // A shell job may call the app's own commands, which ask for an actor too.
        if needs_actor(crate::env_vars::var(crate::env_vars::ACTOR).as_deref()) {
            exec_job = exec_job.env(crate::env_vars::ACTOR, "scheduler");
        }
        exec_job = match self.output {
            Output::Silent => exec_job.stdout_null().stderr_null(),
            Output::STDOUT => exec_job,
        };

        exec_job.run()
    }
}

/// Whether nothing names who runs the scheduler's production writes.
fn needs_actor(set: Option<&str>) -> bool {
    set.is_none_or(|actor| actor.trim().is_empty())
}

fn shell_process(command: &str) -> duct::Expression {
    // Run the command through the platform shell (previously `duct_sh`).
    if cfg!(windows) {
        duct::cmd!("cmd.exe", "/C", command)
    } else {
        duct::cmd!("/bin/sh", "-c", command)
    }
}

impl Scheduler {
    /// Creates a new scheduler instance from the given configuration file.
    ///
    /// # Errors
    ///
    /// When could not parse the given file content into a [`Config`] struct.
    pub fn from_config<H: Hooks>(config: &Path, environment: &Environment) -> Result<Self> {
        let config_str =
            std::fs::read_to_string(config).map_err(|error| Error::ConfigNotFound {
                path: config.to_path_buf(),
                error,
            })?;

        let config: Config = serde_yaml::from_str(&config_str)
            .map_err(|error| Error::InvalidConfigSchema { error })?;

        Self::new::<H>(&config, environment)
    }

    /// Creates a new scheduler instance from the provided configuration data.
    ///
    /// When creating a new scheduler instance all register task should be
    /// loaded for validate the given configuration.
    ///
    /// # Errors
    ///
    /// When there is not job in the given config
    pub fn new<H: Hooks>(data: &Config, environment: &Environment) -> Result<Self> {
        let mut tasks = Tasks::default();
        H::tasks(&mut tasks);

        let mut jobs = HashMap::new();
        for (job_name, job) in &data.jobs {
            if job.shell {
                jobs.insert(job_name.clone(), job.clone());
            } else {
                let arguments = job.task_arguments()?;
                let task_name = arguments.first().map_or("", String::as_str);
                if tasks.names().iter().any(|name| name.as_str() == task_name) {
                    jobs.insert(job_name.clone(), job.clone());
                } else {
                    return Err(Error::TaskNotFound(task_name.to_string()));
                }
            }
        }

        if jobs.is_empty() {
            return Err(Error::Empty);
        }

        Ok(Self {
            jobs,
            binary_path: std::env::current_exe()?,
            default_output: data.output.clone(),
            environment: environment.clone(),
        })
    }

    /// Filters the scheduler's jobs based on the provided specification.
    #[must_use]
    pub fn by_spec(self, include_jobs: &Spec) -> Self {
        let jobs = self
            .jobs
            .into_iter()
            .filter(|(job_name, job)| {
                if let Some(name) = &include_jobs.name {
                    return name == job_name;
                }

                if let Some(tag) = &include_jobs.tag
                    && let Some(job_tags) = &job.tags
                {
                    return job_tags.contains(tag);
                }

                true
            })
            .collect::<HashMap<String, Job>>();

        Self { jobs, ..self }
    }

    /// Runs the scheduled jobs according to their cron expressions.
    ///
    /// # Errors
    ///
    /// When could not add job to the scheduler
    pub async fn run(self) -> Result<()> {
        let mut tasks = tokio::task::JoinSet::new();

        for (job_name, job) in self.jobs {
            let job_description =
                job.prepare_command(&self.binary_path, &self.default_output, &self.environment);
            // Report exit statuses without including task arguments in process errors.
            let process = job
                .prepare_process(&self.binary_path, &self.environment)?
                .unchecked();
            // What the logs may say about this job: a shell command as written,
            // but only the binary for a native task, whose arguments may carry
            // secrets.
            let logged_command = if job.shell {
                job.run.clone()
            } else {
                format!("{} task", self.binary_path.display())
            };

            let cron_syntax = if get_re_is_cron_syntax().is_match(&job.cron) {
                job.cron.clone()
            } else {
                english_to_cron::str_cron_syntax(&job.cron).map_err(|err| {
                    Error::InvalidCronSyntax {
                        cron: job.cron.clone(),
                        error: err.to_string(),
                    }
                })?
            };
            let cron =
                cron::Cron::parse(&cron_syntax).map_err(|error| Error::InvalidCronSyntax {
                    cron: cron_syntax.clone(),
                    error,
                })?;

            tasks.spawn(async move {
                if job.run_on_start {
                    spawn_job(&job_name, &job_description, &process, &logged_command);
                }
                while let Some(next) = cron.next_after(chrono::Utc::now()) {
                    let wait = (next - chrono::Utc::now()).to_std().unwrap_or_default();
                    tokio::time::sleep(wait).await;
                    spawn_job(&job_name, &job_description, &process, &logged_command);
                }
                tracing::warn!(job_name, "cron has no further occurrences; job stopped");
            });
        }

        crate::boot::shutdown_signal().await;
        tasks.shutdown().await;

        Ok(())
    }
}

/// Starts a run without waiting for it, so a slow run never delays the next
/// tick. `job_description.run()` blocks for the whole child-process lifetime,
/// so it runs off the async runtime's worker threads.
fn spawn_job(
    job_name: &str,
    job_description: &JobDescription,
    process: &duct::Expression,
    logged_command: &str,
) {
    let job_name = job_name.to_string();
    let logged_command = logged_command.to_string();
    let job_description = job_description.clone();
    let process = process.clone();
    tokio::task::spawn_blocking(move || {
        execute_job(
            &job_name,
            Uuid::new_v4(),
            &job_description,
            &process,
            &logged_command,
        );
    });
}

fn execute_job(
    job_name: &str,
    uuid: Uuid,
    job_description: &JobDescription,
    process: &duct::Expression,
    logged_command: &str,
) {
    let task_span = tracing::span!(
        tracing::Level::DEBUG,
        "run_job",
        job_name,
        job_id = ?uuid,
    );
    let start = Instant::now();
    let _guard = task_span.enter();
    tracing::info!(command = logged_command, "execute job command");
    match job_description.run_process(process) {
        Ok(output) if !output.status.success() => {
            tracing::error!(
                duration = ?start.elapsed(),
                status_code = output.status.code(),
                "failed to execute scheduler job in sub process"
            );
        }
        Ok(output) => {
            tracing::debug!(
                duration = ?start.elapsed(),
                status_code = output.status.code(),
                "execute scheduler job finished"
            );
        }
        Err(err) => {
            tracing::error!(
                duration = ?start.elapsed(),
                command = logged_command,
                error = %err,
                "failed to execute scheduler job in sub process"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use insta::assert_debug_snapshot;
    use rstest::rstest;
    #[cfg(loco_db)]
    use tests_cfg::db::AppHook;
    #[cfg(loco_db)]
    use tokio::time::{self, Duration};
    #[cfg(loco_db)]
    use tree_fs::TreeBuilder;

    use super::*;
    #[cfg(loco_db)]
    use crate::tests_cfg;

    #[cfg(loco_db)]
    fn setup_scheduler_config() -> (Scheduler, tree_fs::Tree) {
        let tree = TreeBuilder::default()
            .add_file(
                "scheduler.yaml",
                r#"
jobs:
  print_task:
    run: foo
    schedule: "*/5 * * * * *"
    tags:
      - base
      - echo

  write_to_file:
    run: "echo loco >> ./scheduler.txt"
    shell: true
    schedule: "*/5 * * * * *"
    tags:
      - base
      - write

  run_on_start_task:
    run: "echo \"Does this run on start?\" >> ./run_on_start.txt "
    shell: true
    schedule: "every 24 hours"
    run_on_start: true
    tags:
      - start
"#,
            )
            .create()
            .expect("Failed to create test directory structure");

        let scheduler = Scheduler::from_config::<AppHook>(
            &tree.root.join("scheduler.yaml"),
            &Environment::Development,
        )
        .expect("Failed to create scheduler from config");

        (scheduler, tree)
    }

    #[cfg(loco_db)]
    #[test]
    pub fn can_display_scheduler() {
        let (scheduler, _tree) = setup_scheduler_config();
        assert_debug_snapshot!(format!("{scheduler}"));
    }

    #[cfg(loco_db)]
    #[test]
    pub fn can_load_from_config_local_config() {
        // Succeeds as long as loading the config doesn't panic or error.
        let (_, _tree) = setup_scheduler_config();
    }

    #[cfg(loco_db)]
    #[tokio::test]
    pub async fn can_load_from_env_config() {
        let app_context = tests_cfg::app::get_app_context().await;
        let scheduler = Scheduler::new::<AppHook>(
            &app_context.config.scheduler.unwrap(),
            &Environment::Development,
        );

        assert!(scheduler.is_ok());
    }

    #[cfg(loco_db)]
    #[test]
    pub fn can_load_jobs_by_spec_tag_multiple_jobs() {
        let (scheduler, _tree) = setup_scheduler_config();
        let scheduler = scheduler.by_spec(&Spec {
            name: None,
            tag: Some("base".to_string()),
        });

        assert_eq!(scheduler.jobs.len(), 2);
    }

    #[cfg(loco_db)]
    #[test]
    pub fn can_load_jobs_by_spec_tag_single_jobs() {
        let (scheduler, _tree) = setup_scheduler_config();
        let scheduler = scheduler.by_spec(&Spec {
            name: None,
            tag: Some("echo".to_string()),
        });

        assert_eq!(scheduler.jobs.len(), 1);
        assert!(scheduler.jobs.contains_key("print_task"));
    }

    #[cfg(loco_db)]
    #[test]
    pub fn can_load_jobs_by_spec_with_job_name() {
        let (scheduler, _tree) = setup_scheduler_config();
        let scheduler = scheduler.by_spec(&Spec {
            name: Some("write_to_file".to_string()),
            tag: None,
        });

        assert_eq!(scheduler.jobs.len(), 1);
        assert!(scheduler.jobs.contains_key("write_to_file"));
    }

    #[rstest]
    #[case("shell", "echo loco", true)]
    #[case("task", "foo LOCO_ENV:test SCHEDULER:true", false)]
    pub fn can_prepare_command(#[case] test_name: &str, #[case] run: &str, #[case] shell: bool) {
        let job = Job {
            run: run.to_string(),
            shell,
            run_on_start: false,
            cron: "*/5 * * * * *".to_string(),
            tags: None,
            output: None,
        };

        let prepare_command = job.prepare_command(
            PathBuf::from("[BIN_PATH]").as_path(),
            &Output::STDOUT,
            &Environment::Test,
        );
        assert_debug_snapshot!(
            format!("can_prepare_command_[{test_name}]"),
            prepare_command
        );
    }

    #[cfg(loco_db)]
    #[cfg(unix)]
    #[tokio::test]
    async fn native_task_preserves_arguments_on_start_and_later_ticks() {
        let tree = TreeBuilder::default()
            .drop(true)
            .add_file(
                "probe.rs",
                include_str!("../tests/fixtures/scheduler_probe.rs"),
            )
            .create()
            .unwrap();
        let executable = tree.root.join("application with spaces");
        let compiled = std::process::Command::new("rustc")
            .arg(tree.root.join("probe.rs"))
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let output = tree.root.join("native results");
        let sentinel = tree.root.join("shell-sentinel");
        let (mut scheduler, _config_tree) = setup_scheduler_config();
        scheduler.jobs.retain(|name, _| name == "print_task");
        let job = scheduler.jobs.get_mut("print_task").unwrap();
        job.run = format!(
            "foo '{}' 'two words' '' '$LOCO_ENV' ; touch '{}'",
            output.display(),
            sentinel.display()
        );
        job.run_on_start = true;
        job.cron = "* * * * * *".to_string();
        scheduler.binary_path = executable;
        scheduler.environment = Environment::Test;
        let handle = tokio::spawn(async move { scheduler.run().await });
        let completed = time::timeout(Duration::from_secs(5), async {
            loop {
                if std::fs::read_to_string(&output)
                    .is_ok_and(|contents| contents.lines().count() >= 2)
                {
                    break;
                }
                time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        handle.abort();
        let _ = handle.await;
        assert!(
            completed.is_ok(),
            "native scheduler did not invoke its executable on startup and a later tick"
        );
        let arguments = [
            "two words",
            "",
            "$LOCO_ENV",
            ";",
            "touch",
            sentinel.to_str().unwrap(),
        ];
        let expected = format!("{arguments:?}|test|true");
        let contents = std::fs::read_to_string(output).unwrap();
        assert!(
            contents.lines().all(|line| line == expected),
            "{contents:?} vs {expected:?}"
        );
        assert!(
            !sentinel.exists(),
            "native arguments must not execute shell syntax"
        );
    }

    #[cfg(loco_db)]
    #[test]
    fn native_job_validation_uses_quoted_arguments() {
        let (scheduler, _tree) = setup_scheduler_config();
        let mut config = Config {
            jobs: scheduler.jobs,
            output: Output::STDOUT,
        };
        config.jobs.retain(|name, _| name == "print_task");
        config.jobs.get_mut("print_task").unwrap().run = "'foo' 'value:two words'".to_string();
        assert!(Scheduler::new::<AppHook>(&config, &Environment::Test).is_ok());
        config.jobs.get_mut("print_task").unwrap().run = "foo 'unclosed".to_string();
        assert!(matches!(
            Scheduler::new::<AppHook>(&config, &Environment::Test),
            Err(Error::IO(error)) if error.kind() == io::ErrorKind::InvalidInput
        ));
    }

    #[test]
    fn an_empty_actor_is_no_actor() {
        assert!(needs_actor(None));
        assert!(needs_actor(Some("")));
        assert!(needs_actor(Some(" ")));
        assert!(!needs_actor(Some("ada")));
    }

    /// A shell job may call the app's own commands, which ask for an actor.
    #[cfg(unix)]
    #[test]
    fn a_shell_job_gets_an_actor() {
        let job = Job {
            run: "printf %s \"$LOCO_ACTOR\"".to_string(),
            shell: true,
            run_on_start: false,
            cron: "* * * * * *".to_string(),
            tags: None,
            output: Some(Output::STDOUT),
        };
        let description =
            job.prepare_command(Path::new("unused"), &Output::STDOUT, &Environment::Test);
        let process = job
            .prepare_process(Path::new("unused"), &Environment::Test)
            .unwrap();
        let result = description.run_process(&process.stdout_capture()).unwrap();
        let actor = String::from_utf8(result.stdout).unwrap();
        assert!(!actor.trim().is_empty());
        if needs_actor(crate::env_vars::var(crate::env_vars::ACTOR).as_deref()) {
            assert_eq!(actor, "scheduler");
        }
    }

    #[cfg(unix)]
    #[test]
    fn shell_jobs_retain_output_modes_and_unsuccessful_status() {
        for output in [Output::STDOUT, Output::Silent] {
            let job = Job {
                run: "printf stdout; printf stderr >&2; exit 37".to_string(),
                shell: true,
                run_on_start: false,
                cron: "* * * * * *".to_string(),
                tags: None,
                output: Some(output.clone()),
            };
            let description = job.prepare_command(Path::new("unused"), &output, &Environment::Test);
            let process = job
                .prepare_process(Path::new("unused"), &Environment::Test)
                .unwrap()
                .unchecked();
            let process = if matches!(output, Output::STDOUT) {
                process.stdout_capture().stderr_capture()
            } else {
                process
            };
            let result = description.run_process(&process).unwrap();
            assert_eq!(result.status.code(), Some(37));
            if matches!(output, Output::Silent) {
                assert!(result.stdout.is_empty());
                assert!(result.stderr.is_empty());
            } else {
                assert_eq!(result.stdout, b"stdout");
                assert_eq!(result.stderr, b"stderr");
            }
        }
    }

    #[cfg(loco_db)]
    #[tokio::test]
    pub async fn can_run() {
        let (mut scheduler, _config_tree) = setup_scheduler_config();

        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("scheduler.txt", "")
            .add("scheduler2.txt", "")
            .add("scheduler3.txt", "")
            .create()
            .unwrap();

        assert_eq!(
            std::fs::read_to_string(tree_fs.root.join("scheduler.txt"))
                .unwrap()
                .lines()
                .count(),
            0
        );
        assert_eq!(
            std::fs::read_to_string(tree_fs.root.join("scheduler2.txt"))
                .unwrap()
                .lines()
                .count(),
            0
        );
        assert_eq!(
            std::fs::read_to_string(tree_fs.root.join("scheduler3.txt"))
                .unwrap()
                .lines()
                .count(),
            0
        );

        scheduler.jobs = HashMap::from([
            (
                "test".to_string(),
                Job {
                    run: format!(
                        "echo loco >> {}",
                        tree_fs.root.join("scheduler.txt").display()
                    ),
                    shell: true,
                    run_on_start: false,
                    cron: "run every 1 second".to_string(),
                    tags: None,
                    output: None,
                },
            ),
            (
                "test_2".to_string(),
                Job {
                    run: format!(
                        "echo loco >> {}",
                        tree_fs.root.join("scheduler2.txt").display()
                    ),
                    shell: true,
                    run_on_start: false,
                    cron: "* * * * * ? *".to_string(),
                    tags: None,
                    output: None,
                },
            ),
            (
                "test_3".to_string(),
                Job {
                    run: format!(
                        "echo loco >> {}",
                        tree_fs.root.join("scheduler3.txt").display()
                    ),
                    shell: true,
                    run_on_start: true,
                    cron: "0 0 * * * * *".to_string(),
                    tags: None,
                    output: None,
                },
            ),
        ]);

        let handle = tokio::spawn(async move {
            scheduler.run().await.unwrap();
        });

        time::sleep(Duration::from_secs(5)).await;
        handle.abort();

        assert!(
            std::fs::read_to_string(tree_fs.root.join("scheduler.txt"))
                .unwrap()
                .lines()
                .count()
                >= 4
        );
        assert!(
            std::fs::read_to_string(tree_fs.root.join("scheduler2.txt"))
                .unwrap()
                .lines()
                .count()
                >= 4
        );
        assert_eq!(
            std::fs::read_to_string(tree_fs.root.join("scheduler3.txt"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
}
