//! Test databases a killed run left behind.
//!
//! A database made for one test is removed when the test ends, unless the
//! process is killed first. The next run removes it. It must not touch the
//! databases of a run in progress, so each run holds a lock that its end
//! releases, however it ends: on `PostgreSQL` an advisory lock numbered as the
//! databases are named, on `SQLite` a lock on a file beside the copy.

use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    time::Duration,
};

use tokio::sync::OnceCell;

use crate::hash;

/// What the name of every test database starts with.
const PREFIX: &str = "_loco_test_";
/// In the folder of a `SQLite` copy, the file its test holds a lock on.
const LOCK: &str = "lock";
/// The same file before its test holds the lock.
const UNNAMED_LOCK: &str = "lock.new";
/// A folder without a lock is this young while it is being made.
const BEING_MADE: Duration = Duration::from_mins(1);
/// After this long, a test database that no lock speaks for is left over.
const FORGOTTEN: Duration = Duration::from_hours(24);

/// Remove the test databases killed runs left, on the server of `uri` and in
/// the temporary folder. Only the first call in a process does anything. A
/// database that cannot be removed stays: a test does not fail over it.
pub async fn remove_stale(uri: &str) {
    static FOLDERS: OnceCell<()> = OnceCell::const_new();
    FOLDERS
        .get_or_init(|| async { remove_folders(&std::env::temp_dir()) })
        .await;
    #[cfg(feature = "postgres")]
    if super::is_postgres(uri) {
        static DATABASES: OnceCell<()> = OnceCell::const_new();
        DATABASES
            .get_or_init(|| async {
                if let Err(error) = postgres::remove(uri).await {
                    tracing::debug!(%error, "stale test databases not removed");
                }
            })
            .await;
    }
    #[cfg(not(feature = "postgres"))]
    let _ = uri;
}

/// A new folder for a `SQLite` test database, and the lock that says it is in
/// use.
pub(super) fn folder() -> std::io::Result<(PathBuf, File)> {
    let name = hash::random_string(16).to_lowercase();
    let folder = std::env::temp_dir().join(format!("{PREFIX}{name}"));
    fs::create_dir(&folder)?;
    // Locked before it has its name: a lock file nobody holds is a killed run's.
    let unnamed = folder.join(UNNAMED_LOCK);
    let lock = File::create(&unnamed)?;
    if lock.try_lock().is_ok() {
        fs::rename(&unnamed, folder.join(LOCK))?;
    }
    File::create(folder.join("test.sqlite"))?;
    Ok((folder, lock))
}

/// Remove the folders in `parent` whose test is gone.
fn remove_folders(parent: &Path) {
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(PREFIX)
            && entry.file_type().is_ok_and(|kind| kind.is_dir());
        if ours && is_stale(&entry.path()) {
            fs::remove_dir_all(entry.path()).ok();
        }
    }
}

fn is_stale(folder: &Path) -> bool {
    if let Ok(lock) = File::open(folder.join(LOCK)) {
        return lock.try_lock().is_ok();
    }
    // The test was killed before it named its lock, is about to name it, or runs
    // where files cannot be locked: only there is a day's patience needed.
    let limit = match File::open(folder.join(UNNAMED_LOCK)).map(|lock| lock.try_lock()) {
        Ok(Err(TryLockError::WouldBlock)) => return false,
        Ok(Err(TryLockError::Error(_))) => FORGOTTEN,
        Ok(Ok(())) | Err(_) => BEING_MADE,
    };
    fs::metadata(folder)
        .and_then(|folder| folder.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > limit))
}

#[cfg(feature = "postgres")]
pub(super) use postgres::{mark_run, run_name};

#[cfg(feature = "postgres")]
mod postgres {
    use std::{
        collections::{HashMap, HashSet},
        sync::{Arc, LazyLock, Mutex, PoisonError},
    };

    use loco_orm::{raw, Db};

    use super::{OnceCell, FORGOTTEN, PREFIX};
    use crate::{Error, Result};

    /// This run's number, which is also the number of its lock.
    static RUN: LazyLock<u64> = LazyLock::new(rand::random);

    /// This run, in the name of its databases.
    pub fn run_name() -> String {
        format!("{:016x}", *RUN)
    }

    /// Hold this run's lock on the server until the process ends. `root` is the
    /// URI of the server's `postgres` database.
    pub async fn mark_run(root: &str) -> Result<()> {
        static MARKED: Mutex<Option<HashMap<String, Arc<OnceCell<()>>>>> = Mutex::new(None);
        let once = Arc::clone(
            MARKED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_default()
                .entry(root.to_string())
                .or_default(),
        );
        once.get_or_try_init(|| hold(root.to_string(), *RUN))
            .await
            .copied()
    }

