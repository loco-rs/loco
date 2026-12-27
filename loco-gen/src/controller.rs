//! `cargo loco generate controller pages about`: the controller, its routes, a
//! request test and, where the app renders pages, a page for each action it
//! reads. As Rails', `admin/posts` is a controller in the namespace `admin`.

use super::{AppInfo, GenerateResults, Result};
use crate as r#gen;
use crate::{inflect::Inflect, RRgen};
use heck::{ToSnakeCase, ToTitleCase, ToUpperCamelCase};
use serde_json::{json, Value};
use std::{fmt::Write as _, path::Path};

/// What the actions answer with, by the app they are in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    /// JSON, under `/api`.
    Api,
    /// Pages in `assets/views`.
    Html,
    /// Pages in `frontend/src/pages`.
    Inertia,
}

impl Flavor {
    fn of(rrgen: &RRgen, root: &Path) -> Self {
        if r#gen::is_inertia(root) {
            Self::Inertia
        } else if !rrgen.exists("frontend/src/routes.tsx")
            && rrgen.exists("src/initializers/view_engine.rs")
        {
            Self::Html
        } else {
            Self::Api
        }
    }
}

/// `admin/posts` or `Admin::Posts`: a controller and the folders it is in.
pub struct Name {
    /// `["admin"]`
    pub folders: Vec<String>,
    /// `posts`, without the `_controller` a Rails name may end with
    pub file: String,
}

impl Name {
    pub fn parse(name: &str) -> Self {
        let mut folders: Vec<String> = name
            .split(['/', ':'])
            .filter(|part| !part.is_empty())
            .map(ToSnakeCase::to_snake_case)
            .collect();
        let file = folders.pop().unwrap_or_default();
        let file = match file.strip_suffix("_controller") {
            Some(short) if !short.is_empty() => short.to_string(),
            _ => file,
        };
        Self { folders, file }
    }

    /// `admin/posts`, or `posts` outside a namespace.
    pub fn path(&self) -> String {
        self.joined("/", &self.file)
    }

    /// `admin::posts`
    pub fn module(&self) -> String {
        self.joined("::", &self.file)
    }

    /// `Admin::Posts`
    fn title(&self) -> String {
        let parts = self.folders.iter().chain([&self.file]);
        let parts: Vec<String> = parts.map(|part| part.to_upper_camel_case()).collect();
        parts.join("::")
    }

    fn joined(&self, by: &str, last: &str) -> String {
        let mut parts: Vec<&str> = self.folders.iter().map(String::as_str).collect();
        parts.push(last);
        parts.join(by)
    }
}

/// One action and the route it is drawn on.
struct Action {
    name: String,
    verb: &'static str,
    /// Below the controller's own path: `/{id}`, or nothing for the collection.
    path: String,
    member: bool,
}

impl Action {
    fn new(name: String, flavor: Flavor) -> Self {
        let (verb, member) = route_for(&name, flavor);
        let path = match name.as_str() {
            "index" | "create" => String::new(),
            "edit" if member => "/{id}/edit".to_string(),
            _ if member => "/{id}".to_string(),
            _ => format!("/{name}"),
        };
        Self {
            name,
            verb,
            path,
            member,
        }
    }
}

/// The controller, its routes and a request test. `actions` names the handlers
/// to stub out; without one the controller is empty, as in Rails.
///
/// In an app with authentication the routes need a signed-in user, unless
/// `auth` is off (`--no-auth`), which draws them in `allow_unauthenticated`.
pub fn generate(
    rrgen: &RRgen,
    name: &str,
    actions: &[String],
    auth: bool,
    appinfo: &AppInfo,
) -> Result<GenerateResults> {
    let flavor = Flavor::of(rrgen, &appinfo.working_dir);
    let name = Name::parse(name);
    let actions = actions_of(actions, flavor);
    let base = base_path(&name, flavor);
    let protected = r#gen::has_authentication(rrgen);
    let open = !auth && protected;
    let prepared = rrgen.exists("tests/requests/prepare_data.rs");
    let is_new = !rrgen.exists(&format!("src/controllers/{}.rs", name.path()));

    let page = |action: &Action| match flavor {
        Flavor::Api => None,
        _ if action.verb != "get" => None,
        Flavor::Html => Some(format!("{}/{}.html", name.path(), action.name)),
        Flavor::Inertia => Some(format!(
            "{}/{}",
            name.path(),
            action.name.to_upper_camel_case()
        )),
    };
    let title = name.title();
    let vars_of = |action: &Action| {
        json!({
            "name": action.name,
            "verb": action.verb,
            "path": format!("{base}{}", action.path),
            // The request the generated test sends: the member routes take an id.
            "test_path": format!("{base}{}", action.path.replace("{id}", "1")),
            "member": action.member,
            "page": page(action),
            "title": action.name.to_title_case(),
            "component": action.name.to_upper_camel_case(),
            "controller": title,
        })
    };
    let mut vars = json!({
        "name": name.path(),
        "file": name.path(),
        "file_name": name.file,
        "module_name": title,
        "folder": name.joined("/", "mod.rs"),
        "actions": actions.iter().map(vars_of).collect::<Vec<Value>>(),
        "routes": draw(&name, &actions, flavor, open),
        "closed": auth && protected,
        "open": open,
        "sign_in": auth && protected && prepared && flavor != Flavor::Api,
        "inertia": flavor == Flavor::Inertia,
        "up": "super::".repeat(name.folders.len() + 1),
        "pkg_name": appinfo.app_name,
    });

    let (controller, view) = match flavor {
        Flavor::Api => ("controller/api", None),
        Flavor::Html => ("controller/html", Some("controller/html_view")),
        Flavor::Inertia => ("controller/inertia", Some("controller/inertia_page")),
    };
    let mut results = r#gen::render_template(rrgen, Path::new(controller), &vars)?;
    let mut add = |rendered: GenerateResults| {
        results.rrgen.extend(rendered.rrgen);
        results.local_templates.extend(rendered.local_templates);
    };
    // A controller that is there is left as it is, and so are its pages.
    if let (Some(view), true) = (view, is_new) {
        for action in actions.iter().filter(|action| page(action).is_some()) {
            vars["action"] = vars_of(action);
            add(r#gen::render_template(rrgen, Path::new(view), &vars)?);
        }
    }
    add(r#gen::render_template(
        rrgen,
        Path::new("controller/test"),
        &vars,
    )?);
    Ok(results)
}

