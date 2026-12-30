//! The names a generator is given, checked before anything is written: one that
//! cannot become a file, a type, a column or a function is refused with the
//! change that makes it work.

#[cfg(feature = "with-db")]
use std::collections::BTreeMap;
use std::path::Path;

use heck::ToSnakeCase;
#[cfg(feature = "with-db")]
use heck::ToUpperCamelCase;
#[cfg(feature = "with-db")]
use regex::Regex;

#[cfg(feature = "with-db")]
use crate::{
    column::{self, ColumnKind, ScalarType},
    files, infer,
    inflect::table_name,
    model,
};
use crate::{
    controller::{self, Name},
    inflect::Inflect,
    AppInfo, Component, Error, RRgen, Result,
};

/// The words of Rust that cannot name a module, a field or a function.
const KEYWORDS: [&str; 52] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield", "_",
];

/// PostgreSQL cuts a longer name off, so the table and its model would disagree.
#[cfg(feature = "with-db")]
const LONGEST_IDENTIFIER: usize = 63;

/// What `#[model]` and its queries already answer to: a field of that name
/// would be a second item called the same.
#[cfg(feature = "with-db")]
const MODEL_METHODS: [&str; 32] = [
    "new",
    "query",
    "filter",
    "none",
    "all",
    "find",
    "find_by",
    "find_many",
    "first",
    "last",
    "sole",
    "exists",
    "paginate",
    "ids",
    "count",
    "change",
    "delete",
    "reload",
    "related",
    "key",
    "create",
    "update",
    "into_model",
    "becomes",
    "becomes_as",
    "unscoped",
    "touch",
    "touch_columns",
    "reload_unscoped",
    "assoc",
    "insert_select",
    "query_constraints_list",
];

/// The methods the ORM puts on every record: `#[model]` refuses a relation of such a name. The list
/// is `RECORD_METHODS` of `loco-orm-macros`.
#[cfg(feature = "with-db")]
const RECORD_METHODS: &[&str] = &[
    "after_commit",
    "after_commit_in",
    "after_rollback",
    "after_write",
    "after_write_in",
    "attribute_for_inspect",
    "attribute_inspect",
    "becomes_as_changes",
    "before_commit_in",
    "before_destroy",
    "before_destroy_in",
    "cache_key",
    "cache_key_with_version",
    "cache_version",
    "ciphertext_for",
    "clone",
    "decrement",
    "decrement_now",
    "decrypt",
    "destroy",
    "destroy_saved",
    "destroy_with",
    "encrypt",
    "encrypted_attribute",
    "eq",
    "errors",
    "force_destroy",
    "full_inspect",
    "generate_token_for",
    "increment",
    "increment_now",
    "inspect",
    "inspect_attribute",
    "inspect_override",
    "into_change",
    "is_strict_loading",
    "is_strict_loading_all",
    "is_strict_loading_n_plus_one_only",
    "lock",
    "ne",
    "predicate",
    "present",
    "pretty_print",
    "readonly",
    "regenerate",
    "related_through",
    "related_unscoped",
    "restore",
    "save",
    "signed_id",
    "signed_id_with",
    "slice",
    "strict_loading",
    "strict_loading_n_plus_one",
    "strict_loading_off",
    "to_key",
    "to_model",
    "to_param",
    "to_partial_path",
    "toggle",
    "toggle_now",
    "touch_at",
    "touch_columns_at",
    "touch_columns_later",
    "touch_later",
    "touch_saved",
    "try_destroy",
    "valid",
    "valid_in",
    "valid_in_with",
    "valid_with",
    "valid_without_queries",
    "values_at",
    "with_lock",
];

/// Whether `word` cannot name a module or a variable in Rust.
pub fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

/// The name cannot be used.
const fn refuse<T>(message: String) -> Result<T> {
    Err(Error::InvalidName(message))
}

/// A field cannot become a column.
#[cfg(feature = "with-db")]
const fn refuse_field<T>(message: String) -> Result<T> {
    Err(Error::InvalidField(message))
}

/// What would be written is there already.
const fn refuse_second<T>(message: String) -> Result<T> {
    Err(Error::Exists(message))
}

