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
