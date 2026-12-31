//! `db::dump`: the rows of a model as the file `db::seed` reads.

use std::{
    fs::{self, File},
    io::{BufWriter, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use loco_orm::{fixtures::rows::Rows, migrate::reflect::Reflect as _, Db, Model};

use crate::{errors::Error, Result};

/// Write every row of `M` to a YAML file, which [`seed`](super::seed) loads back unchanged.
///
/// ```rust,ignore (needs an app)
/// async fn dump(ctx: &AppContext, base: &Path) -> Result<()> {
///     db::dump::<User>(&ctx.db, &base.join("users.yaml")).await
/// }
/// ```
///
/// The rows are in the order of their key; those of a model without a key are in no fixed order, so
/// two dumps of the same table may differ. They are read without the default scope of `M`, and
/// those that are soft-deleted are among them. A model of a single-table family writes the rows it reads:
/// the base class those of every subtype, each with its type. One statement reads
/// them all as they are written, so memory does not grow with the table, and the file is replaced when
/// the last one is written, so a failure leaves the old file as it was.
///
/// `M` needs `Deserialize`, as it does for `seed`, and no `Serialize`: each row is written from its
/// columns and read back before it goes in the file.
///
/// **The file holds what the table holds.** An `Encrypted` column is written as its ciphertext, which
/// `seed` reads where the same encryption keys are configured. Every other column is in plain
/// text, a password digest and an API key too: treat the file like a copy of the table.
///
/// # Errors
///
/// When a query fails or the file cannot be written, and, naming the column, when the file would
/// be incomplete: `M` does not declare a column of the table (one named in `ignored_columns` is
/// left out), or its `Deserialize` does not give the value back, as with `#[serde(skip)]`.
pub async fn dump<M>(db: &Db, path: &Path) -> Result<()>
where
    M: Model + serde::de::DeserializeOwned,
{
    nothing_is_left_out::<M>(db).await?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = Draft::beside(path)?;
    // The query's error and the file's are of two types.
    let mut written = Ok(());
    let read = Rows::new()
        .each_batch::<M>(db, |text| {
            written = file.write(text);
            written.is_ok()
        })
        .await;
    written?;
    read?;
    Ok(file.finish()?)
}

/// Refuse a table with values in a column that `M` does not declare: the file would lack them.
async fn nothing_is_left_out<M: Model>(db: &Db) -> Result<()> {
    let ignored = |name: &str| {
        M::IGNORED_COLUMNS
            && (M::IGNORED_COLUMN_NAMES.is_empty() || M::IGNORED_COLUMN_NAMES.contains(&name))
    };
    for column in db.schema().columns_of::<M>().await? {
        let name = column.name.as_str();
        if M::COLUMNS.iter().any(|declared| declared.name == name)
            || ignored(name)
            || column.generated.is_some()
        {
            continue;
        }
        if Rows::hold::<M>(db, name).await? {
            return Err(Error::coded(
                "undeclared_column",
                format!(
                    "`{table}.{name}` has values, and `{model}` does not declare it, so the file \
                     would lack them",
                    table = M::TABLE,
                    model = M::NAME,
                ),
                format!("add the field, or name it in `#[model(ignored_columns = [\"{name}\"])]`"),
            ));
        }
    }
    Ok(())
}

/// The file until it is complete: beside the one it replaces, and removed unless it does.
struct Draft<'a> {
    target: &'a Path,
    path: PathBuf,
    file: BufWriter<File>,
    empty: bool,
    done: bool,
}

impl<'a> Draft<'a> {
    fn beside(target: &'a Path) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = target.with_file_name(format!(".{name}.{}-{next}.tmp", std::process::id()));
        Ok(Self {
            target,
            file: BufWriter::new(File::create(&path)?),
            path,
            empty: true,
            done: false,
        })
    }

    fn write(&mut self, text: &str) -> std::io::Result<()> {
        self.empty = false;
        self.file.write_all(text.as_bytes())
    }

    fn finish(mut self) -> std::io::Result<()> {
        if self.empty {
            self.file.write_all(b"[]\n")?;
        }
        self.file.flush()?;
        self.file.get_ref().sync_all()?;
        fs::rename(&self.path, self.target)?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Draft<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = fs::remove_file(&self.path);
        }
    }
}
