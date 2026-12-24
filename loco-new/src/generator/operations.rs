//! What the script copies, for every choice it can be asked.
//!
//! `cargo loco app update` compares an app with what `loco new` would write. It
//! cannot run the script inside the app (`rhai` would become part of it, and
//! breaks `string + &other` there), so it is recorded here into
//! `operations.json`, which `loco-gen` replays.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use serde::Serialize;

use crate::{
    generator::{
        executer::{self, Executer},
        Generator,
    },
    settings::{Initializers, Settings},
    wizard::{AssetsOption, BackgroundOption, DBOption},
    OS,
};

/// One operation: its name and arguments.
pub type Operation = Vec<String>;

/// The distinct operations, the distinct lists of them (by index), and which
/// list each [`key`] takes.
#[derive(Debug, Default, Serialize)]
pub struct Operations {
    pub operations: Vec<Operation>,
    pub lists: Vec<Vec<usize>>,
    pub keys: BTreeMap<String, usize>,
}

/// What the files of a rendering depend on, as `loco-gen` computes it too.
#[must_use]
pub fn key(settings: &Settings) -> String {
    let asset = settings.asset.as_ref().map_or("none", |a| match a.kind {
        AssetsOption::Serverside => "server",
        AssetsOption::Clientside => "client",
        AssetsOption::Inertia => "inertia",
        AssetsOption::None => "none",
    });
    format!(
        "{}|{}|{asset}|{}{}{}{}{}",
        settings.db.is_some(),
        settings.background.is_some(),
        u8::from(settings.auth),
        u8::from(settings.mailer),
        u8::from(settings.initializers.is_some()),
        u8::from(settings.os == OS::Windows),
        u8::from(settings.kamal),
    )
}

#[derive(Default)]
struct Recorder(Mutex<Vec<Operation>>);

struct Handle(Arc<Recorder>);

impl Handle {
    fn push(&self, op: &[&str]) {
        self.0
             .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(op.iter().map(ToString::to_string).collect());
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Executer for Handle {
    fn copy_file(&self, path: &Path) -> executer::Result<PathBuf> {
        self.push(&["file", &text(path)]);
        Ok(path.to_path_buf())
    }
    fn create_file(&self, path: &Path, content: String) -> executer::Result<PathBuf> {
        self.push(&["create", &text(path), &content]);
        Ok(path.to_path_buf())
    }
    fn authentication(&self, _app_name: &str) -> executer::Result<()> {
        self.push(&["authentication"]);
        Ok(())
    }
    fn copy_dir(&self, path: &Path) -> executer::Result<()> {
        self.push(&["dir", &text(path)]);
        Ok(())
    }
    fn copy_dir_to(&self, from: &Path, to: &Path) -> executer::Result<()> {
        self.push(&["dir_to", &text(from), &text(to)]);
        Ok(())
    }
    fn copy_template(&self, path: &Path, _: &Settings) -> executer::Result<()> {
        self.push(&["template", &text(path)]);
        Ok(())
    }
    fn copy_template_to(&self, from: &Path, to: &Path, _: &Settings) -> executer::Result<()> {
        self.push(&["template_to", &text(from), &text(to)]);
        Ok(())
    }
    fn copy_template_dir(&self, path: &Path, _: &Settings) -> executer::Result<()> {
        self.push(&["template_dir", &text(path)]);
        Ok(())
    }
}

/// Where `item` is in `all`, added when it is new.
fn index_of<T: PartialEq>(all: &mut Vec<T>, item: T) -> usize {
    all.iter().position(|it| *it == item).unwrap_or_else(|| {
        all.push(item);
        all.len() - 1
    })
}

/// Runs the script once for every choice.
///
/// # Errors
///
/// When the script fails, or the files turn out to depend on more than [`key`].
pub fn record() -> crate::Result<Operations> {
    let mut found = Operations::default();
    for db in [DBOption::Sqlite, DBOption::Postgres, DBOption::None] {
        for background in [
            None,
            Some(BackgroundOption::Async),
            Some(BackgroundOption::QueueRedis),
            Some(BackgroundOption::QueuePostgres),
            Some(BackgroundOption::QueueSqlite),
            Some(BackgroundOption::Blocking),
        ] {
            for asset in [
                AssetsOption::Serverside,
                AssetsOption::Clientside,
                AssetsOption::Inertia,
                AssetsOption::None,
            ] {
                // auth, mailer, view engine, windows, kamal
                for bits in 0..32_u8 {
                    let flag = |bit: u8| bits & (1 << bit) != 0;
                    let settings = Settings {
                        db: db.clone().into(),
                        background: background.clone().and_then(Into::into),
                        asset: asset.clone().into(),
                        auth: flag(0),
                        mailer: flag(1),
                        initializers: flag(2).then_some(Initializers { view_engine: true }),
                        os: if flag(3) { OS::Windows } else { OS::Linux },
                        kamal: flag(4),
                        ..Settings::default()
                    };
                    let key = key(&settings);
                    let recorder = Arc::new(Recorder::default());
                    Generator::new(Arc::new(Handle(recorder.clone())), settings).run()?;
                    let ops = recorder
                        .0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    let ops: Vec<usize> = ops
                        .into_iter()
                        .map(|op| index_of(&mut found.operations, op))
                        .collect();
                    let at = index_of(&mut found.lists, ops);
                    if found
                        .keys
                        .insert(key.clone(), at)
                        .is_some_and(|old| old != at)
                    {
                        return Err(crate::Error::msg(format!(
                            "the script's files depend on more than the key {key}"
                        )));
                    }
                }
            }
        }
    }
    Ok(found)
}
