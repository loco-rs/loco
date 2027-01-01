//! # Scheduler Module
//! TBD

use std::{
    collections::HashMap,
    fmt,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app::{
        object::{hooks_of, AnyApp},
        Hooks,
    },
    environment::Environment,
    task::Tasks,
};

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

    #[error("Invalid schedule `{cron}` of the job `{job}`. err: '{}'", error.as_display())]
    InvalidCronSyntax {
        job: String,
        cron: String,
        error: String,
    },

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
    shutdown_timeout: Duration,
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
    /// [`Self::cron`], written as cron or in English, of the job `name`.
    fn schedule(&self, name: &str) -> Result<cron::Cron> {
        let invalid = |cron: &str, error: String| Error::InvalidCronSyntax {
            job: name.to_string(),
            cron: cron.to_string(),
            error,
        };
        let syntax = if get_re_is_cron_syntax().is_match(&self.cron) {
            self.cron.clone()
        } else {
            english_to_cron::str_cron_syntax(&self.cron)
                .map_err(|err| invalid(&self.cron, err.to_string()))?
        };
        cron::Cron::parse(&syntax).map_err(|error| invalid(&self.cron, error))
    }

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
        self.expression(&shell_process(&self.command)).run()
    }

    /// `process` with this job's environment and output.
    fn expression(&self, process: &duct::Expression) -> duct::Expression {
        let mut exec_job = process.env("LOCO_ENV", self.environment.to_string());
        // A shell job may call the app's own commands, which ask for an actor too.
        if needs_actor(crate::env_vars::var(crate::env_vars::ACTOR).as_deref()) {
            exec_job = exec_job.env(crate::env_vars::ACTOR, SCHEDULER_ACTOR);
        }
        match self.output {
            Output::Silent => exec_job.stdout_null().stderr_null(),
            Output::STDOUT => exec_job,
        }
    }
}