/// Checks every name of `component`, and that what it adds is not there yet.
pub fn check(rrgen: &RRgen, component: &Component, appinfo: &AppInfo) -> Result<()> {
    match component {
        #[cfg(feature = "with-db")]
        Component::Model {
            name,
            fields,
            with_tz,
        } => {
            check_model(rrgen, name, &appinfo.working_dir)?;
            check_timestamps(fields, *with_tz)?;
            check_columns(fields, true)?;
            check_arrays(fields, &appinfo.working_dir)?;
            check_migrated(&appinfo.working_dir, name, fields)
        }
        #[cfg(feature = "with-db")]
        Component::Scaffold {
            name,
            fields,
            frontend,
            with_tz,
            ..
        } => {
            check_model(rrgen, name, &appinfo.working_dir)?;
            check_timestamps(fields, *with_tz)?;
            check_columns(fields, true)?;
            check_arrays(fields, &appinfo.working_dir)?;
            check_migrated(&appinfo.working_dir, name, fields)?;
            check_scaffold(rrgen, name, fields, *frontend, &appinfo.working_dir)
        }
        #[cfg(feature = "with-db")]
        Component::Migration {
            name,
            fields,
            with_tz,
        } => {
            let snake = spelled("migration", name, "AddNameToUsers")?;
            let creates = matches!(
                infer::guess_migration_type(&snake),
                infer::MigrationType::CreateTable { .. }
            );
            check_timestamps(fields, *with_tz && creates)?;
            check_columns(fields, false)?;
            check_kept_columns(&snake, fields)?;
            check_arrays(fields, &appinfo.working_dir)
        }
        Component::Controller { name, actions, .. } => {
            module("controller", name, "posts")?;
            for action in actions {
                function(action)?;
            }
            check_controller(rrgen, name, actions, &appinfo.working_dir)
        }
        Component::Task { name } => typed(
            "task",
            name,
            "clean_uploads",
            &["AppContext", "Task", "TaskInfo"],
        ),
        Component::Job { name } => typed(
            "job",
            name,
            "send_digest",
            &[
                "AppContext",
                "Deserialize",
                "FilteredDebug",
                "Job",
                "Json",
                "Serialize",
            ],
        ),
        Component::Mailer { name, .. } => typed(
            "mailer",
            name,
            "user",
            &["AppContext", "Dir", "Mail", "Mailer", "Serialize"],
        ),
        Component::Notifier { name } => typed(
            "notifier",
            name,
            "deploy_finished",
            &["AppContext", "Channel", "Message", "Notifier", "Serialize"],
        ),
        Component::Data { name } => typed(
            "data",
            name,
            "countries",
            &["Deserialize", "OnceLock", "Serialize"],
        ),
        _ => Ok(()),
    }
}

/// The file of a controller in the list it is declared in: `controllers::controllers` is a module in
/// one of its own name.
fn names_its_folder(file: &str) -> bool {
    ["controllers", "views", "requests"].contains(&file)
}

/// A controller whose routes are not drawn yet. One that is there is skipped by the templates.
fn check_controller(rrgen: &RRgen, typed: &str, actions: &[String], root: &Path) -> Result<()> {
    let name = Name::parse(typed);
    if name.file.is_empty() || typed.starts_with(['/', ':']) || typed.ends_with(['/', ':']) {
        return refuse(format!(
            "`{typed}` cannot be the name of a controller: write the folders before it, like \
             `admin/posts`"
        ));
    }
    for part in name.folders.iter().chain([&name.file]) {
        module("controller", part, "posts")?;
    }
    let file = &name.file;
    // `controllers::admin::admin` is a module in one of its own name too.
    if names_its_folder(name.folders.first().unwrap_or(file))
        || names_its_folder(file)
        || name.folders.last() == Some(file)
    {
        return refuse(format!(
            "`{typed}` cannot be the name of a controller: its folder is called that. Pick another, \
             like `posts`"
        ));
    }
    if Inflect::to_plural(file).to_snake_case().is_empty() {
        return refuse(format!(
            "`{typed}` cannot be the name of a controller: it is too short to have a plural, which \
             its path is made of. Pick another, like `posts`"
        ));
    }
    let own = format!("src/controllers/{}.rs", name.path());
    if rrgen.exists(&own) {
        return refuse_second(format!(
            "`{own}` already exists. Add the action to it and draw its route in `src/routes.rs`, \
             pick another name, or run `cargo loco destroy controller {typed}` first"
        ));
    }
    // A folder of that name holds the controllers of a namespace.
    if rrgen.exists(&format!("src/controllers/{}/mod.rs", name.path())) {
        return refuse(format!(
            "`{typed}` cannot be the name of a controller: `src/controllers/{}/` is a namespace. \
             Pick another name",
            name.path()
        ));
    }
    let paths = controller::paths(rrgen, root, &name, actions);
    // The JSON of `post` is where the scaffold of `post` answers.
    let module = if name.folders.is_empty() && paths.iter().any(|path| path.starts_with("/api/")) {
        file.to_plural().to_snake_case()
    } else {
        name.module()
    };
    for path in paths {
        if let Some(line) = drawn(rrgen, &path, &module) {
            return refuse_second(already_drawn(&path, &line));
        }
    }
    Ok(())
}

/// The line of `src/routes.rs` that draws `path`, or the resources of `controller`.
fn drawn(rrgen: &RRgen, path: &str, controller: &str) -> Option<String> {
    let routes = rrgen.read("src/routes.rs")?;
    let resources = format!("resources!(controllers::{controller}");
    let at = drawn_paths(&routes)
        .into_iter()
        .find_map(|(line, drawn)| (drawn == path).then_some(line));
    let mut lines = routes.lines().map(str::trim);
    if let Some(at) = at {
        return lines.nth(at).map(ToString::to_string);
    }
    lines
        .filter(|line| !line.starts_with("//"))
        .find(|line| {
            line.split_once(&resources)
                .is_some_and(|(_, rest)| rest.starts_with([')', ',']))
        })
        .map(ToString::to_string)
}

