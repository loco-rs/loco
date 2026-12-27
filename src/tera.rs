use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use tera::{Context, Kwargs, State, Tera, TeraResult, Value};

use crate::{credentials::Credentials, env_vars, Error, Result};

thread_local! {
    /// Set while a config file renders (see [`render_config_string`]): `get_env`
    /// records missing variables here instead of failing on the first one, so
    /// a deploy learns about all of them at once. Rendering is synchronous, so
    /// a thread-local is enough.
    static MISSING_ENV: RefCell<Option<BTreeSet<String>>> = const { RefCell::new(None) };
}

thread_local! {
    /// The credentials a config file may read with `credential(name=..)`
    /// while it renders; set by [`credential_scope`].
    static CREDENTIALS: RefCell<Option<(Credentials, String)>> = const { RefCell::new(None) };
}

/// What a config file reads its values from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Variable {
    /// `get_env(name="..")`
    Env(String),
    /// `credential(name="..")`
    Credential(String),
}

impl std::fmt::Display for Variable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Env(name) => write!(f, "environment variable `{name}`"),
            Self::Credential(name) => write!(f, "credential `{name}`"),
        }
    }
}

/// Variables and their values.
pub type Reads = BTreeMap<Variable, String>;

thread_local! {
    /// Set while a config file renders: the variables it read.
    static READS: RefCell<Option<Reads>> = const { RefCell::new(None) };
    /// Set while a config file renders again: the only variables there are.
    static REPLAY: RefCell<Option<Reads>> = const { RefCell::new(None) };
}

thread_local! {
    /// Set while a config renders without the environment, by
    /// [`render_config_defaults`].
    static DEFAULTS_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Notes that `variable` was read as `value`.
fn record(variable: Variable, value: &str) {
    READS.with_borrow_mut(|reads| {
        if let Some(reads) = reads {
            reads.insert(variable, value.to_string());
        }
    });
}

/// What `variable` holds while a config file renders again: `None` when none
/// does, `Some(None)` when the variable was not read the first time.
#[allow(clippy::option_option, reason = "both kinds of `None` are used")]
fn replayed(variable: &Variable) -> Option<Option<String>> {
    REPLAY.with_borrow(|reads| reads.as_ref().map(|reads| reads.get(variable).cloned()))
}

/// Makes `credentials` readable by `credential(name="a.b")` in config
/// templates until the guard drops. `file` names where they live, for the
/// error of a missing one.
#[must_use]
pub fn credential_scope(credentials: Credentials, file: &Path) -> CredentialScope {
    let previous = CREDENTIALS.with(|c| {
        c.borrow_mut()
            .replace((credentials, file.display().to_string()))
    });
    CredentialScope { previous }
}

/// Ends the scope of [`credential_scope`] when dropped, restoring the one it
/// replaced.
pub struct CredentialScope {
    previous: Option<(Credentials, String)>,
}

impl Drop for CredentialScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CREDENTIALS.with(|c| *c.borrow_mut() = previous);
    }
}

/// `credential(name="smtp.password")`: a secret from the environment's
/// encrypted credentials. An error when it is not there: unlike `get_env` it
/// has no `default`, a secret must not fall back to a guess.
#[allow(clippy::needless_pass_by_value)]
fn credential(kwargs: Kwargs, _state: &State<'_>) -> TeraResult<Value> {
    let name: String = kwargs.must_get("name")?;
    if DEFAULTS_ONLY.get() {
        return Ok(Value::from(""));
    }
    let variable = Variable::Credential(name.clone());
    if let Some(value) = replayed(&variable) {
        return Ok(Value::from(value.unwrap_or_default()));
    }
    CREDENTIALS.with(|c| match c.borrow().as_ref() {
        None => Err(tera::Error::message(
            "`credential()` is only available in config files",
        )),
        Some((creds, file)) => creds
            .get(&name)
            .map(|value| {
                record(variable, &value);
                Value::from(value)
            })
            .ok_or_else(|| {
                tera::Error::message(format!(
                    "credential `{name}` not found in {file}: run `cargo loco credentials edit` \
                     to add it"
                ))
            }),
    })
}

/// Template name used for the throwaway instance in [`render_string`].
const INLINE_TEMPLATE: &str = "__loco_inline";

