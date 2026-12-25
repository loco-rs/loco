//! Finds and renders a mail's templates, where Rails keeps them: one file per
//! part and action, in a folder named after the mailer, wrapped in a layout.
//!
//! ```text
//! assets/views/layouts/mailer.html.tera
//! assets/views/layouts/mailer.text.tera
//! assets/views/post_mailer/updated.html.tera
//! assets/views/post_mailer/updated.text.tera
//! ```
//!
//! A mail has an html part, a text part, or both. A template that does not
//! `{% extends %}` anything is wrapped in the layout, which holds a
//! `{% block content %}`; one that extends is rendered as it is.
//!
//! A release build reads and parses a mail's templates once, as it does the
//! views. A debug build does so for every mail, so an edit shows at once.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, PoisonError, RwLock},
};

use serde_json::Value;
use tera::{Context, Tera};

use crate::{Error, Result};

/// Where the templates live, relative to the app's root.
pub const VIEWS_DIR: &str = "assets/views";

/// The layouts' folder inside [`VIEWS_DIR`].
const LAYOUTS_DIR: &str = "layouts";

/// The html and text parts of one mail.
#[derive(Debug, Default)]
pub struct Parts {
    pub html: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Copy)]
enum Kind {
    Html,
    Text,
}

impl Kind {
    const fn ext(self) -> &'static str {
        match self {
            Self::Html => "html.tera",
            Self::Text => "text.tera",
        }
    }
}

/// Renders `<mailer>/<action>` in both parts that exist.
///
/// # Errors
/// When the mail has neither part, a named layout is missing, or a template
/// fails to parse or render.
pub fn render(mailer: &str, action: &str, layout: Option<&str>, locals: &Value) -> Result<Parts> {
    static KEPT: Kept = Kept(RwLock::new(None));
    let root = Path::new(VIEWS_DIR);
    let mail = if cfg!(debug_assertions) {
        Arc::new(parse(root, mailer, action, layout)?)
    } else {
        KEPT.get(root, mailer, action, layout)?
    };
    mail.render(mailer, action, locals)
}

/// The templates of one mail, parsed.
struct Mail {
    html: Option<Part>,
    text: Option<Part>,
}

/// One part's template, and the layouts it may extend.
struct Part {
    tera: Tera,
    name: String,
}

impl Mail {
    fn render(&self, mailer: &str, action: &str, locals: &Value) -> Result<Parts> {
        let context = Context::from_serialize(locals)
            .map_err(|e| Error::Message(format!("{mailer}#{action}: bad locals: {e}")))?;
        let part = |part: &Option<Part>| {
            part.as_ref()
                .map(|part| part.tera.render(&part.name, &context))
                .transpose()
                .map_err(|e| Error::Message(format!("{mailer}#{action}: {e}")))
        };
        Ok(Parts {
            html: part(&self.html)?,
            text: part(&self.text)?,
        })
    }
}

/// The mails parsed so far, by mailer, action and layout.
struct Kept(RwLock<Option<HashMap<String, Arc<Mail>>>>);

impl Kept {
    /// Parses a mail the first time it is asked for. A mail that cannot be
    /// parsed is not kept.
    fn get(
        &self,
        root: &Path,
        mailer: &str,
        action: &str,
        layout: Option<&str>,
    ) -> Result<Arc<Mail>> {
        let key = format!("{mailer}\0{action}\0{}", layout.unwrap_or("\0"));
        let kept = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let known = kept.as_ref().and_then(|kept| kept.get(&key).cloned());
        drop(kept);
        if let Some(mail) = known {
            return Ok(mail);
        }
        let mail = Arc::new(parse(root, mailer, action, layout)?);
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_default()
            .insert(key, mail.clone());
        Ok(mail)
    }
}

fn parse(root: &Path, mailer: &str, action: &str, layout: Option<&str>) -> Result<Mail> {
    let html = parse_part(root, mailer, action, layout, Kind::Html)?;
    let text = parse_part(root, mailer, action, layout, Kind::Text)?;
    if html.is_none() && text.is_none() {
        return Err(Error::Message(format!(
            "missing templates for {mailer}#{action}: add {} or {}",
            template_path(root, mailer, action, Kind::Html).display(),
            template_path(root, mailer, action, Kind::Text).display(),
        )));
    }
    Ok(Mail { html, text })
}

