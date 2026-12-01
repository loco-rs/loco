use std::{
    io,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;

use super::{normalize, not_found, GetResponse, ListEntry, StoreDriver, UploadResponse};
use crate::storage::{stream::BytesStream, StorageError, StorageResult};

/// Filesystem storage on `tokio::fs`, rooted at a directory.
pub struct LocalStore {
    root: PathBuf,
}

/// Create new filesystem storage rooted at the current working directory.
///
/// Keys are resolved relative to the process working directory, so a key such
/// as `uploads/avatar.png` lands under the app directory rather than at the
/// filesystem root. To root the store elsewhere (including an absolute path),
/// use [`new_with_prefix`].
///
/// # Examples
///```
/// use loco_rs::storage::drivers::local;
/// let file_system_driver = local::new();
/// ```
#[must_use]
pub fn new() -> Box<dyn StoreDriver> {
    Box::new(LocalStore {
        root: PathBuf::from("."),
    })
}

/// Create new filesystem storage with `prefix` applied to all paths
///
/// # Examples
///```
/// use loco_rs::storage::drivers::local;
/// let file_system_driver = local::new_with_prefix("users");
/// ```
///
/// # Errors
///
/// Returns an error if the root directory cannot be created
pub fn new_with_prefix(prefix: impl AsRef<Path>) -> StorageResult<Box<dyn StoreDriver>> {
    let root = prefix.as_ref().to_path_buf();
    std::fs::create_dir_all(&root)?;
    Ok(Box::new(LocalStore { root }))
}

impl LocalStore {
    /// The key `path` names, refused unless every segment is a plain file
    /// name. `..`, `.`, a drive prefix, a backslash or a NUL byte could point
    /// the key outside `root`, so none of them is accepted. The empty key
    /// (the root) and a trailing `/` (a directory) still are.
    fn key(path: &Path) -> StorageResult<String> {
        let key = normalize(path);
        let plain = !key.contains(['\\', '\0'])
            && Path::new(&key)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            && key
                .split('/')
                .all(|segment| segment != "." && segment != "..");
        if plain {
            Ok(key)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{key}: storage keys may not leave the store's root"),
            )
            .into())
        }
    }

    /// The file a key maps to. A key naming a directory (trailing `/`) is
    /// only valid where a directory is.
    fn file(&self, path: &Path) -> StorageResult<(String, PathBuf)> {
        let key = Self::key(path)?;
        if key.is_empty() || key.ends_with('/') {
            return Err(io::Error::new(io::ErrorKind::IsADirectory, key).into());
        }
        let full = self.root.join(&key);
        Ok((key, full))
    }

    async fn create_parent(full: &Path) -> io::Result<()> {
        match full.parent() {
            Some(parent) => tokio::fs::create_dir_all(parent).await,
            None => Ok(()),
        }
    }

    /// Metadata for `key`. A key ending in `/` names only a directory; a
    /// directory also answers to its name without the slash.
    async fn metadata(&self, key: &str) -> io::Result<std::fs::Metadata> {
        let meta = tokio::fs::metadata(self.root.join(key)).await?;
        if key.ends_with('/') && !meta.is_dir() {
            return Err(not_found(key));
        }
        Ok(meta)
    }
}

fn entry(path: String, meta: &std::fs::Metadata) -> ListEntry {
    ListEntry::new(
        path,
        meta.is_dir(),
        Some(meta.len()),
        meta.modified()
            .ok()
            .map(chrono::DateTime::<chrono::Utc>::from),
        None,
    )
}

#[async_trait]
impl StoreDriver for LocalStore {
    async fn upload(&self, path: &Path, content: &Bytes) -> StorageResult<UploadResponse> {
        let (_, full) = self.file(path)?;
        Self::create_parent(&full).await?;
        tokio::fs::write(&full, content).await?;
        Ok(UploadResponse::new(None, None))
    }

    async fn get(&self, path: &Path) -> StorageResult<GetResponse> {
        let (_, full) = self.file(path)?;
        Ok(GetResponse::from_bytes(
            tokio::fs::read(&full).await?.into(),
        ))
    }

    async fn delete(&self, path: &Path) -> StorageResult<()> {
        let key = Self::key(path)?;
        let full = self.root.join(&key);
        let result = if key.is_empty() || key.ends_with('/') {
            tokio::fs::remove_dir(&full).await
        } else {
            tokio::fs::remove_file(&full).await
        };
        match result {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            other => Ok(other?),
        }
    }

    async fn rename(&self, from: &Path, to: &Path) -> StorageResult<()> {
        let (_, from) = self.file(from)?;
        let (_, to) = self.file(to)?;
        tokio::fs::metadata(&from).await?;
        Self::create_parent(&to).await?;
        Ok(tokio::fs::rename(&from, &to).await?)
    }

