//! `loco new`, replayed: the operations its script makes (recorded by the build
//! script) over its templates, with the settings they read.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

use include_dir::{include_dir, Dir, DirEntry};
use rand::{distr::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

static TEMPLATES: Dir<'_> = include_dir!("$OUT_DIR/base_template");
const OPS: &str = include_str!(concat!(env!("OUT_DIR"), "/app_update_ops.json"));

/// The `loco-rs` requirement a generated app has: this release's.
pub const LOCO_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR")
);

/// What `loco new` was asked, in the shape its templates read
/// (`loco_new::settings::Settings`).
#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub package_name: String,
    pub module_name: String,
    pub db: Option<Db>,
    pub background: Option<Background>,
    pub asset: Option<Asset>,
    pub auth: bool,
    pub mailer: bool,
    pub initializers: Option<Initializers>,
    pub features: Features,
    pub loco_version_text: String,
    pub os: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Db {
    /// `sqlite` or `pg`.
    pub kind: &'static str,
    pub endpoint: &'static str,
}

impl Db {
    #[must_use]
    pub const fn sqlite() -> Self {
        Self {
            kind: "sqlite",
            endpoint: "sqlite://NAME_ENV.sqlite?mode=rwc",
        }
    }

    #[must_use]
    pub const fn postgres() -> Self {
        Self {
            kind: "pg",
            endpoint: "postgres://loco:loco@localhost:5432/NAME_ENV",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Background {
    pub mode: String,
    pub queue_kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Asset {
    /// `server` or `client`.
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Initializers {
    pub view_engine: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Features {
    pub default_features: bool,
    pub names: Vec<String>,
}

impl Features {
    pub(crate) fn add(&mut self, name: &str) {
        if !self.names.iter().any(|n| n == name) {
            self.names.push(name.to_string());
        }
    }
}

#[derive(Deserialize)]
struct Ops {
    lists: Vec<Vec<Vec<String>>>,
    keys: BTreeMap<String, usize>,
}

fn template_error(error: impl std::fmt::Display) -> Error {
    Error::Message(format!("cannot render the app templates: {error}"))
}

/// The files of one rendering, by their path in the app.
pub type Rendered = BTreeMap<String, Vec<u8>>;

fn render_template(source: &str, settings: &Settings) -> Result<String> {
    let mut tera = tera1::Tera::default();
    tera.register_filter(
        "random_string",
        |value: &tera1::Value, _: &HashMap<String, tera1::Value>| {
            let length = value
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| tera1::Error::msg("arg must be a number"))?;
            let random: String = rand::rng()
                .sample_iter(Alphanumeric)
                .take(length)
                .map(char::from)
                .collect();
            Ok(tera1::Value::String(random))
        },
    );
    let mut context = tera1::Context::new();
    context.insert("settings", settings);
    tera.render_str(source, &context).map_err(template_error)
}

fn files_under<'a>(dir: &'a Dir<'a>, found: &mut Vec<&'a include_dir::File<'a>>) {
    for entry in dir.entries() {
        match entry {
            DirEntry::Dir(dir) => files_under(dir, found),
            DirEntry::File(file) => found.push(file),
        }
    }
}

/// Puts the template at `source` into `out` as `to`; a `.t` file is rendered and
/// loses the suffix.
fn put(
    out: &mut Rendered,
    contents: &[u8],
    to: &str,
    render: bool,
    settings: &Settings,
) -> Result<()> {
    match to.strip_suffix(".t").filter(|_| render) {
        Some(to) => {
            let source = std::str::from_utf8(contents).map_err(template_error)?;
            out.insert(
                to.to_string(),
                render_template(source, settings)?.into_bytes(),
            );
        }
        None => {
            out.insert(to.to_string(), contents.to_vec());
        }
    }
    Ok(())
}

fn replay_dir(
    out: &mut Rendered,
    from: &str,
    to: &str,
    render: bool,
    settings: &Settings,
) -> Result<()> {
    let dir = TEMPLATES
        .get_dir(from)
        .ok_or_else(|| template_error(format!("no directory {from}")))?;
    let mut files = Vec::new();
    files_under(dir, &mut files);
    for file in files {
        let rest = file
            .path()
            .strip_prefix(Path::new(from))
            .map_err(template_error)?;
        let path = format!("{to}/{}", rest.to_string_lossy().replace('\\', "/"));
        put(out, file.contents(), &path, render, settings)?;
    }
    Ok(())
}

/// What `loco new` writes for `settings`.
///
/// # Errors
///
/// When a template cannot be rendered.
pub fn render(settings: &Settings) -> Result<Rendered> {
    let ops: Ops = serde_json::from_str(OPS).map_err(template_error)?;
    let key = format!(
        "{}|{}|{}|{}{}{}{}",
        settings.db.is_some(),
        settings.background.is_some(),
        settings.asset.as_ref().map_or("none", |a| a.kind),
        u8::from(settings.auth),
        u8::from(settings.mailer),
        u8::from(settings.initializers.is_some()),
        u8::from(settings.os == "windows"),
    );
    let list = ops
        .keys
        .get(&key)
        .and_then(|at| ops.lists.get(*at))
        .ok_or_else(|| template_error(format!("no template list for {key}")))?;

    let mut out = Rendered::new();
    for op in list {
        let arg = |n: usize| op.get(n).map_or("", String::as_str);
        match arg(0) {
            "file" | "template" => {
                let file = TEMPLATES
                    .get_file(arg(1))
                    .ok_or_else(|| template_error(format!("no file {}", arg(1))))?;
                put(
                    &mut out,
                    file.contents(),
                    arg(1),
                    arg(0) == "template",
                    settings,
                )?;
            }
            "create" => {
                out.insert(arg(1).to_string(), arg(2).as_bytes().to_vec());
            }
            "dir" => replay_dir(&mut out, arg(1), arg(1), false, settings)?,
            "dir_to" => replay_dir(&mut out, arg(1), arg(2), false, settings)?,
            "template_dir" => replay_dir(&mut out, arg(1), arg(1), true, settings)?,
            other => return Err(template_error(format!("unknown operation {other}"))),
        }
    }
    Ok(out)
}

/// Writes a rendering under `root`.
///
/// # Errors
///
/// When a file cannot be written.
pub fn write_all(rendered: &Rendered, root: &Path) -> Result<()> {
    for (path, content) in rendered {
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, content)?;
    }
    Ok(())
}