fn template_path(root: &Path, mailer: &str, action: &str, kind: Kind) -> PathBuf {
    root.join(mailer).join(format!("{action}.{}", kind.ext()))
}

fn parse_part(
    root: &Path,
    mailer: &str,
    action: &str,
    layout: Option<&str>,
    kind: Kind,
) -> Result<Option<Part>> {
    let path = template_path(root, mailer, action, kind);
    let name = format!("{mailer}/{action}.{}", kind.ext());
    let Some(source) = read_optional(&path)?.or_else(|| embedded(&name)) else {
        return Ok(None);
    };

    let mut tera = crate::tera::instance();
    // The suffix decides: the html parts escape what they interpolate, the
    // text parts do not.
    tera.autoescape_on([".html.tera"]);

    let mut templates = layout_files(root, kind)?;
    let wrapped = match layout {
        Some(layout) if !extends(&source) => {
            let layout_name = format!("{LAYOUTS_DIR}/{layout}.{}", kind.ext());
            let present = templates.iter().any(|(n, _)| *n == layout_name);
            if !present && layout != super::mail::DEFAULT_LAYOUT {
                return Err(Error::Message(format!(
                    "{mailer}#{action}: layout `{layout}` not found; add {}",
                    root.join(&layout_name).display()
                )));
            }
            present.then(|| {
                format!(
                    "{{% extends \"{layout_name}\" %}}{{% block content %}}{source}{{% endblock content %}}"
                )
            })
        }
        _ => None,
    };
    templates.push((name.clone(), wrapped.unwrap_or(source)));
    tera.add_raw_templates(templates)
        .map_err(|e| Error::Message(format!("{mailer}#{action}: {e}")))?;
    Ok(Some(Part { tera, name }))
}

/// Whether the template inherits from another one already.
fn extends(source: &str) -> bool {
    let trimmed = source.trim_start();
    trimmed.starts_with("{% extends") || trimmed.starts_with("{%- extends")
}

/// Every file of this kind under `layouts/`, by its path from the views root.
fn layout_files(root: &Path, kind: Kind) -> Result<Vec<(String, String)>> {
    let dir = root.join(LAYOUTS_DIR);
    let mut out = Vec::new();
    let suffix = format!(".{}", kind.ext());
    let Ok(entries) = std::fs::read_dir(&dir) else {
        out.extend(embedded_layouts(&suffix));
        return Ok(out);
    };
    let mut names: Vec<_> = entries
        .filter_map(std::result::Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(&suffix))
        .collect();
    names.sort();
    for file in names {
        let source = std::fs::read_to_string(dir.join(&file))?;
        out.push((format!("{LAYOUTS_DIR}/{file}"), source));
    }
    for (name, source) in embedded_layouts(&suffix) {
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, source));
        }
    }
    Ok(out)
}

/// A template compiled into the binary, in builds that embed their assets.
#[cfg(feature = "embedded-assets")]
fn embedded(key: &str) -> Option<String> {
    crate::controller::views::engine_embedded::embedded_template(key).map(str::to_string)
}

#[cfg(not(feature = "embedded-assets"))]
fn embedded(_key: &str) -> Option<String> {
    None
}

#[cfg(feature = "embedded-assets")]
fn embedded_layouts(suffix: &str) -> Vec<(String, String)> {
    crate::controller::views::engine_embedded::embedded_templates_under(&format!("{LAYOUTS_DIR}/"))
        .into_iter()
        .filter(|(key, _)| key.ends_with(suffix))
        .map(|(key, source)| (key, source.to_string()))
        .collect()
}