/// Who runs the scheduler's production writes, unless `LOCO_ACTOR` says so.
const SCHEDULER_ACTOR: &str = "scheduler";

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
        Self::from_config_of(hooks_of::<H>(), config, environment)
    }

    pub(crate) fn from_config_of(
        hooks: AnyApp,
        config: &Path,
        environment: &Environment,
    ) -> Result<Self> {
        let config_str =
            std::fs::read_to_string(config).map_err(|error| Error::ConfigNotFound {
                path: config.to_path_buf(),
                error,
            })?;

        let config: Config = serde_yaml::from_str(&config_str)
            .map_err(|error| Error::InvalidConfigSchema { error })?;

        Self::new_of(hooks, &config, environment)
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
        Self::new_of(hooks_of::<H>(), data, environment)
    }

    pub(crate) fn new_of(hooks: AnyApp, data: &Config, environment: &Environment) -> Result<Self> {
        let mut tasks = Tasks::default();
        hooks.tasks(&mut tasks);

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
            shutdown_timeout: DEFAULT_SHUTDOWN_TIMEOUT,
        })
    }

    /// How long running jobs have to finish once the scheduler stops, 25
    /// seconds unless set. The app's own scheduler takes the config's
    /// [`shutdown_timeout`](crate::config::Config::shutdown_timeout).
    #[must_use]
    pub const fn shutdown_timeout(mut self, limit: Duration) -> Self {
        self.shutdown_timeout = limit;
        self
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

                include_jobs.tag.as_ref().is_none_or(|tag| {
                    job.tags
                        .as_ref()
                        .is_some_and(|job_tags| job_tags.contains(tag))
                })
            })
            .collect::<HashMap<String, Job>>();

        Self { jobs, ..self }
    }

    /// When each job runs.
    fn schedules(&self) -> Result<HashMap<String, cron::Cron>> {
        self.jobs
            .iter()
            .map(|(name, job)| Ok((name.clone(), job.schedule(name)?)))
            .collect()
    }

    /// Whether [`Self::run`] would start: it does not with a schedule that
    /// cannot be read.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCronSyntax`], with the name of the job.
    pub fn check_schedules(&self) -> Result<()> {
        self.schedules().map(drop)
    }

    /// The jobs by name, as `cargo loco scheduler --list --json` prints them.
    #[cfg(feature = "cli")]
    pub(crate) fn to_json(&self) -> serde_json::Value {
        let mut jobs: Vec<_> = self.jobs.iter().collect();
        jobs.sort_by_key(|(name, _)| *name);
        let jobs: Vec<_> = jobs
            .into_iter()
            .map(|(name, job)| {
                serde_json::json!({
                    "name": name,
                    "run": job.run,
                    "shell": job.shell,
                    "schedule": job.cron,
                    "run_on_start": job.run_on_start,
                    "tags": job.tags.as_deref().unwrap_or_default(),
                    "output": job.output.as_ref().unwrap_or(&self.default_output),
                })
            })
            .collect();
        serde_json::json!({ "jobs": jobs })
    }

    /// Runs the scheduled jobs according to their cron expressions, until
    /// Ctrl+C or a termination signal. Then it starts no more runs and gives
    /// the running ones [`Self::shutdown_timeout`] to finish; one that is still
    /// there after that, or at a second signal, is stopped.
    ///
    /// A run that falls due while no scheduler is running is not made up.
    ///
    /// # Errors
    ///
    /// When could not add job to the scheduler
    pub async fn run(self) -> Result<()> {
        self.run_until(crate::boot::shutdown_signal()).await
    }

    /// [`Self::run`], stopping when `stop` resolves.
    pub(crate) async fn run_until(self, stop: impl Future<Output = ()>) -> Result<()> {
        let mut tasks = tokio::task::JoinSet::new();
        let (runs, finished) = Runs::new();

        // Before the first one runs: a schedule that is wrong starts nothing.
        let mut schedules = self.schedules()?;
        for (job_name, job) in self.jobs {
            let Some(cron) = schedules.remove(&job_name) else {
                continue;
            };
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

            let audited = job.shell && self.environment == Environment::Production;

            let runs = runs.clone();
            tasks.spawn(async move {
                let spawn = || {
                    spawn_job(
                        &job_name,
                        &job_description,
                        &process,
                        &logged_command,
                        audited,
                        &runs,
                    );
                };
                let mut next = cron.next_after(Utc::now());
                if let Some(next_run) = next {
                    tracing::info!(
                        job_name,
                        %next_run,
                        "job scheduled; runs due while no scheduler was running are not made up"
                    );
                }
                if job.run_on_start {
                    spawn();
                }
                while let Some(due) = next {
                    let wait = (due - Utc::now()).to_std().unwrap_or_default();
                    tokio::time::sleep(wait).await;
                    spawn();
                    // One instant for both: no run is between them.
                    let now = Utc::now();
                    if let Some(missed) = Missed::between(&cron, due, now) {
                        missed.log(&job_name);
                    }
                    next = cron.next_after(now);
                }
                tracing::warn!(job_name, "cron has no further occurrences; job stopped");
            });
        }

        stop.await;
        tasks.shutdown().await;
        runs.finish(finished, self.shutdown_timeout).await;

        Ok(())
    }
}

/// The time running jobs have to finish when no config says otherwise.
const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(25);

/// How long a job that was told to stop has to do so before it is killed.
const STOP_LIMIT: Duration = Duration::from_secs(2);

/// Runs of one job that fell due while the scheduler could not start them: the
/// machine slept, its clock was moved forward, or it was too busy.
#[derive(Debug, PartialEq, Eq)]
struct Missed {
    count: usize,
    first: DateTime<Utc>,
    last: DateTime<Utc>,
}

impl Missed {
    /// More runs than this are not counted one by one.
    const COUNT_LIMIT: usize = 10_000;

