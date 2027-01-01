//! This module defines a template rendering mechanism for generating email
//! content using Tera templates.
//!
//! The mailer template system supports full Tera template features, including:
//! - Template inheritance with `{% extends %}` and `{% block %}`
//! - Template includes with `{% include %}`
//! - Shared templates across multiple mailers
//! - Loco's built-in Tera filters (the same set available to inline views)
//!
//! # Basic Usage
//!
//! ```rust,ignore (needs an app)
//! use include_dir::{include_dir, Dir};
//! use loco_rs::mailer::template::Template;
//!
//! static welcome: Dir<'_> = include_dir!("src/mailers/auth/welcome");
//! let args = serde_json::json!({"name": "framework"});
//! let template = Template::new(&welcome)?;
//! let content = template.render(&args)?;
//! ```
//!
//! # Template Inheritance
//!
//! Templates can extend other templates using Tera's inheritance syntax:
//!
//! **base.t** (shared template):
//! ```tera
//! <!DOCTYPE html>
//! <html>
//! <head><title>{% block title %}Email{% endblock %}</title></head>
//! <body>
//!     {% block body %}{% endblock %}
//! </body>
//! </html>
//! ```
//!
//! **html.t** (mailer-specific template):
//! ```tera
//! {% extends "base.t" %}
//! {% block title %}Welcome Email{% endblock %}
//! {% block body %}
//! <h1>Hello {{ name }}!</h1>
//! {% endblock %}
//! ```
//!
//! # Shared Templates Across Mailers
//!
//! Multiple mailers can share common templates (e.g., a base HTML layout):
//!
//! ```rust,ignore (needs an app)
//! use include_dir::{include_dir, Dir};
//! use loco_rs::mailer::template::Template;
//!
//! // Shared base template directory
//! static shared_base: Dir<'_> = include_dir!("src/mailers/shared");
//!
//! // Welcome mailer templates
//! static welcome: Dir<'_> = include_dir!("src/mailers/auth/welcome");
//!
//! // Both mailers can use the shared base template
//! let welcome_template = Template::new_with_shared(&welcome, &[&shared_base])?;
//! ```
//!
//! Templates from shared directories are loaded first, then templates from the
//! main directory. This means mailer-specific templates can extend templates
//! from shared directories, and override any templates with the same name.
//!
//! # Required Template Files
//!
//! Each mailer template directory must contain three files:
//! - `subject.t` - Email subject line template
//! - `html.t` - HTML email body template
//! - `text.t` - Plain text email body template

use std::sync::{Arc, PoisonError, RwLock};

use include_dir::Dir;
use tera::{Context, Tera};

use crate::{errors::Error, Result};

/// The filename for the subject template file.
const SUBJECT: &str = "subject.t";
/// The filename for the HTML template file.
const HTML: &str = "html.t";
/// The filename for the plain text template file.
const TEXT: &str = "text.t";

/// A structure representing the content of an email, including subject, text,
/// and HTML.
#[derive(Clone, Debug)]
pub struct Content {
    pub subject: String,
    pub text: String,
    pub html: String,
}

/// A structure for managing template rendering using Tera.
///
/// It holds a fully initialized [`Tera`] instance with every template from the
/// mailer directory (and any shared directories) loaded, so it supports
/// template inheritance, blocks, and extends, alongside Loco's built-in filters.
#[derive(Debug)]
pub struct Template {
    /// The Tera instance with all templates from the directory loaded.
    tera: Arc<Tera>,
}

/// The templates parsed so far. They are part of the binary, so an app has as
/// many as it has mailers, and the same files always parse to the same.
static PARSED: RwLock<Vec<Parsed>> = RwLock::new(Vec::new());

/// How many are kept, for a program that builds its directories as it runs.
const MOST_PARSED: usize = 256;

struct Parsed {
    /// Every file, by name, in the order it was loaded.
    files: Vec<(String, Vec<u8>)>,
    tera: Arc<Tera>,
}

impl Parsed {
    fn is_from(&self, files: &[(&str, &[u8])]) -> bool {
        self.files.len() == files.len()
            && self
                .files
                .iter()
                .zip(files)
                .all(|((name, content), (n, c))| name == n && content == c)
    }
}

impl Template {
    /// Creates a new `Template` instance from the provided directory.
    ///
    /// Initializes a Tera instance with all templates from the directory,
    /// enabling template inheritance, blocks, and extends.
    ///
    /// # Errors
    ///
    /// Returns an error if a required template file is missing, a template's
    /// syntax is invalid, or an inheritance chain cannot be built (e.g. a
    /// template extends a non-existent parent).
    #[allow(dead_code)] // used for tests / backwards compatibility
    pub fn new(dir: &Dir<'_>) -> Result<Self> {
        Self::new_with_shared(dir, &[])
    }