/// `get_env(name="VAR", default="fallback")`.
///
/// Tera 1 shipped this as a built-in function; Tera 2 dropped it (only `range`
/// and `throw` remain), so Loco registers its own. The semantics match Tera 1:
/// return the variable when set, fall back to `default` when given, and error
/// when neither is available.
///
/// The variable is read from the real environment first, then from the
/// `.env*` overlay (see `env_vars`), so `.env` reaches every config file.
///
/// Every Loco config depends on this — see [`crate::config`].
// `Kwargs` by value is Tera's `Function` signature, not a choice.
#[allow(clippy::needless_pass_by_value)]
fn get_env(kwargs: Kwargs, _state: &State<'_>) -> TeraResult<Value> {
    let name: String = kwargs.must_get("name")?;
    if DEFAULTS_ONLY.get() {
        return Ok(kwargs
            .get::<Value>("default")?
            .unwrap_or_else(|| Value::from("")));
    }
    let variable = Variable::Env(name.clone());
    let again = replayed(&variable);
    let replaying = again.is_some();
    if let Some(value) = again.unwrap_or_else(|| env_vars::var(&name)) {
        record(variable, &value);
        return Ok(Value::from(value));
    }
    if let Some(default) = kwargs.get::<Value>("default")? {
        return Ok(default);
    }
    if replaying {
        return Ok(Value::from(""));
    }
    let collected = MISSING_ENV.with(|missing| {
        missing.borrow_mut().as_mut().is_some_and(|names| {
            names.insert(name.clone());
            true
        })
    });
    if collected {
        // Rendering goes on so every other missing variable is found too;
        // the caller turns the collected names into one error.
        return Ok(Value::from(""));
    }
    Err(tera::Error::message(format!(
        "environment variable `{name}` not found and no `default` was given"
    )))
}

/// Registers the functions Loco guarantees in every rendering context,
/// including the ones Tera 2 no longer provides itself.
fn register_functions(tera: &mut Tera) {
    tera.register_function("get_env", get_env);
}

/// Registers the request-scoped helpers (`csrf_field()` and friends) on app
/// Tera instances. Not on the config renderer: no request is in scope there.
fn register_app_functions(tera: &mut Tera) {
    #[cfg(feature = "auth")]
    crate::controller::middleware::forgery_protection::tera_functions::register(tera);
    // `csp_nonce()` and `csp_meta_tag()`, for `server.csp`.
    crate::controller::middleware::content_security_policy::tera_functions::register(tera);
    // `path(to='posts::show', id=7)`: the route table, by handler name.
    crate::controller::routing::params::tera_functions::register(tera);
}

/// The standard Loco Tera instance, with all built-in filters registered.
/// This is the single factory for every app-facing render path (mailer
/// templates, inline views). Infra rendering that must NOT see app filters
/// (e.g. config/env YAML) uses [`render_string`] instead.
#[must_use]
pub fn instance() -> Tera {
    let mut tera = Tera::default();
    register_functions(&mut tera);
    register_app_functions(&mut tera);
    crate::controller::views::tera_builtins::filters::register_filters(&mut tera);
    tera.set_escape_fn(escape_html);
    tera
}

/// Escapes what [`tera::escape_html`] does, and writes what lies between in one
/// piece, not byte by byte.
fn escape_html(input: &str, output: &mut dyn std::io::Write) -> std::io::Result<()> {
    let input = input.as_bytes();
    let mut written = 0;
    for (at, byte) in input.iter().enumerate() {
        let escaped: &[u8] = match byte {
            b'&' => b"&amp;",
            b'<' => b"&lt;",
            b'>' => b"&gt;",
            b'"' => b"&quot;",
            b'\'' => b"&#39;",
            _ => continue,
        };
        output.write_all(&input[written..at])?;
        output.write_all(escaped)?;
        written = at + 1;
    }
    output.write_all(&input[written..])
}

/// [`instance`] plus the helpers that only mean something on a page:
/// `flash()`, `old()` and `field_errors()`. The view engines use this; a
/// mailer template has no flash to show, so it does not get them.
#[must_use]
pub fn view_instance() -> Tera {
    #[allow(unused_mut)] // nothing to add without `auth`
    let mut tera = instance();
    #[cfg(feature = "auth")]
    crate::controller::middleware::flash::tera_functions::register(&mut tera);
    tera
}

/// Renders a raw template string WITHOUT app filters. Used for infra rendering
/// such as config/env YAML, where app filters must not apply.
///
/// This cannot use [`Tera::one_off`]: that builds a throwaway instance carrying
/// only Tera's own built-ins, which since Tera 2 no longer include `get_env`.
/// Registering it requires an instance we own.
///
/// # Errors
/// Returns an error if the template fails to render.
pub fn render_string(tera_template: &str, locals: &serde_json::Value) -> Result<String> {
    let mut tera = Tera::default();
    register_functions(&mut tera);
    tera.register_function("credential", credential);
    tera.add_raw_template(INLINE_TEMPLATE, tera_template)?;
    Ok(tera.render(INLINE_TEMPLATE, &Context::from_serialize(locals)?)?)
}

/// Turns collect mode off again, even if rendering panics.
struct CollectGuard;

impl Drop for CollectGuard {
    fn drop(&mut self) {
        MISSING_ENV.with(|missing| *missing.borrow_mut() = None);
        READS.set(None);
    }
}