#[cfg(not(feature = "embedded-assets"))]
fn embedded_layouts(_suffix: &str) -> Vec<(String, String)> {
    Vec::new()
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn render_in(
        root: &Path,
        mailer: &str,
        action: &str,
        layout: Option<&str>,
        locals: &Value,
    ) -> Result<Parts> {
        parse(root, mailer, action, layout)?.render(mailer, action, locals)
    }

    #[test]
    fn a_kept_mail_is_parsed_once_for_each_layout() {
        let tree = views();
        let kept = Kept(RwLock::new(None));
        let get = |action, layout| kept.get(&tree.root, "post_mailer", action, layout);

        // A mail that is not there yet is looked for again.
        assert!(get("late", None).is_err());
        std::fs::write(tree.root.join("post_mailer/late.text.tera"), "late").unwrap();
        assert!(get("late", None).is_ok());

        let first = get("updated", Some("mailer")).unwrap();
        let bare = get("updated", None).unwrap();
        std::fs::remove_dir_all(&tree.root).unwrap();
        assert!(Arc::ptr_eq(
            &first,
            &get("updated", Some("mailer")).unwrap()
        ));

        let locals = json!({"name": "Ann"});
        let html = |mail: Arc<Mail>| {
            let parts = mail.render("post_mailer", "updated", &locals).unwrap();
            parts.html.unwrap()
        };
        assert_eq!(html(first), "<main><p>Hi Ann</p></main>");
        assert_eq!(html(bare), "<p>Hi Ann</p>");
    }

    fn views() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default()
            .add_file(
                "layouts/mailer.html.tera",
                "<main>{% block content %}{% endblock content %}</main>",
            )
            .add_file(
                "layouts/mailer.text.tera",
                "{% block content %}{% endblock content %}\n--\nBlog",
            )
            .add_file("post_mailer/updated.html.tera", "<p>Hi {{ name }}</p>")
            .add_file("post_mailer/updated.text.tera", "Hi {{ name }}")
            .add_file(
                "post_mailer/extended.html.tera",
                "{% extends \"layouts/mailer.html.tera\" %}{% block content %}own{% endblock content %}",
            )
            .add_file("post_mailer/plain.text.tera", "just text")
            .create()
            .unwrap()
    }

    #[test]
    fn both_parts_are_wrapped_in_the_layout() {
        let tree = views();
        let parts = render_in(
            &tree.root,
            "post_mailer",
            "updated",
            Some("mailer"),
            &json!({"name": "Ann"}),
        )
        .unwrap();
        assert_eq!(parts.html.unwrap(), "<main><p>Hi Ann</p></main>");
        assert_eq!(parts.text.unwrap(), "Hi Ann\n--\nBlog");
    }

    #[test]
    fn html_escapes_and_text_does_not() {
        let tree = views();
        let parts = render_in(
            &tree.root,
            "post_mailer",
            "updated",
            None,
            &json!({"name": "<b>&"}),
        )
        .unwrap();
        assert_eq!(parts.html.unwrap(), "<p>Hi &lt;b&gt;&amp;</p>");
        assert_eq!(parts.text.unwrap(), "Hi <b>&");
    }

    #[test]
    fn a_template_that_extends_is_not_wrapped_again() {
        let tree = views();
        let parts = render_in(
            &tree.root,
            "post_mailer",
            "extended",
            Some("mailer"),
            &json!({}),
        )
        .unwrap();
        assert_eq!(parts.html.unwrap(), "<main>own</main>");
        assert!(parts.text.is_none());
    }

    #[test]
    fn a_mail_may_have_one_part() {
        let tree = views();
        let parts = render_in(&tree.root, "post_mailer", "plain", None, &json!({})).unwrap();
        assert!(parts.html.is_none());
        assert_eq!(parts.text.unwrap(), "just text");
    }

    #[test]
    fn no_template_is_an_error_naming_the_files() {
        let tree = views();
        let err = render_in(&tree.root, "post_mailer", "nope", None, &json!({})).unwrap_err();
        assert!(err.to_string().contains("nope.html.tera"), "{err}");
    }

    #[test]
    fn a_named_layout_that_is_missing_is_an_error() {
        let tree = views();
        let err = render_in(
            &tree.root,
            "post_mailer",
            "updated",
            Some("fancy"),
            &json!({"name": "Ann"}),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("layout `fancy` not found"),
            "{err}"
        );
    }
}