    /// Creates a new `Template` instance from the provided directory and
    /// optional shared template directories.
    ///
    /// This allows multiple mailers to share common templates (e.g. a base HTML
    /// layout). Templates from shared directories are loaded first, then
    /// templates from the main directory. This means templates in the main
    /// directory can extend templates from shared directories, and override any
    /// templates with the same name from shared directories.
    ///
    /// # Errors
    ///
    /// Returns an error if a required template file is missing, a template's
    /// syntax is invalid, or an inheritance chain cannot be built (e.g. a
    /// template extends a non-existent parent).
    pub fn new_with_shared(dir: &Dir<'_>, shared_dirs: &[&Dir<'_>]) -> Result<Self> {
        // Templates from shared directories come first, so mailer-specific
        // templates can extend them, and override one with the same name.
        let mut files = Vec::new();
        for dir in shared_dirs.iter().copied().chain([dir]) {
            Self::list_files(&mut files, dir)?;
        }
        let parsed = PARSED.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = parsed.iter().find(|parsed| parsed.is_from(&files)) {
            return Ok(Self {
                tera: known.tera.clone(),
            });
        }
        drop(parsed);

        // Start from Loco's standard Tera instance so mailer templates keep
        // access to the built-in filters (the same set inline views get),
        // rather than a bare `Tera::default()`.
        let mut tera = crate::tera::instance();
        // Tera 2 resolves inheritance, blocks and `extends` as templates are
        // added, so there is no separate chain-building step.
        for (name, content) in &files {
            tera.add_raw_template(name, &String::from_utf8_lossy(content))
                .map_err(|e| Error::Message(format!("failed to add template '{name}': {e}")))?;
        }
        let tera = Arc::new(tera);

        let mut parsed = PARSED.write().unwrap_or_else(PoisonError::into_inner);
        if parsed.len() < MOST_PARSED && !parsed.iter().any(|parsed| parsed.is_from(&files)) {
            parsed.push(Parsed {
                files: files
                    .iter()
                    .map(|(name, content)| ((*name).to_string(), content.to_vec()))
                    .collect(),
                tera: tera.clone(),
            });
        }
        drop(parsed);
        Ok(Self { tera })
    }

    /// Adds the template files of a directory to `files`.
    ///
    /// Templates are registered by their filename, so they can reference each
    /// other by simple names (e.g. `{% extends "base.t" %}`).
    fn list_files<'a>(files: &mut Vec<(&'a str, &'a [u8])>, dir: &'a Dir<'a>) -> Result<()> {
        for entry in dir.files() {
            let path = entry.path();
            // Use the filename (last component) as the template name so
            // templates can reference each other by simple names.
            let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
                Error::Message(format!("invalid template path: {}", path.to_string_lossy()))
            })?;
            files.push((name, entry.contents()));
        }
        Ok(())
    }

    /// Renders the email content based on the provided locals using the
    /// embedded templates.
    ///
    /// # Errors
    ///
    /// Returns an error if a required template file is missing or rendering
    /// fails.
    pub fn render(&self, locals: &serde_json::Value) -> Result<Content> {
        let context = Context::from_serialize(locals)
            .map_err(|e| Error::Message(format!("failed to create template context: {e}")))?;

        // A subject is one header line: the newline that ends `subject.t` is not part of it.
        let subject = self
            .tera
            .render(SUBJECT, &context)
            .map_err(|e| Error::Message(format!("failed to render subject template: {e}")))?
            .trim()
            .to_string();

        let text = self
            .tera
            .render(TEXT, &context)
            .map_err(|e| Error::Message(format!("failed to render text template: {e}")))?;

        let html = self
            .tera
            .render(HTML, &context)
            .map_err(|e| Error::Message(format!("failed to render html template: {e}")))?;

        Ok(Content {
            subject,
            text,
            html,
        })
    }
}

#[cfg(test)]
mod tests {

    use include_dir::include_dir;
    use insta::assert_debug_snapshot;

    use super::*;

    static TEST_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/test");
    static INHERITANCE_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/inheritance");
    static INVALID_INHERITANCE_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/invalid_inheritance");
    static SHARED_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/shared");
    static WELCOME_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/welcome");
    static RESET_PASSWORD_TEMPLATE_DIR: include_dir::Dir<'_> =
        include_dir!("$CARGO_MANIFEST_DIR/../tests/fixtures/email_template/reset_password");

    #[test]
    fn can_render_template() {
        let args = serde_json::json!({
            "verifyToken": "1111-2222-3333-4444",
            "name": "Can render test template",
        });
        let template = Template::new(&TEST_TEMPLATE_DIR).unwrap();
        assert_debug_snapshot!(template.render(&args));
    }