/// Every path written in `routes`, each with the number of its line, and under the `scope` and
/// `namespace` blocks it stands in.
fn drawn_paths(routes: &str) -> Vec<(usize, String)> {
    let mut paths = Vec::new();
    // The path of every block that is open, and of the one about to open.
    let mut open = vec![String::new()];
    let mut next: Option<String> = None;
    for (at, line) in routes.lines().enumerate() {
        let mut rest = line;
        while let Some(found) = rest.find(['"', '{', '}', ';', '/']) {
            let (before, token) = rest.split_at(found);
            rest = &token[1..];
            let outer = open.last().cloned().unwrap_or_default();
            match &token[..1] {
                "{" => open.push(next.take().unwrap_or(outer)),
                "}" => {
                    open.pop();
                }
                ";" => next = None,
                "/" if rest.starts_with('/') => break,
                "\"" => {
                    let Some((text, after)) = rest.split_once('"') else {
                        break;
                    };
                    rest = after;
                    let path = format!("{outer}/{}", text.trim_matches('/'));
                    let path = path.trim_end_matches('/').to_string();
                    // The name of a block may stand on the line below its `scope(`.
                    let above = routes.lines().take(at).last().unwrap_or_default();
                    let before = if before.trim().is_empty() {
                        above
                    } else {
                        before
                    };
                    let before = before.trim_end();
                    let scope = before.ends_with(".scope(");
                    if scope || text.starts_with('/') {
                        paths.push((at, path.clone()));
                    }
                    if scope || before.ends_with(".namespace(") {
                        next = Some(path);
                    }
                }
                _ => {}
            }
        }
    }
    paths
}

fn already_drawn(path: &str, line: &str) -> String {
    format!(
        "`src/routes.rs` already draws `{path}`, with `{line}`: the app would not start with two. \
         Pick another name, or remove the old routes first (`cargo loco destroy`)"
    )
}

/// `name` in snake case, when it is made of letters, digits and separators.
fn spelled(what: &str, name: &str, example: &str) -> Result<String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "_-/:".contains(c);
    let snake = name.to_snake_case();
    if snake.is_empty()
        || !name.chars().all(allowed)
        || name.starts_with('_')
        || name.ends_with('_')
    {
        return refuse(format!(
            "`{name}` cannot be the name of a {what}: use letters, digits and single underscores \
             between words, like `{example}`"
        ));
    }
    Ok(snake)
}

/// `name` as the name of a file and a type: it does not start with a digit.
fn started(what: &str, name: &str, example: &str) -> Result<String> {
    let snake = spelled(what, name, example)?;
    if snake.starts_with(|c: char| c.is_ascii_digit()) {
        return refuse(format!(
            "`{name}` cannot be the name of a {what}: a name in Rust starts with a letter, like \
             `{example}`"
        ));
    }
    Ok(snake)
}

/// `name` as the name of a file: not a keyword either.
fn module(what: &str, name: &str, example: &str) -> Result<String> {
    let snake = started(what, name, example)?;
    if is_keyword(&snake) {
        return refuse(format!(
            "`{name}` cannot be the name of a {what}: `{snake}` is a word of Rust itself. Pick \
             another, like `{example}`"
        ));
    }
    Ok(snake)
}

/// `name` as the name of a file and of the type in it, which must not be one
/// of `taken`, the types the generated file uses.
fn typed(what: &str, name: &str, example: &str, taken: &[&str]) -> Result<()> {
    let snake = module(what, name, example)?;
    let type_name = heck::ToUpperCamelCase::to_upper_camel_case(snake.as_str());
    if taken.contains(&type_name.as_str()) || is_std_type(&type_name) {
        return refuse(taken_type(what, name, &type_name, example));
    }
    Ok(())
}

fn taken_type(what: &str, name: &str, type_name: &str, example: &str) -> String {
    format!(
        "`{name}` cannot be the name of a {what}: the code around it already uses a type called \
         `{type_name}`. Pick another, like `{example}`"
    )
}

/// The types and traits Rust brings into every file.
pub fn is_std_type(type_name: &str) -> bool {
    [
        "Box", "Clone", "Copy", "Default", "Drop", "Eq", "Err", "Fn", "FnMut", "FnOnce", "From",
        "Into", "Iterator", "None", "Ok", "Option", "Ord", "Result", "Self", "Send", "Sized",
        "Some", "String", "Sync", "ToString", "Vec",
    ]
    .contains(&type_name)
}

