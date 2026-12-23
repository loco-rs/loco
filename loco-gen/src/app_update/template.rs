//! `loco new`, replayed: the operations its script makes (recorded from the
//! `loco` crate) over its templates, with the settings they read.

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

use rand::{distr::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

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
    pub kamal: bool,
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
    /// `server`, `client` or `inertia`.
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

/// `loco new`'s files by their path, and what its script copies for every
/// choice (`loco_new::generator::operations`).
#[derive(Debug, Default, Deserialize)]
pub struct Templates {
    pub lists: Vec<Vec<Vec<String>>>,
    pub keys: BTreeMap<String, usize>,
    #[serde(skip)]
    pub files: BTreeMap<String, Cow<'static, [u8]>>,
}

impl Templates {
    /// The operations as `json`, over `files`.
    ///
    /// # Errors
    ///
    /// When `json` is not a record of operations.
    pub fn new(json: &str, files: BTreeMap<String, Cow<'static, [u8]>>) -> Result<Self> {
        let mut templates: Self = serde_json::from_str(json).map_err(template_error)?;
        templates.files = files;
        Ok(templates)
    }

    fn file(&self, path: &str) -> Result<&[u8]> {
        self.files
            .get(path)
            .map(AsRef::as_ref)
            .ok_or_else(|| template_error(format!("no file {path}")))
    }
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
    templates: &Templates,
    from: &str,
    to: &str,
    render: bool,
    settings: &Settings,
) -> Result<()> {
    let prefix = format!("{from}/");
    let mut found = false;
    for (path, contents) in &templates.files {
        if let Some(rest) = path.strip_prefix(&prefix) {
            found = true;
            put(out, contents, &format!("{to}/{rest}"), render, settings)?;
        }
    }
    if found {
        Ok(())
    } else {
        Err(template_error(format!("no directory {from}")))
    }
}

/// What `loco new` writes for `settings`.
///
/// # Errors
///
/// When a template cannot be rendered.
pub fn render(templates: &Templates, settings: &Settings) -> Result<Rendered> {
    let key = format!(
        "{}|{}|{}|{}{}{}{}{}",
        settings.db.is_some(),
        settings.background.is_some(),
        settings.asset.as_ref().map_or("none", |a| a.kind),
        u8::from(settings.auth),
        u8::from(settings.mailer),
        u8::from(settings.initializers.is_some()),
        u8::from(settings.os == "windows"),
        u8::from(settings.kamal),
    );
    let list = templates
        .keys
        .get(&key)
        .and_then(|at| templates.lists.get(*at))
        .ok_or_else(|| template_error(format!("no template list for {key}")))?;

    let mut out = Rendered::new();
    let mut authentication = false;
    for op in list {
        let arg = |n: usize| op.get(n).map_or("", String::as_str);
        match arg(0) {
            "file" | "template" => put(
                &mut out,
                templates.file(arg(1))?,
                arg(1),
                arg(0) == "template",
                settings,
            )?,
            "create" => {
                out.insert(arg(1).to_string(), arg(2).as_bytes().to_vec());
            }
            "dir" => replay_dir(&mut out, templates, arg(1), arg(1), false, settings)?,
            "dir_to" => replay_dir(&mut out, templates, arg(1), arg(2), false, settings)?,
            "template_to" => {
                let source =
                    std::str::from_utf8(templates.file(arg(1))?).map_err(template_error)?;
                let rendered = render_template(source, settings)?;
                out.insert(arg(2).to_string(), rendered.into_bytes());
            }
            "template_dir" => replay_dir(&mut out, templates, arg(1), arg(1), true, settings)?,
            // The script runs it last: it reads the files written before it.
            "authentication" => authentication = true,
            other => return Err(template_error(format!("unknown operation {other}"))),
        }
    }
    if authentication {
        add_authentication(&mut out, &settings.module_name)?;
    }
    Ok(out)
}

/// `generate authentication` on the files rendered so far, as `loco new` does.
fn add_authentication(out: &mut Rendered, app_name: &str) -> Result<()> {
    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .map_err(template_error)?;
    write_all(out, &tree.root)?;
    let app = crate::AppInfo {
        app_name: app_name.to_string(),
        working_dir: tree.root.clone(),
    };
    let rrgen = crate::RRgen::with_working_dir(&tree.root).quiet();
    crate::generate(&rrgen, crate::Component::Authentication {}, &app)?;
    *out = read_all(&tree.root)?;
    Ok(())
}

/// Every file under `root`, by its path from there with `/` separators.
///
/// # Errors
///
/// When a file cannot be read.
pub fn read_all(root: &Path) -> Result<Rendered> {
    let mut found = Rendered::new();
    let mut pending = vec![std::path::PathBuf::new()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(root.join(&dir))? {
            let entry = entry?;
            let path = dir.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else {
                let name = path.to_string_lossy().replace('\\', "/");
                found.insert(name, fs::read(entry.path())?);
            }
        }
    }
    Ok(found)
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