    /// The runs due after `ran`, up to and including `now`.
    fn between(cron: &cron::Cron, ran: DateTime<Utc>, now: DateTime<Utc>) -> Option<Self> {
        let mut due = std::iter::successors(cron.next_after(ran), |at| cron.next_after(*at))
            .take_while(|at| *at <= now)
            .take(Self::COUNT_LIMIT);
        let first = due.next()?;
        let (count, last) = due.fold((1, first), |(count, _), at| (count + 1, at));
        Some(Self { count, first, last })
    }

    fn log(&self, job_name: &str) {
        tracing::warn!(
            job_name,
            missed_runs = self.count,
            first = %self.first,
            last = %self.last,
            "the scheduler was late; missed runs are not made up"
        );
    }
}

/// The child processes that are running, so that a stop can end them.
#[derive(Clone)]
struct Runs {
    state: Arc<Mutex<RunsState>>,
    /// Held by every run: the receiver ends when the last one is over.
    _alive: tokio::sync::mpsc::Sender<()>,
}

#[derive(Default)]
struct RunsState {
    /// No more runs start.
    closed: bool,
    running: HashMap<Uuid, (String, Arc<duct::Handle>)>,
}

impl Runs {
    fn new() -> (Self, tokio::sync::mpsc::Receiver<()>) {
        let (alive, finished) = tokio::sync::mpsc::channel(1);
        let runs = Self {
            state: Arc::default(),
            _alive: alive,
        };
        (runs, finished)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, RunsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `process` to its end. `None` when the scheduler has stopped.
    fn run(
        &self,
        job_name: &str,
        id: Uuid,
        process: &duct::Expression,
    ) -> Option<io::Result<std::process::ExitStatus>> {
        let handle = {
            let mut state = self.state();
            if state.closed {
                return None;
            }
            match process.start() {
                Ok(handle) => {
                    let handle = Arc::new(handle);
                    state
                        .running
                        .insert(id, (job_name.to_string(), handle.clone()));
                    handle
                }
                Err(err) => return Some(Err(err)),
            }
        };
        let status = handle.wait().map(|output| output.status);
        self.state().running.remove(&id);
        Some(status)
    }

    /// Waits for the running jobs, at most `limit` or until a second signal,
    /// and stops the ones that are left.
    async fn finish(self, mut finished: tokio::sync::mpsc::Receiver<()>, limit: Duration) {
        let state = self.state.clone();
        drop(self);
        tokio::select! {
            _ = finished.recv() => return,
            () = tokio::time::sleep(limit) => {}
            () = crate::boot::shutdown_signal() => {}
        }
        let left = || {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            state.closed = true;
            state.running.values().cloned().collect::<Vec<_>>()
        };
        for (job_name, process) in left() {
            tracing::warn!(
                job_name,
                pids = ?process.pids(),
                "job did not finish within the shutdown limit; stopping it"
            );
            if let Err(err) = terminate(&process) {
                tracing::warn!(job_name, error = %err, "could not stop the job");
            }
        }
        if tokio::time::timeout(STOP_LIMIT, finished.recv())
            .await
            .is_ok()
        {
            return;
        }
        for (job_name, process) in left() {
            tracing::warn!(job_name, "job did not stop when told to; killing it");
            if let Err(err) = process.kill() {
                tracing::warn!(job_name, error = %err, "could not kill the job");
            }
        }
        // Not without a limit: a process may be stuck in the kernel.
        let _ = tokio::time::timeout(Duration::from_secs(1), finished.recv()).await;
    }
}

/// Asks a process to stop, where the platform can ask.
#[cfg(unix)]
fn terminate(process: &duct::Handle) -> io::Result<()> {
    use duct::unix::HandleExt;
    process.send_signal(tokio::signal::unix::SignalKind::terminate().as_raw_value())
}

#[cfg(not(unix))]
fn terminate(process: &duct::Handle) -> io::Result<()> {
    process.kill()
}

/// Starts a run without waiting for it, so a slow run never delays the next
/// tick. The run blocks for the whole child-process lifetime,
/// so it runs off the async runtime's worker threads.
fn spawn_job(
    job_name: &str,
    job_description: &JobDescription,
    process: &duct::Expression,
    logged_command: &str,
    audited: bool,
    runs: &Runs,
) {
    let job_name = job_name.to_string();
    let runs = runs.clone();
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
            audited,
            &runs,
        );
    });
}