/// An action becomes a function of the controller.
fn function(action: &str) -> Result<()> {
    let snake = action.to_snake_case();
    let ascii = action
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ascii || snake.is_empty() || snake.starts_with(|c: char| c.is_ascii_digit()) {
        return refuse(format!(
            "`{action}` cannot be the name of an action: use lowercase words joined by \
             underscores, like `about_us`"
        ));
    }
    if is_keyword(&snake) || snake == "routes" {
        return refuse(format!(
            "`{action}` cannot be the name of an action: the word is taken. Pick another, like \
             `about_us`"
        ));
    }
    Ok(())
}

/// What the pages, views and routes of a scaffold need beside its model.
#[cfg(feature = "with-db")]
fn check_scaffold(
    rrgen: &RRgen,
    name: &str,
    fields: &[(String, String)],
    frontend: bool,
    root: &Path,
) -> Result<()> {
    let plural = table_name(name);
    if names_its_folder(&plural) {
        return refuse(format!(
            "`{name}` cannot be the name of a scaffold: its files would be called `{plural}`, as the \
             folder they are in. Pick another, like `post`"
        ));
    }
    let controller = format!("src/controllers/{plural}.rs");
    if rrgen.exists(&controller) {
        return refuse_second(format!(
            "`{controller}` already exists, and the scaffold writes its own. Pick another name, or \
             remove that controller first; for the model alone, run `generate model {name}`"
        ));
    }
    if fields
        .iter()
        .any(|(field, spec)| field == "view" && spec.starts_with("enum:"))
    {
        return refuse_field(format!(
            "`view` cannot be the name of an enum in a scaffold: its type would be called \
             `{}View`, as the view of the model. Pick another, like `layout`",
            name.to_singular().to_upper_camel_case()
        ));
    }
    let pages =
        crate::is_inertia(root) || (!frontend && rrgen.exists("src/initializers/view_engine.rs"));
    let path = if pages {
        format!("/{plural}")
    } else {
        format!("/api/{plural}")
    };
    if let Some(line) = drawn(rrgen, &path, &plural) {
        return refuse_second(already_drawn(&path, &line));
    }
    // The static files are served under it, and the router takes one of the two.
    if pages
        && let Some(yaml) = rrgen.read("config/development.yaml")
        && yaml
            .lines()
            .filter_map(|line| line.trim().strip_prefix("uri:"))
            .any(|uri| uri.trim().trim_matches(['"', '\'']) == path)
    {
        return refuse(format!(
            "`{name}` cannot be the name of a scaffold: the app serves its static files at \
             `{path}` (`uri` in config/development.yaml). Pick another name"
        ));
    }
    Ok(())
}

