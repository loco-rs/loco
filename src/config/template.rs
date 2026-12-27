//! YAML-safe templating for configuration files.
//!
//! # Why this exists
//!
//! Config files are rendered through a template engine before being parsed as
//! YAML, so values can be pulled from the environment:
//!
//! ```yaml
//! port: <%= get_env(name="PORT", default="5150") %>
//! ```
//!
//! The engine underneath is Tera, whose native delimiters are `{{ }}`/`{% %}`.
//! Those are **not safe to write in a YAML file**: `{` is a YAML flow-mapping
//! indicator, so `port: {{ get_env(...) }}` is not valid YAML at rest. The file
//! only ever parses because the template pass rewrites it first — which means
//! any tool that reads the file *as YAML* (prettier, yaml-language-server,
//! editors with format-on-save) mangles it into `{ { ... } }` and breaks
//! startup. See <https://github.com/loco-rs/loco/issues/1727>.
//!
//! `<` is not a YAML indicator character (YAML 1.2 §5.3), so `<%= ... %>` is an
//! ordinary plain scalar: the file is valid YAML *before* rendering, formatters
//! leave it alone, and round-tripping it through a YAML formatter cannot change
//! its meaning. This is the same trick Rails' ERB-in-`database.yml` has relied
//! on for two decades.
//!
//! This module translates the YAML-safe delimiters into Tera's own just before
//! rendering. Rendering stays *textual* — a value renders to a bare `5150`,
//! which YAML then types as an integer — so typed fields keep working.
//!
//! Legacy `{{ }}` templates still render, with a deprecation warning, so config
//! files written before this change keep working.

use std::path::Path;

use crate::{tera::Reads, Error, Result};

/// Opening delimiter of a YAML-safe template tag.
const OPEN: &str = "<%";
/// Closing delimiter of a YAML-safe template tag.
const CLOSE: &str = "%>";

/// Renders a configuration file's contents.
///
/// Accepts the YAML-safe delimiters (`<%= expr %>` for interpolation,
/// `<% stmt %>` for statements, `<%# text %>` for comments) and, for backward
/// compatibility, Tera's native `{{ }}`/`{% %}` delimiters.
///
/// Every `get_env` without a `default=` whose variable is unset is collected,
/// and rendering fails once with all of them (see [`Error::MissingEnvVars`]).
///
/// # Errors
/// Returns an error if a tag is unterminated, if environment variables are
/// missing, or if rendering fails.
#[cfg(test)]
pub fn render(content: &str) -> Result<String> {
    warn_legacy_delimiters(content, &mut std::io::stderr());
    render_file(content, Path::new("config")).map(|(text, _)| text)
}

/// `render`, naming `file` in a missing-variables error. Also returns the
/// variables the file read.
pub fn render_file(content: &str, file: &Path) -> Result<(String, Reads)> {
    let template = to_tera_syntax(content).map_err(|err| match err {
        Error::Message(message) => Error::Message(format!("{}:{message}", file.display())),
        err => err,
    })?;
    crate::tera::render_config_string(&template, file).map_err(|err| as_written(err, content, file))
}

/// `err` of the template engine, about the file and not about the text the engine got: its name, and
/// the line with the tags that are in it.
fn as_written(err: Error, content: &str, file: &Path) -> Error {
    let message = match err {
        Error::MissingEnvVars { file, names, cause } => {
            let cause = cause.map(|cause| Box::new(as_written(*cause, content, &file)));
            return Error::MissingEnvVars { file, names, cause };
        }
        Error::Tera(_) | Error::Message(_) => err.to_string(),
        err => return err,
    };
    let message = message.strip_prefix("error: ").unwrap_or(&message);
    let mut lines = message.lines();
    let mut out = Vec::new();
    while let Some(line) = lines.next() {
        let place = line
            .split_once(crate::tera::INLINE_TEMPLATE)
            .and_then(|(before, place)| {
                let (line, column) = place.strip_prefix(':')?.split_once(':')?;
                let (line, column) = (line.parse::<usize>().ok()?, column.parse::<usize>().ok()?);
                Some((before, line, column))
            });
        let Some((before, number, column)) = place else {
            out.push(line.replace(crate::tera::INLINE_TEMPLATE, &file.display().to_string()));
            continue;
        };
        // ` |`, the line, and what is wrong in it.
        let bar = lines.next().unwrap_or_default();
        let _ = lines.next();
        let width = lines.next().unwrap_or_default().matches('^').count();
        let written = content.lines().nth(number - 1).unwrap_or_default();
        let column = written_column(written, column);
        out.push(format!("{before}{}:{number}:{column}", file.display()));
        out.push(bar.to_string());
        let marked: String = written.chars().skip(column - 1).take(width).collect();
        let shown = crate::credentials::mask_passwords(written);
        out.push(format!("{number} | {shown}"));
        if let Some(at) = marked_at(&shown, &marked, (shown == written).then_some(column - 1)) {
            out.push(format!(
                "{bar} {}{}",
                " ".repeat(at),
                "^".repeat(width.max(1))
            ));
        }
    }
    Error::Message(out.join("\n"))
}