fn execute_job(
    job_name: &str,
    uuid: Uuid,
    job_description: &JobDescription,
    process: &duct::Expression,
    logged_command: &str,
    audited: bool,
    runs: &Runs,
) {
    let task_span = tracing::span!(
        tracing::Level::DEBUG,
        "run_job",
        job_name,
        job_id = ?uuid,
    );
    let start = Instant::now();
    let _guard = task_span.enter();
    #[cfg(feature = "cli")]
    if audited {
        let actor = crate::env_vars::var(crate::env_vars::ACTOR)
            .filter(|actor| !needs_actor(Some(actor)))
            .unwrap_or_else(|| SCHEDULER_ACTOR.to_string());
        if let Err(err) = crate::cli::Audit::record_shell_job(job_name, logged_command, actor) {
            tracing::error!(error = %err.message, "scheduler job not run");
            return;
        }
    }
    #[cfg(not(feature = "cli"))]
    let _ = audited;
    tracing::info!(command = logged_command, "execute job command");
    let Some(status) = runs.run(job_name, uuid, &job_description.expression(process)) else {
        return;
    };
    match status {
        Ok(status) if !status.success() => {
            tracing::error!(
                duration = ?start.elapsed(),
                status_code = status.code(),
                "failed to execute scheduler job in sub process"
            );
        }
        Ok(status) => {
            tracing::debug!(
                duration = ?start.elapsed(),
                status_code = status.code(),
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
    use tokio::time;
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
            app_context.config.scheduler.as_ref().unwrap(),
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
    #[cfg(unix)] // the program it compiles has no `.exe`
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
    #[cfg(unix)] // the job runs in `sh`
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
        let result = description
            .expression(&process.stdout_capture())
            .run()
            .unwrap();
        let actor = String::from_utf8(result.stdout).unwrap();
        assert!(!actor.trim().is_empty());
        if needs_actor(crate::env_vars::var(crate::env_vars::ACTOR).as_deref()) {
            assert_eq!(actor, "scheduler");
        }
    }

    #[cfg(unix)] // the job runs in `sh`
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
            let result = description.expression(&process).run().unwrap();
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

    #[cfg(loco_db)]
    #[test]
    fn a_tag_leaves_out_jobs_without_tags() {
        let (mut scheduler, _config_tree) = setup_scheduler_config();
        scheduler.jobs.get_mut("print_task").unwrap().tags = None;
        let scheduler = scheduler.by_spec(&Spec {
            name: None,
            tag: Some("base".to_string()),
        });
        assert_eq!(scheduler.jobs.keys().collect::<Vec<_>>(), ["write_to_file"]);
    }

    #[cfg(all(loco_db, feature = "cli"))]
    #[test]
    fn the_json_list_has_every_setting_of_a_job() {
        let (scheduler, _config_tree) = setup_scheduler_config();
        let json = scheduler.to_json();
        assert_eq!(json["jobs"].as_array().unwrap().len(), 3);
        assert_eq!(
            json["jobs"][0],
            serde_json::json!({
                "name": "print_task",
                "run": "foo",
                "shell": false,
                "schedule": "*/5 * * * * *",
                "run_on_start": false,
                "tags": ["base", "echo"],
                "output": "stdout",
            })
        );
    }

    #[test]
    fn runs_passed_over_by_a_late_scheduler_are_counted() {
        let at = |time: &str| -> DateTime<Utc> { format!("2026-03-01T{time}Z").parse().unwrap() };
        let every_ten_minutes = cron::Cron::parse("0 */10 * * * *").unwrap();
        let missed = |now| Missed::between(&every_ten_minutes, at("10:00:00"), now);

        assert_eq!(missed(at("10:00:00.002")), None);
        assert_eq!(missed(at("10:09:59")), None);
        assert_eq!(
            missed(at("10:35:00")),
            Some(Missed {
                count: 3,
                first: at("10:10:00"),
                last: at("10:30:00"),
            })
        );
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn a_schedule_that_cannot_be_read_names_its_job_and_starts_nothing() {
        for schedule in ["7pm every Thursday", "not a schedule", "* * * * *"] {
            let (mut scheduler, _config_tree) = setup_scheduler_config();
            assert!(scheduler.check_schedules().is_ok());
            let job = scheduler.jobs.get_mut("run_on_start_task").unwrap();
            job.cron = schedule.to_string();
            let error = scheduler.check_schedules().unwrap_err().to_string();
            assert!(error.contains("run_on_start_task"), "{error}");
            assert!(error.contains(schedule), "{error}");
            let stop = std::future::pending();
            let error = scheduler.run_until(stop).await.unwrap_err().to_string();
            assert!(error.contains("run_on_start_task"), "{error}");
        }
    }

    /// Runs one shell job, stops the scheduler once the job wrote its process
    /// id, and returns that id and the time the scheduler took to end.
    #[cfg(all(loco_db, unix))]
    async fn stop_with_a_running_job(run: &str, limit: Duration) -> (String, Duration) {
        let tree = TreeBuilder::default().drop(true).create().unwrap();
        let pid_file = tree.root.join("pid");
        let (mut scheduler, _config_tree) = setup_scheduler_config();
        scheduler.jobs.retain(|name, _| name == "run_on_start_task");
        scheduler.jobs.get_mut("run_on_start_task").unwrap().run =
            format!("echo $$ > '{}'; {run}", pid_file.display());

        let stopped = std::sync::Mutex::new(None);
        let stop = async {
            while !std::fs::read_to_string(&pid_file).is_ok_and(|pid| pid.ends_with('\n')) {
                time::sleep(Duration::from_millis(10)).await;
            }
            *stopped.lock().unwrap() = Some(Instant::now());
        };
        time::timeout(
            Duration::from_secs(20),
            scheduler.shutdown_timeout(limit).run_until(stop),
        )
        .await
        .expect("the scheduler ends")
        .unwrap();
        let took = stopped.lock().unwrap().unwrap().elapsed();
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        (pid.trim().to_string(), took)
    }

    #[cfg(all(loco_db, unix))]
    fn is_running(pid: &str) -> bool {
        std::process::Command::new("/bin/sh")
            .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
            .status()
            .unwrap()
            .success()
    }

    #[cfg(all(loco_db, unix))] // needs `sh` and signals
    #[tokio::test]
    async fn a_job_that_outlasts_the_shutdown_limit_is_stopped() {
        let (pid, took) =
            stop_with_a_running_job("exec sleep 30", Duration::from_millis(100)).await;
        assert!(!is_running(&pid), "the job is still running");
        assert!(took < STOP_LIMIT, "it needed a kill: {took:?}");
    }

    #[cfg(all(loco_db, unix))] // needs `sh` and signals
    #[tokio::test]
    async fn a_job_that_ignores_the_stop_is_killed() {
        let ignore = "trap '' TERM; exec sleep 30";
        let (pid, took) = stop_with_a_running_job(ignore, Duration::from_millis(100)).await;
        assert!(!is_running(&pid), "the job is still running");
        assert!(took >= STOP_LIMIT, "{took:?}");
    }

    #[cfg(all(loco_db, unix))] // the job runs in `sh`
    #[tokio::test]
    async fn a_job_that_ends_within_the_shutdown_limit_is_left_alone() {
        let tree = TreeBuilder::default().drop(true).create().unwrap();
        let done = tree.root.join("done");
        let run = format!("sleep 0.5; echo done > '{}'", done.display());
        let (_, took) = stop_with_a_running_job(&run, Duration::from_secs(15)).await;
        assert!(done.exists(), "the job was cut short");
        assert!(took < Duration::from_secs(10), "{took:?}");
    }
}