/// A migration that made the table already is taken for the model's: it has to have the columns.
#[cfg(feature = "with-db")]
fn check_migrated(root: &Path, name: &str, fields: &[(String, String)]) -> Result<()> {
    let table = table_name(name);
    let Some(migration) = migration_creating(root, &table) else {
        return Ok(());
    };
    let sources: String = migrations(root).into_iter().map(|(_, s)| s).collect();
    let mut missing = Vec::new();
    for column in column::columns_from_fields(fields)? {
        let named = match &column.kind {
            ColumnKind::Reference { fk_field, .. } => fk_field
                .clone()
                .unwrap_or_else(|| format!("{}_id", column.name)),
            _ => column.name.clone(),
        };
        if !sources.contains(&format!("\"{named}\"")) {
            missing.push(format!("`{named}`"));
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    refuse_second(format!(
        "`src/migrations/{migration}` already creates the table `{table}`, without {}. Add {} to \
         that migration, or generate one that does (`generate migration Add<Column>To{} \
         <column>:<type>`), and run this again",
        missing.join(", "),
        if missing.len() == 1 { "it" } else { "them" },
        table.to_upper_camel_case()
    ))
}

/// A model needs a type nothing else is called, a table name the database keeps
/// whole, and an app that has neither yet.
#[cfg(feature = "with-db")]
fn check_model(rrgen: &RRgen, name: &str, root: &Path) -> Result<()> {
    started("model", name, "post")?;
    let type_name = name.to_singular().to_upper_camel_case();
    if type_name.is_empty() {
        return refuse(format!(
            "`{name}` cannot be the name of a model: it is too short to have a singular. Pick a \
             longer one, like `post`"
        ));
    }
    // `#[model]` writes a module of the singular name.
    module("model", &name.to_singular(), "post")?;
    // One letter is what generic code calls its parameters.
    if type_name.len() == 1 || is_std_type(&type_name) || MODEL_TYPES.contains(&type_name.as_str())
    {
        return refuse(taken_type("model", name, &type_name, "post"));
    }
    let table = table_name(name);
    if table.len() > LONGEST_IDENTIFIER {
        return refuse(format!(
            "`{name}` cannot be the name of a model: its table `{table}` is {} characters long \
             and a database keeps {LONGEST_IDENTIFIER}. Pick a shorter one",
            table.len()
        ));
    }

    let file = format!("src/models/{}.rs", model::model_module(rrgen, name));
    if rrgen.exists(&file) {
        return refuse_second(format!(
            "the app already has the model `{type_name}`, in `{file}`. To change its table, \
             generate a migration (`generate migration Add<Column>To{} <column>:<type>`) and add \
             the field to the model; to write this one again, remove the old one first (`destroy \
             model {}`)",
            table.to_upper_camel_case(),
            type_name.to_snake_case(),
        ));
    }
    if let Some(migration) = migration_creating(root, &table) {
        // The one this generator would write: the model is what is missing.
        if !migration.ends_with(&format!("_create_{table}.rs")) {
            return refuse_second(format!(
                "the table `{table}` is already created by `src/migrations/{migration}`, but \
                 there is no model `{file}`. Write the model by hand over that table, or pick \
                 another name"
            ));
        }
        return Ok(());
    }
    check_dropped_table(root, &table)
}

/// A migration that adds a column the table has already fails when it runs, and
/// one that drops all of its fields does nothing.
#[cfg(feature = "with-db")]
fn check_kept_columns(migration: &str, fields: &[(String, String)]) -> Result<()> {
    let kind = infer::guess_migration_type(migration);
    let named = |names: &[&str]| fields.iter().find(|(field, _)| names.contains(&&**field));
    let (creates, removes) = (
        migration.starts_with("create_"),
        matches!(kind, infer::MigrationType::RemoveColumns { .. }),
    );
    let adds = creates || !(removes || matches!(kind, infer::MigrationType::Empty));
    if adds && named(&["id"]).is_some() {
        return refuse_field(
            "`id` is there twice: every table has it as its primary key. Leave it out".into(),
        );
    }
    if creates || matches!(kind, infer::MigrationType::Empty) {
        return Ok(());
    }
    if let Some((field, _)) = named(TIMESTAMPS) {
        let call = if removes {
            "remove_timestamps"
        } else {
            "add_timestamps"
        };
        return refuse_field(format!(
            "`{field}` is not a column to {} by itself: a new table gets `created_at` and \
             `updated_at` together. To change that on a table that is there, generate a migration \
             without fields, like `ChangeTimestamps`, and call `s.{call}(\"<table>\")` in it",
            if removes { "remove" } else { "add" }
        ));
    }
    Ok(())
}

/// The columns `timestamps()` gives a table.
#[cfg(feature = "with-db")]
const TIMESTAMPS: &[&str] = &["created_at", "updated_at"];

/// A new table gets its timestamps by itself, so a field of that name would be a second one.
#[cfg(feature = "with-db")]
fn check_timestamps(fields: &[(String, String)], with_tz: bool) -> Result<()> {
    let taken = fields
        .iter()
        .find(|(field, _)| TIMESTAMPS.contains(&&**field));
    match taken {
        Some((field, _)) if with_tz => refuse_field(format!(
            "`{field}` is there twice: a new table gets `created_at` and `updated_at` by itself. \
             Leave it out, or pass `--without-tz` and name the timestamps you want"
        )),
        _ => Ok(()),
    }
}

/// The fields as columns of one table: each spelled as a column, once. With
/// `model` they are also fields of its struct.
#[cfg(feature = "with-db")]
fn check_columns(fields: &[(String, String)], model: bool) -> Result<()> {
    // What each name was taken by.
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut enums: Vec<String> = Vec::new();
    if model {
        seen.insert("id".into(), "the primary key every table has".into());
    }
    for (name, spec) in fields {
        check_column(name, model)?;
        let col = column::parse_column(name, spec)?;
        let mut names = vec![];
        match &col.kind {
            ColumnKind::Reference { fk_field, .. } => {
                let key = fk_field.clone().unwrap_or_else(|| format!("{name}_id"));
                check_column(&key, model)?;
                if model {
                    let relation = key.strip_suffix("_id").unwrap_or(&key);
                    if RECORD_METHODS.contains(&relation) {
                        return refuse_field(format!(
                            "`{relation}` cannot be the name of a reference: every record has a \
                             method `{relation}()`, which the reference would hide. Pick another, \
                             like `{relation}_record:references{{to_table=<table>}}`"
                        ));
                    }
                    names.push(relation.to_string());
                }
                if !names.contains(&key) {
                    names.push(key);
                }
            }
            ColumnKind::Scalar(ScalarType::DecimalLen { precision, scale })
                if *precision == 0 || scale > precision =>
            {
                return refuse_field(format!(
                    "`{name}:{spec}` has no room for a digit: the precision counts every digit, and \
                     the scale those after the point, like `{name}:decimal_len:10:2`"
                ));
            }
            ColumnKind::Morph { targets } => {
                if model && targets.is_empty() {
                    return refuse_field(format!(
                        "`{name}:{spec}` does not say which models `{name}` can belong to, and the \
                         model does not compile without them. Name them, in quotes: \
                         `'{name}:morph{{Post,Article}}'`"
                    ));
                }
                for (at, target) in targets.iter().enumerate() {
                    if targets[..at].contains(target) {
                        return refuse_field(format!(
                            "`{name}:{spec}` names `{target}` twice. Leave one out"
                        ));
                    }
                }
                names.extend([format!("{name}_type"), format!("{name}_id")]);
                if model {
                    names.push(name.clone());
                }
            }
            ColumnKind::Scalar(ScalarType::Enum { values }) => {
                check_enum(name, values, model)?;
                if model && let Some((type_name, _)) = col.orm_enum() {
                    if enums.contains(&type_name) {
                        return refuse_field(format!(
                            "`{name}` cannot be the name of an enum: another field already gives \
                             the type `{type_name}`. Rename one"
                        ));
                    }
                    enums.push(type_name);
                }
                names.push(name.clone());
            }
            _ => names.push(name.clone()),
        }
        for column in names {
            if model && MODEL_METHODS.contains(&column.as_str()) {
                return refuse_field(format!(
                    "`{column}` cannot be the name of a field: every model has a `{column}` of \
                     its own. Pick another, like `{}`; the column can keep the name with \
                     `#[column(name = \"{column}\")]` on the field",
                    another(&column)
                ));
            }
            let by = format!("`{name}:{spec}`");
            if let Some(first) = seen.insert(column.clone(), by.clone()) {
                return refuse_field(format!(
                    "`{column}` is there twice: from {first} and from {by}. Leave one out or \
                     rename it"
                ));
            }
        }
    }
    Ok(())
}

/// One column name. A migration may name a column by a word of Rust; a struct
/// field cannot be.
#[cfg(feature = "with-db")]
fn check_column(name: &str, model: bool) -> Result<()> {
    let plain = name.strip_prefix("r#").unwrap_or(name);
    let snake = plain.to_snake_case();
    let ascii = plain.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ascii || snake.is_empty() || snake.starts_with(|c: char| c.is_ascii_digit()) {
        return refuse_field(format!(
            "`{name}` cannot be the name of a field: start with a letter and use lowercase \
             letters, digits and single underscores between words, like `published_at`"
        ));
    }
    if model && is_keyword(&snake) {
        return refuse_field(format!(
            "`{name}` cannot be the name of a field: `{snake}` is a word of Rust itself. Pick \
             another, like `{}`; the column can keep the name with `#[column(name = \
             \"{snake}\")]` on the field",
            another(&snake)
        ));
    }
    if snake != name {
        return refuse_field(format!(
            "`{name}` cannot be the name of a field: write `{snake}`, as columns are spelled"
        ));
    }
    if name.len() > LONGEST_IDENTIFIER {
        return refuse_field(format!(
            "`{name}` cannot be the name of a field: it is {} characters long and a database \
             keeps {LONGEST_IDENTIFIER}. Pick a shorter one",
            name.len()
        ));
    }
    Ok(())
}

/// A name to use in place of the taken `word`.
#[cfg(feature = "with-db")]
fn another(word: &str) -> String {
    match word {
        "type" => "kind".into(),
        "count" => "total".into(),
        "key" => "code".into(),
        "first" | "last" | "new" | "all" | "none" | "final" | "abstract" => format!("is_{word}"),
        _ => format!("{word}_value"),
    }
}

/// The values of an enum become its variants and its predicates.
#[cfg(feature = "with-db")]
fn check_enum(name: &str, values: &[String], model: bool) -> Result<()> {
    if model && ["column", "columns", "logger", "attributes"].contains(&name) {
        return refuse_field(format!(
            "`{name}` cannot be the name of an enum: every model has one of its own. Pick \
             another, like `status`"
        ));
    }
    let mut seen = vec![];
    for value in values {
        let snake = value.to_snake_case();
        let ascii = value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
        if !ascii || snake.is_empty() || snake.starts_with(|c: char| c.is_ascii_digit()) {
            return refuse_field(format!(
                "`{value}` cannot be a value of the enum `{name}`: start with a letter and use \
                 letters, digits and underscores, like `in_review`"
            ));
        }
        if model && ENUM_VALUES.contains(&snake.as_str()) {
            return refuse_field(format!(
                "`{value}` cannot be a value of the enum `{name}`: every model has a `{snake}` of \
                 its own. Pick another, like `{}`",
                another(&snake)
            ));
        }
        if seen.contains(&snake) {
            return refuse_field(format!(
                "the enum `{name}` has the value `{snake}` twice. Leave one out"
            ));
        }
        seen.push(snake);
    }
    Ok(())
}

/// Enum values that would hide what a model or its queries answer to, or
/// cannot be a variant.
#[cfg(feature = "with-db")]
const ENUM_VALUES: [&str; 19] = [
    "new",
    "public",
    "private",
    "protected",
    "name",
    "superclass",
    "query",
    "find",
    "filter",
    "records",
    "to_ary",
    "scope_for_create",
    "id",
    "valid",
    "save",
    "change",
    "reload",
    "delete",
    "self",
];

/// SQLite has no array columns.
#[cfg(feature = "with-db")]
fn check_arrays(fields: &[(String, String)], root: &Path) -> Result<()> {
    if !uses_sqlite(root) {
        return Ok(());
    }
    for (name, spec) in fields {
        if matches!(
            column::parse_column(name, spec).map(|c| c.kind),
            Ok(ColumnKind::Array(_))
        ) {
            return refuse_field(format!(
                "`{name}:{spec}`: an array column needs PostgreSQL, and `database.uri` in \
                 config/development.yaml is SQLite. Use `{name}:json`, or a model of its own"
            ));
        }
    }
    Ok(())
}

/// Whether the app develops against SQLite. The settings are read as text:
/// the address is usually inside a `get_env` tag.
#[cfg(feature = "with-db")]
fn uses_sqlite(root: &Path) -> bool {
    let Ok(yaml) = files::read_to_string(&root.join("config/development.yaml")) else {
        return false;
    };
    yaml.lines()
        .skip_while(|line| !line.starts_with("database:"))
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with([' ', '\t', '#']))
        .filter_map(|line| line.trim().strip_prefix("uri:"))
        .any(|uri| uri.contains("sqlite:"))
}

/// The migrations of the app, oldest first, as `(file name, source)`.
#[cfg(feature = "with-db")]
fn migrations(root: &Path) -> Vec<(String, String)> {
    let dir = root.join("src/migrations");
    let mut names = files::names_in(&dir);
    names.sort();
    names
        .into_iter()
        .filter(|name| name != "mod.rs" && Path::new(name).extension().is_some_and(|e| e == "rs"))
        .filter_map(|name| {
            let source = files::read_to_string(&dir.join(&name)).ok()?;
            Some((name, source))
        })
        .collect()
}

/// The migration that created `table`, if the table is still there after all
/// of them.
#[cfg(feature = "with-db")]
fn migration_creating(root: &Path, table: &str) -> Option<String> {
    let table = regex::escape(table);
    let regex_for = |pattern: &str| Regex::new(&pattern.replace("TABLE", &table));
    let making = regex_for(
        r#"(?i)\bcreate_\w*table\w*\(\s*"TABLE"|\brename_table\([^)]*,\s*"TABLE"|\bcreate\s+table\s+(?:if\s+not\s+exists\s+)?["`\\]*(?:\w+["`\\]*\.["`\\]*)?TABLE\b"#,
    )
    .ok()?;
    let dropping = regex_for(
        r#"(?i)\bdrop_\w*table\w*\(\s*"TABLE"|\brename_table\(\s*"TABLE"|\bdrop\s+table\s+(?:if\s+exists\s+)?["`\\]*TABLE\b"#,
    )
    .ok()?;
    let mut created = None;
    for (name, source) in migrations(root) {
        if making.is_match(&source) {
            created = Some(name);
        } else if dropping.is_match(&source) {
            created = None;
        }
    }
    created
}

/// The table was dropped, and the migration that made it keeps the name the new one would have.
#[cfg(feature = "with-db")]
fn check_dropped_table(root: &Path, table: &str) -> Result<()> {
    let end = format!("_create_{table}.rs");
    // `m20250131_120000_create_posts.rs`
    let old = migrations(root)
        .into_iter()
        .map(|(name, _)| name)
        .find(|name| name.len() == 16 + end.len() && name.ends_with(&end));
    old.map_or(Ok(()), |old| {
        let version = &old[..16];
        refuse_second(format!(
            "the table `{table}` is gone, but `src/migrations/{old}` keeps the name \
             `create_{table}`, and two migrations cannot share one. Rename that file and its line \
             in `src/migrations/mod.rs`, to `{version}_create_first_{table}` for example (its \
             version keeps it applied), and run this again"
        ))
    })
}

/// A migration that creates `table` is refused when the app has the table.
#[cfg(feature = "with-db")]
pub fn check_new_table(root: &Path, table: &str) -> Result<()> {
    if let Some(migration) = migration_creating(root, table) {
        return refuse_second(format!(
            "the table `{table}` is already created by `src/migrations/{migration}`. To change \
             it, generate `migration Add<Column>To{} <column>:<type>`",
            table.to_upper_camel_case()
        ));
    }
    check_dropped_table(root, table)
}

/// A join table is refused when the app has one between the same tables, in either order.
#[cfg(feature = "with-db")]
pub fn check_new_join_table(root: &Path, one: &str, other: &str) -> Result<()> {
    let named = |a: &str, b: &str| {
        let regex = format!(
            r#"\b(create|drop)_join_table(?:_\w+)?\(\s*"{}",\s*"{}""#,
            regex::escape(a),
            regex::escape(b)
        );
        Regex::new(&regex).ok()
    };
    let (Some(straight), Some(turned)) = (named(one, other), named(other, one)) else {
        return Ok(());
    };
    let mut made = None;
    for (name, source) in migrations(root) {
        for found in straight
            .captures_iter(&source)
            .chain(turned.captures_iter(&source))
        {
            made = (&found[1] == "create").then(|| name.clone());
        }
    }
    made.map_or(Ok(()), |migration| {
        refuse_second(format!(
            "the join table of `{one}` and `{other}` is already created by \
             `src/migrations/{migration}`"
        ))
    })
}

/// Whether a model, a migration or `db/schema.rs` of the app has `table`.
#[cfg(feature = "with-db")]
fn has_table(rrgen: &RRgen, root: &Path, table: &str) -> bool {
    let model = model::model_module(rrgen, table);
    if rrgen.exists(&format!("src/models/{model}.rs")) || migration_creating(root, table).is_some()
    {
        return true;
    }
    let mentions = |file: &Path, call: &str| {
        let call = Regex::new(&format!(r#"\b{call}\s*"{}""#, regex::escape(table)));
        files::read_to_string(file)
            .is_ok_and(|source| call.is_ok_and(|call| call.is_match(&source)))
    };
    let models = root.join("src/models");
    joins(root, table)
        || mentions(&root.join("db/schema.rs"), r"create_table\w*\(")
        || files::names_in(&models)
            .iter()
            .any(|file| mentions(&models.join(file), "table_name ="))
}

/// Whether `table` is a join table of the migrations, by the name Rails gives one or its own.
#[cfg(feature = "with-db")]
fn joins(root: &Path, table: &str) -> bool {
    let Ok(call) = Regex::new(
        r#"\b(create_|drop_)?join_table(?:_\w+)?\(\s*"(\w+)",\s*"(\w+)"(?:\s*\)\s*\.table_name\(\s*"(\w+)")?"#,
    ) else {
        return false;
    };
    // `users` and `groups` make `groups_users`; what both names begin with is written once.
    let made_of = |first: &str, second: &str| {
        table
            .strip_prefix(first)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|rest| second == rest || second.ends_with(&format!("_{rest}")))
    };
    let mut there = false;
    for (_, source) in migrations(root) {
        for found in call.captures_iter(&source) {
            let named = found.get(4).map_or_else(
                || made_of(&found[2], &found[3]) || made_of(&found[3], &found[2]),
                |name| name.as_str() == table,
            );
            if named {
                there = found.get(1).is_none_or(|verb| verb.as_str() == "create_");
            }
        }
    }
    there
}

/// What to say of a migration that changes a table the app does not have. Rails writes such a
/// migration without a word, and `db:migrate` fails; the table may be another program's.
#[cfg(feature = "with-db")]
pub fn missing_table(rrgen: &RRgen, root: &Path, table: &str) -> Option<String> {
    let table = crate::inflect::table_name(table);
    (!has_table(rrgen, root, &table)).then(|| {
        format!(
            "Warning: no migration or model of the app has the table `{table}`, so `db migrate` \
             fails unless something else made it. If the name is wrong, undo this with `cargo \
             loco destroy migration <name>`"
        )
    })
}

/// The references of a migration to tables the app does not have. `own` is the
/// table the migration itself is about.
#[cfg(feature = "with-db")]
pub fn check_reference_tables(
    rrgen: &RRgen,
    root: &Path,
    own: &str,
    references: &[serde_json::Value],
) -> Result<()> {
    for reference in references {
        let text = |key: &str| reference[key].as_str().unwrap_or_default();
        let (table, relation) = (text("table"), text("relation"));
        if table == own || has_table(rrgen, root, table) {
            continue;
        }
        return refuse_field(format!(
            "`{relation}:references` points at the table `{table}`, which no migration or model \
             of the app has. Generate it first (`generate model {} ...`), or name the table the \
             key points at: `{relation}:references{{to_table=<table>}}`",
            text("module"),
        ));
    }
    Ok(())
}

/// Types and modules the generated files of a model use by name.
#[cfg(feature = "with-db")]
const MODEL_TYPES: [&str; 23] = [
    "App",
    "Decimal",
    "Deserialize",
    "Form",
    "Format",
    "Header",
    "Id",
    "Inertia",
    "Json",
    "Orm",
    "Pager",
    "PaginationQuery",
    "Query",
    "Record",
    "Response",
    "Serde",
    "Serialize",
    "StatusCode",
    "Tera",
    "TeraView",
    "Timestamp",
    "Uuid",
    "With",
];

#[cfg(all(test, feature = "with-db"))]
mod tests {
    #[test]
    fn the_names_the_model_macro_refuses_are_refused_here() {
        let source = include_str!("../../loco-orm-macros/src/lib.rs");
        let (_, list) = source
            .split_once("const RECORD_METHODS: &[&str] = &[")
            .unwrap();
        let (list, _) = list.split_once("];").unwrap();
        let theirs: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(super::RECORD_METHODS, theirs);
    }
}