    /// Take the lock numbered `run` and keep it. A thread of its own holds it:
    /// a test's runtime ends with the test.
    async fn hold(root: String, run: u64) -> Result<()> {
        let (taken, is_taken) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("loco-test-run".to_string())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        taken.send(Err(error.into())).ok();
                        return;
                    }
                };
                runtime.block_on(async move {
                    match lock(&root, run).await {
                        Ok(held) => {
                            taken.send(Ok(())).ok();
                            std::future::pending::<()>().await;
                            drop(held);
                        }
                        Err(error) => {
                            taken.send(Err(error)).ok();
                        }
                    }
                });
            })?;
        is_taken
            .await
            .map_err(|_| Error::string("the test run's lock was not taken"))?
    }

    async fn lock(root: &str, run: u64) -> Result<loco_orm::Connection> {
        let connection = Db::connect(root).await?.acquire().await?;
        // The server may close idle sessions, and this one stays idle.
        raw::execute(
            "SELECT set_config(name, '0', false) FROM pg_settings \
             WHERE name = 'idle_session_timeout'",
        )
        .run()
        .on(&connection)
        .await?;
        // Shared: one run may reach the server by several URIs, each with its own
        // connection here.
        raw::execute(&format!(
            "SELECT pg_advisory_lock_shared({})",
            run.cast_signed()
        ))
        .run()
        .on(&connection)
        .await?;
        Ok(connection)
    }

    /// The run a database's name says it belongs to, or, for one named before
    /// runs were numbered, whether it is old enough to go.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Owner {
        Run(u64),
        Unknown { forgotten: bool },
    }

    pub(super) fn owner(name: &str, now: i64) -> Option<Owner> {
        let parts: Vec<&str> = name.strip_prefix(PREFIX)?.split('_').collect();
        match parts[..] {
            [run, _, _] if run.len() == 16 => u64::from_str_radix(run, 16).ok().map(Owner::Run),
            [_, at] => at.parse::<i64>().ok().map(|at| Owner::Unknown {
                forgotten: now.saturating_sub(at) > FORGOTTEN.as_secs().cast_signed(),
            }),
            _ => None,
        }
    }

    /// Drop the databases of the runs whose lock nobody holds.
    pub async fn remove(uri: &str) -> Result<()> {
        let mut root = url::Url::parse(uri).map_err(|error| Error::string(&error.to_string()))?;
        root.set_path("/postgres");
        let server = Db::connect(root.as_str()).await?;
        let connection = server.acquire().await?;
        let databases = raw::query::<(String, bool)>(
            "SELECT datname::text, EXISTS (SELECT 1 FROM pg_stat_activity a \
             WHERE a.datname = d.datname) FROM pg_database d WHERE starts_with(datname, $1)",
        )
        .bind(PREFIX)
        .all()
        .on(&connection)
        .await?;
        let now = chrono::Utc::now().timestamp();
        let (mut gone, mut running) = (HashSet::new(), HashSet::new());
        for (name, in_use) in databases {
            let stale = match owner(&name, now) {
                Some(Owner::Run(run)) => {
                    if !gone.contains(&run) && !running.contains(&run) {
                        // Kept until this connection closes, so two runs that
                        // start together do not drop the same databases.
                        let (free,) = raw::query::<(bool,)>(&format!(
                            "SELECT pg_try_advisory_lock({})",
                            run.cast_signed()
                        ))
                        .one()
                        .on(&connection)
                        .await?;
                        if free { &mut gone } else { &mut running }.insert(run);
                    }
                    gone.contains(&run)
                }
                Some(Owner::Unknown { forgotten }) => forgotten && !in_use,
                None => false,
            };
            if stale
                && let Err(error) = crate::testing::db::drop_database(root.as_str(), &name).await
            {
                tracing::warn!(%error, name, "stale test database not dropped");
            }
        }
        drop(connection);
        server.close().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_removed_once_nobody_holds_its_lock() {
        let parent = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let add = |name: &str, lock: bool| {
            let folder = parent.root.join(name);
            fs::create_dir(&folder).unwrap();
            lock.then(|| File::create(folder.join(LOCK)).unwrap())
        };
        let held = add("_loco_test_running", true).unwrap();
        held.lock().unwrap();
        drop(add("_loco_test_killed", true));
        let age = |name: &str, age: Duration| {
            File::open(parent.root.join(name))
                .unwrap()
                .set_modified(std::time::SystemTime::now() - age)
                .unwrap();
        };
        // Being made.
        add("_loco_test_unlocked", false);
        add("_loco_test_forgotten", false);
        age("_loco_test_forgotten", 2 * FORGOTTEN);
        // Killed before its lock had its name.
        add("_loco_test_killed_early", false);
        File::create(parent.root.join("_loco_test_killed_early/lock.new")).unwrap();
        age("_loco_test_killed_early", 2 * BEING_MADE);
        // About to name the lock it holds, however long that takes.
        add("_loco_test_naming", false);
        let naming = File::create(parent.root.join("_loco_test_naming/lock.new")).unwrap();
        naming.lock().unwrap();
        age("_loco_test_naming", 2 * BEING_MADE);
        drop(add("something_else", true));

        remove_folders(&parent.root);
        let mut left: Vec<_> = fs::read_dir(&parent.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "_loco_test_naming",
                "_loco_test_running",
                "_loco_test_unlocked",
                "something_else"
            ]
        );
    }

    #[cfg(feature = "postgres")]
    #[test]
    fn a_database_name_says_whose_it_is() {
        use super::postgres::{owner, Owner};

        let now = 1_700_000_000;
        for (name, expected) in [
            (
                "_loco_test_00000000000000ff_abcdefghij_1700000000",
                Some(Owner::Run(255)),
            ),
            (
                "_loco_test_abcdefghij_1699999000",
                Some(Owner::Unknown { forgotten: false }),
            ),
            (
                "_loco_test_abcdefghij_1600000000",
                Some(Owner::Unknown { forgotten: true }),
            ),
            ("_loco_test_mine", None),
            ("_loco_test_not_a_run_1600000000", None),
            ("myapp_test", None),
        ] {
            assert_eq!(owner(name, now), expected, "{name}");
        }
    }
}