    #[test]
    fn a_directory_is_parsed_once() -> Result<()> {
        let first = Template::new(&TEST_TEMPLATE_DIR)?;
        let again = Template::new(&TEST_TEMPLATE_DIR)?;
        assert!(Arc::ptr_eq(&first.tera, &again.tera));

        // The same directory with other shared ones is another set of files.
        let shared = Template::new_with_shared(&TEST_TEMPLATE_DIR, &[&SHARED_TEMPLATE_DIR])?;
        assert!(!Arc::ptr_eq(&first.tera, &shared.tera));
        Ok(())
    }

    #[test]
    fn the_subject_has_no_trailing_newline() -> Result<()> {
        let args = serde_json::json!({ "name": "Ann", "verifyToken": "t" });
        let content = Template::new(&TEST_TEMPLATE_DIR)?.render(&args)?;
        assert_eq!(content.subject, "Test Ann");
        Ok(())
    }

    #[test]
    fn can_render_template_with_inheritance() -> Result<()> {
        let args = serde_json::json!({
            "verifyToken": "ABC-123-XYZ",
            "name": "Test User",
        });
        let template = Template::new(&INHERITANCE_TEMPLATE_DIR)?;
        assert_debug_snapshot!(template.render(&args)?);
        Ok(())
    }

    /// `get_env` was a Tera 1 built-in and is used by real mailer templates to
    /// pull hostnames/URLs at send time. Tera 2 dropped it, so Loco registers
    /// its own — this pins the parity for the mailer render path.
    #[test]
    fn get_env_is_available_in_mailer_templates() {
        let mut tera = crate::tera::instance();
        tera.add_raw_template(
            "t",
            r#"{{ get_env(name="LOCO_MAILER_NOPE", default="https://example.test") }}"#,
        )
        .unwrap();
        let ctx = tera::Context::from_serialize(&serde_json::json!({})).unwrap();
        assert_eq!(tera.render("t", &ctx).unwrap(), "https://example.test");
    }

    /// Tera 2 errors on undefined variables where Tera 1 rendered them empty.
    /// This is a real behaviour change for templates with optional fields, so
    /// pin it explicitly rather than let it surprise someone at send time.
    #[test]
    fn undefined_variables_now_error_instead_of_rendering_empty() {
        let mut tera = crate::tera::instance();
        tera.add_raw_template("t", "Hello {{ missing }}").unwrap();
        let ctx = tera::Context::from_serialize(&serde_json::json!({})).unwrap();

        let err = tera
            .render("t", &ctx)
            .expect_err("Tera 2 must reject undefined variables");
        assert!(
            err.to_string().contains("missing"),
            "error should name the missing variable, got: {err}"
        );
    }

    /// The documented escape hatch for the change above: `| default(...)` keeps
    /// optional fields working.
    #[test]
    fn undefined_variables_can_be_defaulted() {
        let mut tera = crate::tera::instance();
        tera.add_raw_template("t", "Hello {{ missing | default(value='there') }}")
            .unwrap();
        let ctx = tera::Context::from_serialize(&serde_json::json!({})).unwrap();
        assert_eq!(tera.render("t", &ctx).unwrap(), "Hello there");
    }

    #[test]
    fn fails_when_extending_nonexistent_template() {
        // Creating a template that extends a non-existent parent should fail
        // during initialization, when inheritance chains are built.
        let result = Template::new(&INVALID_INHERITANCE_TEMPLATE_DIR);

        assert!(
            result.is_err(),
            "Template::new should fail when extending a non-existent template"
        );

        let error_msg = result.unwrap_err().to_string();
        assert!(
            error_msg.contains("non_existent_base.t")
                || error_msg.contains("inheritance")
                || error_msg.contains("not found")
                || error_msg.contains("missing"),
            "Error message should mention the missing template or inheritance issue. Got: {error_msg}"
        );
    }

    #[test]
    fn can_use_shared_templates_across_mailers() -> Result<()> {
        let args = serde_json::json!({
            "name": "Test User",
        });

        // Welcome mailer using the shared base template.
        let welcome_template =
            Template::new_with_shared(&WELCOME_TEMPLATE_DIR, &[&SHARED_TEMPLATE_DIR])?;
        assert_debug_snapshot!(welcome_template.render(&args)?);

        // Reset-password mailer using the same shared base template.
        let reset_args = serde_json::json!({
            "resetUrl": "https://example.com/reset?token=abc123",
        });
        let reset_template =
            Template::new_with_shared(&RESET_PASSWORD_TEMPLATE_DIR, &[&SHARED_TEMPLATE_DIR])?;
        assert_debug_snapshot!(reset_template.render(&reset_args)?);
        Ok(())
    }
}
