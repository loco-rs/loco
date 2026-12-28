//! `cargo loco generate mailer UserMailer welcome`: a mailer struct with one
//! method, two templates and a test per action, as Rails' generator.

use std::path::Path;

use heck::{ToSnakeCase, ToTitleCase, ToUpperCamelCase};
use serde_json::json;

use super::{render_template, AppInfo, Error, GenerateResults, RRgen, Result};

/// The module and struct name: `user`, `UserMailer` and `user_mailer` are all
/// `user_mailer` and `UserMailer`.
fn names(name: &str) -> (String, String) {
    let base = name.to_snake_case();
    let base = base.strip_suffix("_mailer").unwrap_or(&base);
    let module = format!("{base}_mailer");
    let type_name = module.to_upper_camel_case();
    (module, type_name)
}

/// Generates the mailer.
///
/// # Errors
///
/// When an action cannot name a function, or a file cannot be written.
pub fn generate(
    rrgen: &RRgen,
    appinfo: &AppInfo,
    name: &str,
    actions: &[String],
) -> Result<GenerateResults> {
    let (module_name, struct_name) = names(name);
    if rrgen.exists(&format!("src/mailers/{module_name}.rs")) {
        return Err(Error::Exists(format!(
            "the app already has `{struct_name}`, in `src/mailers/{module_name}.rs`. Add a mail to it \
             by hand, as a method beside the others and its templates in \
             `assets/views/{module_name}/`"
        )));
    }
    let mut methods = Vec::<(String, String)>::new();
    for action in actions {
        let method = action.to_snake_case();
        let locals = method.to_upper_camel_case();
        let starts_well = method.starts_with(|c: char| c.is_ascii_lowercase());
        // `Mail` and `Mailer` are in scope from the prelude.
        if !starts_well
            || method == "new"
            || crate::names::is_keyword(&method)
            || crate::names::is_std_type(&locals)
            || ["Mail", "Mailer", "Serialize", struct_name.as_str()].contains(&locals.as_str())
        {
            return Err(Error::InvalidName(format!(
                "`{action}` cannot be the name of a mailer action; pick another, like `welcome`"
            )));
        }
        if !methods.iter().any(|(seen, _)| *seen == method) {
            methods.push((method, locals));
        }
    }

    let vars = json!({
        "module_name": module_name,
        "struct_name": struct_name,
        "pkg_name": appinfo.app_name,
        "actions": methods
            .iter()
            .map(|(name, locals)| {
                json!({ "name": name, "locals": locals, "subject": name.to_title_case() })
            })
            .collect::<Vec<_>>(),
    });
    let mut results = render_template(rrgen, Path::new("mailer/common"), &vars)?;
    if !methods.is_empty() {
        let tests = render_template(rrgen, Path::new("mailer/test"), &vars)?;
        results.rrgen.extend(tests.rrgen);
        results.local_templates.extend(tests.local_templates);
    }
    for (action, _) in &methods {
        let vars = json!({
            "module_name": module_name,
            "action": action,
            "subject": action.to_title_case(),
        });
        let rendered = render_template(rrgen, Path::new("mailer/action"), &vars)?;
        results.rrgen.extend(rendered.rrgen);
        results.local_templates.extend(rendered.local_templates);
    }
    let (cargo_toml, messages) =
        crate::oauth::plan_features(&appinfo.working_dir, &["mailer"], &["mailer"], false);
    if let Some((path, content)) = cargo_toml {
        crate::files::write(&path, content)?;
    }
    results.rrgen.extend(
        messages
            .into_iter()
            .map(|message| crate::GenResult::Generated {
                message: Some(message),
            }),
    );
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::names;

    #[test]
    fn the_suffix_is_written_once() {
        for name in ["user", "User", "UserMailer", "user_mailer"] {
            let (module, type_name) = names(name);
            assert_eq!(module, "user_mailer", "{name}");
            assert_eq!(type_name, "UserMailer", "{name}");
        }
    }
}