/// Renders a config file's (already Tera-syntax) template, reporting every
/// environment variable it needs but cannot find in one
/// [`Error::MissingEnvVars`] naming `file`.
///
/// A missing variable renders as `""` while collecting, so a filter further
/// along (`| int`) may fail on it. The missing variables are the root cause,
/// so their error wins and carries the Tera error as its source.
///
/// Returns the text and the variables it read. A variable in `replace` renders
/// as the value given there instead of its own.
///
/// # Errors
/// [`Error::MissingEnvVars`] when variables are missing, otherwise whatever
/// rendering returns, without the values of the variables read.
pub fn render_config_string(tera_template: &str, file: &Path) -> Result<(String, Reads)> {
    MISSING_ENV.with(|missing| *missing.borrow_mut() = Some(BTreeSet::new()));
    READS.set(Some(Reads::new()));
    let guard = CollectGuard;
    let rendered = render_string(tera_template, &serde_json::json!({}));
    let missing = MISSING_ENV
        .with(|missing| missing.borrow_mut().take())
        .unwrap_or_default();
    let reads = READS.take().unwrap_or_default();
    drop(guard);
    // A filter that fails (`| int`) may quote its input.
    let rendered = rendered.map_err(|err| naming(file, hide_values(err, &reads)));

    if missing.is_empty() {
        return rendered.map(|text| (text, reads));
    }
    Err(Error::MissingEnvVars {
        file: file.to_path_buf(),
        names: missing.into_iter().collect(),
        cause: rendered.err().map(Box::new),
    })
}

/// Renders a config file's template again with `reads` as the only variables:
/// the environment and the credentials are not looked at. A variable that is
/// not in `reads` gives its `default`, or `""`.
///
/// # Errors
/// Whatever rendering returns.
pub fn render_config_again(tera_template: &str, reads: Reads) -> Result<String> {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            REPLAY.set(None);
        }
    }
    REPLAY.set(Some(reads));
    let _reset = Reset;
    render_string(tera_template, &serde_json::json!({}))
}

/// Renders a config file's template as if no environment variable were set:
/// `get_env` gives its `default`, or `""` when it has none.
///
/// # Errors
/// Whatever rendering returns.
pub fn render_config_defaults(tera_template: &str) -> Result<String> {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            DEFAULTS_ONLY.set(false);
        }
    }
    DEFAULTS_ONLY.set(true);
    let _reset = Reset;
    render_string(tera_template, &serde_json::json!({}))
}

/// An error of Tera about the template of `file`, which has a name of its own there. Without the
/// `error: ` that Tera starts with, for what prints it says so already.
fn naming(file: &Path, err: Error) -> Error {
    let message = match &err {
        Error::Tera(err) => err.to_string(),
        Error::Message(message) => message.clone(),
        _ => return err,
    };
    let message = message.trim_start_matches("error: ");
    Error::Message(message.replace(INLINE_TEMPLATE, &file.display().to_string()))
}

/// `err`, or its text without the values of `reads` if it quotes one.
fn hide_values(err: Error, reads: &Reads) -> Error {
    let mut message = err.to_string();
    let mut source = std::error::Error::source(&err);
    while let Some(cause) = source {
        let cause_message = cause.to_string();
        if !message.contains(&cause_message) {
            message = format!("{message}: {cause_message}");
        }
        source = cause.source();
    }
    let hidden = crate::config::redact(&message, &reads.values().cloned().collect());
    if hidden == message {
        err
    } else {
        Error::Message(hidden)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts what is written to it.
    #[derive(Default)]
    struct Writes {
        text: Vec<u8>,
        count: usize,
    }

    impl std::io::Write for Writes {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.count += 1;
            self.text.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_page_is_escaped_as_tera_does_but_not_byte_by_byte() {
        let mut tera = view_instance();
        tera.add_raw_template("page.html", "<p>{{ text }}</p>")
            .unwrap();
        let every: String = (0..300).filter_map(char::from_u32).collect();
        for text in [
            "",
            "&",
            "<a href='x'>\"é\"</a>",
            "Lorem ipsum dolor sit amet",
            every.as_str(),
        ] {
            let context = serde_json::json!({ "text": text });
            let context = Context::from_serialize(&context).unwrap();
            let mut page = Writes::default();
            tera.render_to("page.html", &context, &mut page).unwrap();
            let mut expected = b"<p>".to_vec();
            tera::escape_html(text, &mut expected).unwrap();
            expected.extend(b"</p>");
            assert_eq!(page.text, expected);
            let special = text.matches(['&', '<', '>', '"', '\'']).count();
            assert!(page.count <= 2 * special + 3, "{} writes", page.count);
        }
    }

    #[test]
    fn get_env_falls_back_to_default_when_unset() {
        let out = render_string(
            r#"{{ get_env(name="LOCO_NOPE_UNSET", default="fallback") }}"#,
            &serde_json::json!({}),
        )
        .unwrap();
        assert_eq!(out, "fallback");
    }

    #[test]
    fn get_env_reads_the_environment() {
        // SAFETY: single-threaded test, variable is unique to this test.
        unsafe { std::env::set_var("LOCO_TERA_TEST_VAR", "from-env") };
        let out = render_string(
            r#"{{ get_env(name="LOCO_TERA_TEST_VAR", default="fallback") }}"#,
            &serde_json::json!({}),
        )
        .unwrap();
        assert_eq!(out, "from-env");
        // SAFETY: as above.
        unsafe { std::env::remove_var("LOCO_TERA_TEST_VAR") };
    }

    #[test]
    fn get_env_errors_when_unset_and_no_default() {
        assert!(render_string(
            r#"{{ get_env(name="LOCO_NOPE_UNSET") }}"#,
            &serde_json::json!({})
        )
        .is_err());
    }
}