/// Where in `shown` the text `marked` stands; `known` when nothing in it was masked.
fn marked_at(shown: &str, marked: &str, known: Option<usize>) -> Option<usize> {
    known.or_else(|| {
        let at = shown.find(marked).filter(|_| !marked.is_empty())?;
        Some(shown[..at].chars().count())
    })
}

/// The column of `line` that `column` is in Tera's spelling of it, both from 1: `<%=` is a character
/// longer than `{{`.
fn written_column(line: &str, column: usize) -> usize {
    let mut longer = 0;
    for (at, _) in line.match_indices(OPEN) {
        let tag = &line[at + OPEN.len()..];
        let start = line[..at].chars().count();
        if start - longer + 1 < column && tag.starts_with(['=', '#']) {
            longer += 1;
        }
    }
    column + longer
}

/// Renders a file that [`render_file`] has rendered, with `reads` as the only
/// variables that are set.
pub fn render_again(content: &str, reads: Reads) -> Result<String> {
    crate::tera::render_config_again(&to_tera_syntax(content)?, reads)
}

/// Renders a config as if no environment variable were set.
pub fn render_defaults(content: &str) -> Result<String> {
    crate::tera::render_config_defaults(&to_tera_syntax(content)?)
}

/// Writes the legacy-delimiter deprecation notice, if it applies.
///
/// Deliberately **not** `tracing::warn!`. Config is loaded before
/// `logger::init` runs (`cli.rs`: `H::load_config(..)` precedes
/// `logger::init::<H>(..)`), so at this point no subscriber exists and a
/// `warn!` goes nowhere. The warning was promised by both the CHANGELOG and
/// this module's own docs, and nobody could ever have seen it.
///
/// Takes its sink so the message can be asserted on; production passes
/// stderr.
pub fn warn_legacy_delimiters(content: &str, out: &mut impl std::io::Write) {
    if !has_legacy_delimiters(content) {
        return;
    }
    // Nothing useful to do if stderr is closed -- this is a courtesy notice,
    // not a reason to fail loading a config that renders fine.
    let _ = writeln!(
        out,
        "warning: this config uses the legacy `{{{{ }}}}` tags, deprecated and removed in 3.0: \
         they are not valid YAML, and editors rewrite them \
         (https://github.com/loco-rs/loco/issues/1727). Write \
         `<%= get_env(name=\"PORT\", default=\"5150\") %>` instead."
    );
}

/// Whether the source still uses Tera's native (YAML-unsafe) delimiters.
fn has_legacy_delimiters(content: &str) -> bool {
    content.contains("{{") || content.contains("{%")
}

/// Rewrites YAML-safe delimiters into the Tera delimiters they stand for.
///
/// | written in config | rendered as |
/// |---|---|
/// | `<%= expr %>`  | `{{ expr }}` |
/// | `<% stmt %>`   | `{% stmt %}` |
/// | `<%# text %>`  | `{# text #}` |
///
/// Everything outside a tag is copied verbatim, so an unrelated `%>` in a value
/// is untouched. Content that uses no `<%` tags is returned unchanged.
fn to_tera_syntax(content: &str) -> Result<String> {
    if !content.contains(OPEN) {
        return Ok(content.to_string());
    }

    let mut out = String::with_capacity(content.len());
    let mut rest = content;

    while let Some(start) = rest.find(OPEN) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + OPEN.len()..];

        let Some(end) = after_open.find(CLOSE) else {
            let line = content.len() - after_open.len();
            let line = content[..line].matches('\n').count() + 1;
            return Err(Error::Message(format!(
                "{line}: unterminated `{OPEN}` template tag in configuration: expected a closing \
                 `{CLOSE}`"
            )));
        };

        let (kind, body) = split_tag(&after_open[..end]);
        let (tera_open, tera_close) = kind.tera_delimiters();
        out.push_str(tera_open);
        out.push_str(body);
        out.push_str(tera_close);

        rest = &after_open[end + CLOSE.len()..];
    }

    out.push_str(rest);
    Ok(out)
}