/// The actions once each: a name said twice would be one function twice.
fn actions_of(names: &[String], flavor: Flavor) -> Vec<Action> {
    let mut actions: Vec<Action> = Vec::new();
    for name in names {
        // An action is a function, and a function is snake case.
        let name = name.to_snake_case();
        if !actions.iter().any(|action| action.name == name) {
            actions.push(Action::new(name, flavor));
        }
    }
    actions
}

/// Where the controller answers: a page under the name as it was typed, as in
/// Rails, and JSON under `/api` and the plural.
fn base_path(name: &Name, flavor: Flavor) -> String {
    match flavor {
        Flavor::Api => format!("/api/{}", name.joined("/", &collection(name))),
        Flavor::Html | Flavor::Inertia => format!("/{}", name.path()),
    }
}

fn collection(name: &Name) -> String {
    name.file.to_plural().to_snake_case()
}

/// Every path the controller would answer on, for the check that none is drawn yet.
pub fn paths(rrgen: &RRgen, root: &Path, name: &Name, actions: &[String]) -> Vec<String> {
    let flavor = Flavor::of(rrgen, root);
    let base = base_path(name, flavor);
    let mut paths: Vec<String> = actions_of(actions, flavor)
        .iter()
        .map(|action| format!("{base}{}", action.path))
        .collect();
    paths.push(base);
    paths
}

/// The lines that draw the routes in `src/routes.rs`; none without an action.
fn draw(name: &Name, actions: &[Action], flavor: Flavor, open: bool) -> String {
    if actions.is_empty() {
        return String::new();
    }
    // The blocks around the routes, outermost first, and what the routes in
    // the last of them start with.
    let mut blocks: Vec<(String, &str)> = Vec::new();
    if open {
        blocks.push(("allow_unauthenticated(".to_string(), "routes"));
    }
    let start = if name.folders.is_empty() {
        match flavor {
            Flavor::Api => {
                blocks.push((format!("scope(\"/api/{}\", ", collection(name)), "api"));
                String::new()
            }
            Flavor::Html | Flavor::Inertia => format!("/{}", name.file),
        }
    } else {
        if flavor == Flavor::Api {
            blocks.push(("scope(\"/api\", ".to_string(), "api"));
        }
        let last = name.folders.last().map_or("routes", String::as_str);
        blocks.push((format!("namespace(\"{}\", ", name.folders.join("/")), last));
        let file = match flavor {
            Flavor::Api => collection(name),
            Flavor::Html | Flavor::Inertia => name.file.clone(),
        };
        format!("/{file}")
    };

    let mut lines = String::new();
    let mut on = "routes";
    let mut depth = 2;
    let indent = |depth: usize| "    ".repeat(depth);
    if open {
        let _ = writeln!(
            lines,
            "{}// Open to anyone: drop `allow_unauthenticated` to require a signed-in user.",
            indent(depth)
        );
    }
    for (block, argument) in &blocks {
        let _ = writeln!(lines, "{}{on}.{block}|{argument}| {{", indent(depth));
        on = argument;
        depth += 1;
    }
    for action in actions {
        let path = format!("{start}{}", action.path);
        let _ = writeln!(
            lines,
            "{}{on}.{}(\"{}\", controllers::{}::{});",
            indent(depth),
            action.verb,
            if path.is_empty() { "/" } else { &path },
            name.module(),
            action.name,
        );
    }
    for _ in &blocks {
        depth -= 1;
        let _ = writeln!(lines, "{}}});", indent(depth));
    }
    lines.trim_end().to_string()
}

/// The REST route an action name implies: `(verb, takes_an_id)`.
///
/// The standard resource actions are Rails': `show`/`update`/`delete`
/// (`destroy`) act on one record, `/posts/{id}`; `index`/`create` on the
/// collection, `/posts`. Pages also have the form of `edit`,
/// `/posts/{id}/edit`. Anything else is a custom GET on `/posts/<action>`.
fn route_for(action: &str, flavor: Flavor) -> (&'static str, bool) {
    match action {
        "show" => ("get", true),
        "edit" if flavor != Flavor::Api => ("get", true),
        // What a form of Rails sends.
        "update" if flavor != Flavor::Api => ("patch", true),
        "update" => ("put", true),
        "delete" | "destroy" => ("delete", true),
        "create" => ("post", false),
        _ => ("get", false),
    }
}

#[cfg(test)]
mod tests {
    use super::Name;

    #[test]
    fn a_name_has_folders() {
        for (typed, path, module) in [
            ("posts", "posts", "posts"),
            ("Pages", "pages", "pages"),
            ("PostsController", "posts", "posts"),
            ("admin/posts", "admin/posts", "admin::posts"),
            ("Admin::BlogPosts", "admin/blog_posts", "admin::blog_posts"),
            ("api/v1/posts", "api/v1/posts", "api::v1::posts"),
        ] {
            let name = Name::parse(typed);
            assert_eq!(name.path(), path, "{typed}");
            assert_eq!(name.module(), module, "{typed}");
        }
    }
}