    async fn copy(&self, from: &Path, to: &Path) -> StorageResult<()> {
        let (_, from) = self.file(from)?;
        let (_, to) = self.file(to)?;
        tokio::fs::metadata(&from).await?;
        if from == to {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot copy a file onto itself",
            )
            .into());
        }
        Self::create_parent(&to).await?;
        tokio::fs::copy(&from, &to).await?;
        Ok(())
    }

    async fn exists(&self, path: &Path) -> StorageResult<bool> {
        Ok(self.metadata(&Self::key(path)?).await.is_ok())
    }

    async fn list(&self, path: &Path, recursive: bool) -> StorageResult<Vec<ListEntry>> {
        let mut prefix = Self::key(path)?;
        if !prefix.is_empty() && !prefix.ends_with('/') {
            prefix.push('/');
        }
        let mut entries = Vec::new();
        let mut pending = vec![prefix.clone()];
        while let Some(dir) = pending.pop() {
            let mut read = match tokio::fs::read_dir(self.root.join(&dir)).await {
                Ok(read) => read,
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) =>
                {
                    continue;
                }
                Err(err) => return Err(err.into()),
            };
            // A listed directory includes itself, the root spelled `/`.
            if dir == prefix {
                let own = if dir.is_empty() {
                    "/".to_string()
                } else {
                    dir.clone()
                };
                entries.push(ListEntry::new(own, true, Some(0), None, None));
            }
            while let Some(child) = read.next_entry().await? {
                let meta = child.metadata().await?;
                let mut key = format!("{dir}{}", child.file_name().to_string_lossy());
                if meta.is_dir() {
                    key.push('/');
                    if recursive {
                        pending.push(key.clone());
                    }
                }
                entries.push(entry(key, &meta));
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    async fn stat(&self, path: &Path) -> StorageResult<ListEntry> {
        let meta = self.metadata(&Self::key(path)?).await?;
        Ok(entry(path.display().to_string(), &meta))
    }

    async fn get_stream(&self, path: &Path) -> StorageResult<BytesStream> {
        let (_, full) = self.file(path)?;
        let file = tokio::fs::File::open(&full).await?;
        Ok(BytesStream::from_body_stream(
            tokio_util::io::ReaderStream::new(file),
        ))
    }

    async fn upload_stream(
        &self,
        path: &Path,
        stream: BytesStream,
    ) -> StorageResult<UploadResponse> {
        let (_, full) = self.file(path)?;
        Self::create_parent(&full).await?;
        let mut file = tokio::fs::File::create(&full).await?;
        let mut stream = Box::pin(stream);
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| StorageError::Any(Box::new(e)))?;
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(UploadResponse::new(None, None))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bytes::Bytes;

    use super::new_with_prefix;

    #[rstest::rstest]
    #[case("note.txt", "note.txt")]
    #[case("docs/note.txt", "/docs//note.txt")]
    #[case("/docs//note.txt", "docs/note.txt")]
    #[tokio::test]
    async fn copying_to_the_same_key_preserves_the_file(#[case] from: &str, #[case] to: &str) {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("temp dir");
        let storage =
            crate::storage::Storage::single(new_with_prefix(&tree.root).expect("local store"));
        let content = Bytes::from_static(b"keep these contents");
        storage.upload(Path::new(from), &content).await.unwrap();

        let copied = storage.copy(Path::new(from), Path::new(to)).await;

        let actual: String = storage.download(Path::new(from)).await.unwrap();
        assert_eq!(
            actual.as_bytes(),
            content.as_ref(),
            "copy result: {copied:?}"
        );
        assert!(matches!(
            copied,
            Err(crate::storage::StorageError::Io(err))
                if err.kind() == std::io::ErrorKind::InvalidInput
        ));
    }

    #[tokio::test]
    async fn copying_to_another_key_preserves_the_contents() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("temp dir");
        let storage =
            crate::storage::Storage::single(new_with_prefix(&tree.root).expect("local store"));
        let content = Bytes::from_static(b"keep these contents");
        let from = Path::new("note.txt");
        let to = Path::new("copies/note.txt");
        storage.upload(from, &content).await.unwrap();

        storage.copy(from, to).await.unwrap();

        for path in [from, to] {
            let actual: String = storage.download(path).await.unwrap();
            assert_eq!(actual.as_bytes(), content.as_ref());
        }
    }

    /// A key may not reach outside the store's root through any method.
    #[tokio::test]
    async fn keys_that_escape_the_root_are_refused_by_every_method() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("outside.txt", "secret")
            .create()
            .expect("temp dir");
        let store = new_with_prefix(tree.root.join("root")).expect("store");
        let body = Bytes::from("x");
        let ok = Path::new("ok.txt");

        for bad in [
            "../outside.txt",
            "uploads/../../outside.txt",
            "./ok.txt",
            "a/./b",
            "..",
            "../",
            "a\\..\\..\\outside.txt",
            "a\0b",
        ] {
            let bad = Path::new(bad);
            assert!(store.upload(bad, &body).await.is_err(), "upload {bad:?}");
            assert!(store.get(bad).await.is_err(), "get {bad:?}");
            assert!(store.get_stream(bad).await.is_err(), "get_stream {bad:?}");
            assert!(store.delete(bad).await.is_err(), "delete {bad:?}");
            assert!(store.exists(bad).await.is_err(), "exists {bad:?}");
            assert!(store.stat(bad).await.is_err(), "stat {bad:?}");
            assert!(store.list(bad, true).await.is_err(), "list {bad:?}");
            assert!(store.rename(ok, bad).await.is_err(), "rename to {bad:?}");
            assert!(store.copy(bad, ok).await.is_err(), "copy from {bad:?}");
        }
        assert_eq!(
            std::fs::read_to_string(tree.root.join("outside.txt")).unwrap(),
            "secret"
        );

        // Plain keys, the root and directory keys behave as before.
        store.upload(Path::new("/a/b.txt"), &body).await.unwrap();
        assert!(tree.root.join("root/a/b.txt").exists());
        assert!(store.exists(Path::new("a/")).await.unwrap());
        assert!(!store.list(Path::new(""), true).await.unwrap().is_empty());
        store.delete(Path::new("a/b.txt")).await.unwrap();
        store.delete(Path::new("a/")).await.unwrap();
        assert!(!tree.root.join("root/a").exists());
    }
}