/// The three tag flavors, mirroring Tera's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagKind {
    /// `<%= expr %>` — interpolate a value.
    Expression,
    /// `<% stmt %>` — a statement/block.
    Statement,
    /// `<%# text %>` — a comment.
    Comment,
}

impl TagKind {
    /// The Tera delimiter pair this tag translates to.
    const fn tera_delimiters(self) -> (&'static str, &'static str) {
        match self {
            Self::Expression => ("{{", "}}"),
            Self::Statement => ("{%", "%}"),
            Self::Comment => ("{#", "#}"),
        }
    }
}

/// Splits a tag's inner text into its kind and body, based on the sigil that
/// immediately follows `<%`.
fn split_tag(inner: &str) -> (TagKind, &str) {
    match inner.split_at_checked(1) {
        Some(("=", body)) => (TagKind::Expression, body),
        Some(("#", body)) => (TagKind::Comment, body),
        _ => (TagKind::Statement, inner),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_the_three_tag_kinds() {
        assert_eq!(to_tera_syntax("a: <%= x %>").unwrap(), "a: {{ x }}");
        assert_eq!(to_tera_syntax("<% if x %>").unwrap(), "{% if x %}");
        assert_eq!(to_tera_syntax("<%# note %>").unwrap(), "{# note #}");
    }

    #[test]
    fn leaves_untagged_content_untouched() {
        // A bare `%>` or `{` in a value must not be disturbed.
        let src = "a: 100%\nb: \"a %> b\"\nc: {not_a_tag}";
        assert_eq!(to_tera_syntax(src).unwrap(), src);
    }

    #[test]
    fn translates_multiple_tags_on_one_line_and_across_lines() {
        assert_eq!(
            to_tera_syntax("uri: \"<%= a %>://<%= b %>\"\nport: <%= c %>").unwrap(),
            "uri: \"{{ a }}://{{ b }}\"\nport: {{ c }}"
        );
    }

    #[test]
    fn unterminated_tag_is_a_clear_error() {
        let err = to_tera_syntax("port: <%= get_env(name=\"PORT\")").unwrap_err();
        assert!(err.to_string().contains("unterminated"), "got: {err}");
    }

    #[test]
    fn renders_env_lookup_with_default() {
        let out =
            render("port: <%= get_env(name=\"NOPE_UNSET_VAR\", default=\"5150\") %>").unwrap();
        assert_eq!(out, "port: 5150");
    }

    #[test]
    fn rendered_output_is_bare_so_yaml_keeps_the_type() {
        // The whole point of textual substitution: an int stays an int.
        let out =
            render("port: <%= get_env(name=\"NOPE_UNSET_VAR\", default=\"5150\") %>").unwrap();
        let v: serde_yaml::Value = serde_yaml::from_str(&out).unwrap();
        assert!(
            v["port"].is_i64(),
            "expected an integer, got: {:?}",
            v["port"]
        );
    }

    /// A statement tag must actually drive rendering, not just translate — this
    /// is how a config switches a block on an environment variable.
    #[test]
    fn statement_tags_conditionally_render_config() {
        let src = "\
<% if get_env(name=\"NOPE_UNSET_VAR\", default=\"off\") == \"on\" %>\
cache: {kind: Redis}\
<% else %>\
cache: {kind: Null}\
<% endif %>";
        assert_eq!(render(src).unwrap(), "cache: {kind: Null}");
    }

    /// Comment tags must disappear from the rendered YAML entirely.
    #[test]
    fn comment_tags_are_stripped() {
        let out = render("port: 5150<%# an internal note %>").unwrap();
        assert_eq!(out, "port: 5150");
    }

    #[test]
    fn reads_a_set_environment_variable() {
        // SAFETY: single-threaded test; the variable name is unique to it.
        unsafe { std::env::set_var("LOCO_CONFIG_TEST_PORT", "9999") };
        let out = render("port: <%= get_env(name=\"LOCO_CONFIG_TEST_PORT\") %>").unwrap();
        assert_eq!(out, "port: 9999");
        // SAFETY: as above.
        unsafe { std::env::remove_var("LOCO_CONFIG_TEST_PORT") };
    }

    /// A variable that is *set but empty* must win over the default — matching
    /// shell semantics, and the reason `default` is a fallback for "unset", not
    /// for "empty".
    #[test]
    fn an_empty_environment_variable_is_still_a_value() {
        // SAFETY: single-threaded test; the variable name is unique to it.
        unsafe { std::env::set_var("LOCO_CONFIG_TEST_EMPTY", "") };
        let out = render(
            "host: \"<%= get_env(name=\"LOCO_CONFIG_TEST_EMPTY\", default=\"fallback\") %>\"",
        )
        .unwrap();
        assert_eq!(out, "host: \"\"");
        // SAFETY: as above.
        unsafe { std::env::remove_var("LOCO_CONFIG_TEST_EMPTY") };
    }

    /// An unset variable with no `default` must fail loudly rather than render
    /// an empty value into the config.
    #[test]
    fn missing_variable_without_default_is_an_error() {
        assert!(render("port: <%= get_env(name=\"LOCO_CONFIG_NOPE\") %>").is_err());
    }

    #[test]
    fn legacy_tera_delimiters_still_render() {
        let out = render("port: {{ get_env(name=\"NOPE_UNSET_VAR\", default=\"5150\") }}").unwrap();
        assert_eq!(out, "port: 5150");
    }

    #[test]
    fn detects_legacy_delimiters() {
        assert!(has_legacy_delimiters("a: {{ x }}"));
        assert!(has_legacy_delimiters("{% if x %}"));
        assert!(!has_legacy_delimiters("a: <%= x %>"));
        assert!(!has_legacy_delimiters("a: plain"));
    }

    /// The deprecation notice has to actually come out somewhere. It used to
    /// be a `tracing::warn!` emitted during `load_config`, which runs before
    /// `logger::init` — so no subscriber existed and the warning the
    /// CHANGELOG promised was unreachable.
    #[test]
    fn the_legacy_delimiter_warning_is_written_out() {
        let mut out = Vec::new();
        warn_legacy_delimiters("port: {{ get_env(name=\"PORT\") }}", &mut out);

        let written = String::from_utf8(out).expect("the notice is valid UTF-8");
        assert!(
            written.contains("legacy") && written.contains("1727"),
            "the notice should name the problem and point at the issue: {written}"
        );
        assert!(
            written.contains("<%="),
            "the notice should show the replacement form: {written}"
        );
    }

    #[test]
    fn a_yaml_safe_config_warns_about_nothing() {
        let mut out = Vec::new();
        warn_legacy_delimiters("port: <%= get_env(name=\"PORT\") %>", &mut out);
        assert!(out.is_empty(), "nothing to deprecate, nothing to say");
    }

    /// Regression guard for <https://github.com/loco-rs/loco/issues/1727>: a
    /// config using the YAML-safe delimiters must be parseable as YAML
    /// *before* it is rendered, so editors and formatters cannot corrupt it.
    #[test]
    fn unrendered_config_is_valid_yaml() {
        let src = r#"
server:
  port: <%= get_env(name="PORT", default="5150") %>
  binding: <%= get_env(name="BINDING", default="localhost") %>
database:
  uri: <%= get_env(name="DATABASE_URL", default="postgres://localhost/app") %>
"#;
        let parsed: serde_yaml::Value =
            serde_yaml::from_str(src).expect("unrendered config must be valid YAML");
        // Each templated value is an ordinary string scalar, so a formatter has
        // nothing to restructure.
        assert!(parsed["server"]["port"].is_string());

        // The legacy form, by contrast, is read as *structure*: `{` opens a YAML
        // flow mapping, so the template becomes a nested mapping rather than
        // text. That is precisely why formatters rewrite it to `{ { ... } }`
        // and break startup. (Some YAML parsers reject it outright; the ones
        // that accept it still do not see a string.)
        let legacy = "port: {{ get_env(name=\"PORT\", default=\"5150\") }}";
        let legacy_parsed = serde_yaml::from_str::<serde_yaml::Value>(legacy);
        assert!(
            legacy_parsed.map_or(true, |v| !v["port"].is_string()),
            "legacy delimiters must not be seen as a plain string by a YAML parser"
        );
    }

    /// A rendered config and a *formatter-normalized* one must mean the same
    /// thing — the property that makes the YAML-safe delimiters immune to
    /// format-on-save.
    #[test]
    fn survives_yaml_formatter_round_trip() {
        let src = "server:\n  port: <%= get_env(name=\"NOPE_UNSET_VAR\", default=\"5150\") %>\n";

        // Simulate a formatter: parse as YAML, re-emit, and re-parse.
        let as_value: serde_yaml::Value = serde_yaml::from_str(src).unwrap();
        let reformatted = serde_yaml::to_string(&as_value).unwrap();

        // Rendering either form yields the same config.
        let from_original = render(src).unwrap();
        let from_reformatted = render(&reformatted).unwrap();

        let a: serde_yaml::Value = serde_yaml::from_str(&from_original).unwrap();
        let b: serde_yaml::Value = serde_yaml::from_str(&from_reformatted).unwrap();
        assert_eq!(a, b, "formatting the config changed its meaning");
        assert_eq!(a["server"]["port"], serde_yaml::Value::from(5150));
    }

    #[test]
    fn three_missing_vars_reported_in_one_error() {
        let src = "database:\n\
                   \x20 uri: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_C\") %>\n\
                   redis: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_A\") %>\n\
                   secret: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_B\") %>\n\
                   port: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_D\", default=\"5150\") %>\n";

        let err = render_file(src, Path::new("config/production.yaml"))
            .expect_err("missing variables must fail rendering");
        match &err {
            Error::MissingEnvVars { file, names, cause } => {
                assert_eq!(file, Path::new("config/production.yaml"));
                assert_eq!(
                    names,
                    &[
                        "LOCO_TPL_TEST_MISSING_A",
                        "LOCO_TPL_TEST_MISSING_B",
                        "LOCO_TPL_TEST_MISSING_C",
                    ]
                );
                assert!(cause.is_none());
            }
            other => panic!("expected MissingEnvVars, got {other:?}"),
        }
        let message = err.to_string();
        assert!(message.starts_with(
            "config/production.yaml references environment variables that are not set:"
        ));
        assert!(message
            .contains("LOCO_TPL_TEST_MISSING_A, LOCO_TPL_TEST_MISSING_B, LOCO_TPL_TEST_MISSING_C"));
    }

    /// The file and the line are the reader's own, not those of the text the engine got.
    #[test]
    fn an_error_shows_the_file_as_it_is_written() {
        let src = "a: 1\n\
                   b: <%= get_env(name=\"LOCO_TPL_NOPE\", default=\"x\") %>-<%= nofn(name=\"y\") %>\n";
        let error = |src: &str| {
            let error = render_file(src, Path::new("config/test.yaml")).unwrap_err();
            error.to_string()
        };
        assert_eq!(
            error(src),
            "Unknown function `nofn`\n \
             --> config/test.yaml:2:58\n  \
             |\n\
             2 | b: <%= get_env(name=\"LOCO_TPL_NOPE\", default=\"x\") %>-<%= nofn(name=\"y\") %>\n  \
             |                                                          ^^^^^^^^^^^^^^"
        );
        let filter = error("b: <%= 1 | nofilter %>");
        assert!(filter.contains("config/test.yaml:1:12\n"), "{filter}");
        assert!(filter.contains("b: <%= 1 | nofilter %>"), "{filter}");
        let legacy = error("b: {{ nofn() }}");
        assert!(legacy.contains("config/test.yaml:1:7\n"), "{legacy}");
        let open = error("a: 1\nb: <%= x");
        assert!(open.contains("config/test.yaml:2: "), "{open}");
        let password = error("uri: postgres://app:PW@<%= nofn() %>/db");
        assert!(!password.contains("PW"), "{password}");
        assert!(password.contains("[secret]@<%= nofn() %>/db"), "{password}");
    }

    #[test]
    fn missing_var_beats_downstream_filter_error() {
        let src = "port: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_PORT\") | int %>\n";

        let err = render(src).expect_err("missing variable must fail rendering");
        match err {
            Error::MissingEnvVars { names, cause, .. } => {
                assert_eq!(names, ["LOCO_TPL_TEST_MISSING_PORT"]);
                assert!(
                    cause.is_some(),
                    "the `int` failure on the empty placeholder is kept as context"
                );
            }
            other => panic!("expected MissingEnvVars, got {other:?}"),
        }
    }

    #[test]
    fn collect_mode_does_not_leak_into_app_rendering() {
        let _ = render("a: <%= get_env(name=\"LOCO_TPL_TEST_MISSING_LEAK\") %>");
        assert!(crate::tera::render_string(
            r#"{{ get_env(name="LOCO_TPL_TEST_MISSING_LEAK") }}"#,
            &serde_json::json!({})
        )
        .is_err());
    }
}
