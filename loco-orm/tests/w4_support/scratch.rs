//! Temp files and directories a test removes when it is done (also when it panics): `scratch::path(name)` is a
//! path under the system temp directory whose file or directory tree (and the `-wal`, `-shm` and `-journal` files
//! of an SQLite database there) is deleted when the guard is dropped.
use std::ops::Deref;
use std::path::{Path, PathBuf};

/// A path under the temp directory, removed on drop.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
    /// A parent directory created for the path (`<root>/<child>`), removed with it.
    root: Option<PathBuf>,
}

/// `temp_dir()/name`, removed on drop.
pub fn path(name: impl AsRef<Path>) -> Scratch {
    Scratch {
        path: std::env::temp_dir().join(name),
        root: None,
    }
}

/// `temp_dir()/root/child`: the guard removes `root` (the whole tree), not only the child.
pub fn nested(root: impl AsRef<Path>, child: impl AsRef<Path>) -> Scratch {
    let root = std::env::temp_dir().join(root);
    Scratch {
        path: root.join(child),
        root: Some(root),
    }
}

impl Scratch {
    /// The path as an owned value (the guard still removes it on drop).
    #[must_use]
    pub fn to_path_buf(&self) -> PathBuf {
        self.path.clone()
    }
}

impl Deref for Scratch {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.path
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let target = self.root.as_deref().unwrap_or(&self.path);
        if target.is_dir() {
            let _ = std::fs::remove_dir_all(target);
        } else {
            let _ = std::fs::remove_file(target);
        }
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut side = self.path.clone().into_os_string();
            side.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(side));
        }
    }
}

/// A value that keeps temp-path guards alive for as long as it lives: a helper builds the database files it hands
/// back, and the files must outlive the helper. It derefs to the value; iterating it by value (`for x in held`)
/// keeps the guards until the loop ends.
pub struct Held<T> {
    value: T,
    _guards: Vec<Scratch>,
}

impl<T> Held<T> {
    pub fn new(value: T, guards: impl IntoIterator<Item = Scratch>) -> Self {
        Self {
            value,
            _guards: guards.into_iter().collect(),
        }
    }
}

impl<T> Deref for Held<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> std::ops::DerefMut for Held<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

/// By-value iteration of the held collection; the guards live in the iterator.
pub struct HeldIter<I> {
    inner: I,
    _guards: Vec<Scratch>,
}

impl<I: Iterator> Iterator for HeldIter<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        self.inner.next()
    }
}

impl<T: IntoIterator> IntoIterator for Held<T> {
    type Item = T::Item;
    type IntoIter = HeldIter<T::IntoIter>;
    #[allow(
        clippy::used_underscore_binding,
        reason = "the underscore field only exists to keep the guards alive until it drops"
    )]
    fn into_iter(self) -> Self::IntoIter {
        HeldIter {
            inner: self.value.into_iter(),
            _guards: self._guards,
        }
    }
}

/// A lock that serializes tests across threads and across processes (`cargo nextest` runs one process per test):
/// an advisory lock on a file under the temp directory, released when the guard is dropped (or the process ends).
/// Use it where a static `Mutex<()>` kept tests off the same fixed tables or fixtures: `static LOCK: Serial =
/// Serial::new("file_name_LOCK"); let _g = LOCK.lock().await;`.
pub struct Serial(&'static str);

/// Holds a [`Serial`] until dropped.
pub struct SerialGuard(std::fs::File);

impl Serial {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// Wait for the lock (blocking the calling thread; the holder runs on another thread or in another process).
    ///
    /// # Panics
    /// When the lock file cannot be opened or locked.
    #[allow(
        clippy::unused_async,
        reason = "callers await it, like the other async test helpers"
    )]
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    pub async fn lock(&self) -> SerialGuard {
        self.blocking_lock()
    }

    /// The same for a synchronous test.
    ///
    /// # Panics
    /// When the lock file cannot be opened or locked.
    pub fn blocking_lock(&self) -> SerialGuard {
        let path = std::env::temp_dir().join(format!("loco_orm_serial_{}.lock", self.0));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("serial lock {}: {e}", path.display()));
        file.lock()
            .unwrap_or_else(|e| panic!("serial lock {}: {e}", path.display()));
        SerialGuard(file)
    }
}

impl Drop for SerialGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Extensions are database-wide: every test that creates or drops one holds this, so one test's
/// `DROP EXTENSION ... CASCADE` never runs under another's use of the same extension.
pub static PG_EXTENSIONS: Serial = Serial::new("pg_extensions");
