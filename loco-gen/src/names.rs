//! The names a generator is given, checked before anything is written: one that
//! cannot become a file, a type, a column or a function is refused with the
//! change that makes it work.

#[cfg(feature = "with-db")]
use std::collections::BTreeMap;
#[cfg(feature = "with-db")]
use std::path::Path;

use heck::ToSnakeCase;
#[cfg(feature = "with-db")]
use heck::ToUpperCamelCase;
#[cfg(feature = "with-db")]
use regex::Regex;

#[cfg(feature = "with-db")]
use crate::{
    column::{self, ColumnKind, ScalarType},
    files,
    inflect::Inflect,
    model,
};
use crate::{AppInfo, Component, Error, RRgen, Result};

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

/// Whether `word` cannot name a module or a variable in Rust.
pub fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

const fn refuse<T>(message: String) -> Result<T> {
    Err(Error::Message(message))
}

/// Checks every name of `component`, and that what it adds is not there yet.
pub fn check(rrgen: &RRgen, component: &Component, appinfo: &AppInfo) -> Result<()> {
    #[cfg(not(feature = "with-db"))]
    let _ = (rrgen, appinfo);
    match component {
        #[cfg(feature = "with-db")]
        Component::Model { name, fields, .. } | Component::Scaffold { name, fields, .. } => {
            check_model(rrgen, name, &appinfo.working_dir)?;
            check_columns(fields, true)?;
            check_arrays(fields, &appinfo.working_dir)
        }
        #[cfg(feature = "with-db")]
        Component::Migration { name, fields, .. } => {
            spelled("migration", name, "AddNameToUsers")?;
            check_columns(fields, false)?;
            check_arrays(fields, &appinfo.working_dir)
        }
        Component::Controller { name, actions, .. } => {
            module("controller", name, "posts")?;
            for action in actions {
                function(action)?;
            }
            Ok(())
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
fn is_std_type(type_name: &str) -> bool {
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

/// A model needs a type nothing else is called, a table name the database keeps
/// whole, and an app that has neither yet.
#[cfg(feature = "with-db")]
fn check_model(rrgen: &RRgen, name: &str, root: &Path) -> Result<()> {
    started("model", name, "post")?;
    let type_name = name.to_singular().to_upper_camel_case();
    // `#[model]` writes a module of the singular name.
    module("model", &name.to_singular(), "post")?;
    // One letter is what generic code calls its parameters.
    if type_name.len() == 1 || is_std_type(&type_name) || MODEL_TYPES.contains(&type_name.as_str())
    {
        return refuse(taken_type("model", name, &type_name, "post"));
    }
    let table = name.to_plural().to_snake_case();
    if table.len() > LONGEST_IDENTIFIER {
        return refuse(format!(
            "`{name}` cannot be the name of a model: its table `{table}` is {} characters long \
             and a database keeps {LONGEST_IDENTIFIER}. Pick a shorter one",
            table.len()
        ));
    }

    let file = format!("src/models/{}.rs", model::model_module(rrgen, name));
    if rrgen.exists(&file) {
        return refuse(format!(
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
            return refuse(format!(
                "the table `{table}` is already created by `src/migrations/{migration}`, but \
                 there is no model `{file}`. Write the model by hand over that table, or pick \
                 another name"
            ));
        }
    }
    Ok(())
}

/// The fields as columns of one table: each spelled as a column, once. With
/// `model` they are also fields of its struct.
#[cfg(feature = "with-db")]
fn check_columns(fields: &[(String, String)], model: bool) -> Result<()> {
    // What each name was taken by.
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    if model {
        seen.insert("id".into(), "the primary key every table has".into());
    }
    for (name, spec) in fields {
        check_column(name, model)?;
        if model::IGNORE_FIELDS.contains(&name.as_str()) {
            continue;
        }
        let col = column::parse_column(name, spec)?;
        let mut names = vec![];
        match &col.kind {
            ColumnKind::Reference { fk_field, .. } => {
                let key = fk_field.clone().unwrap_or_else(|| format!("{name}_id"));
                check_column(&key, model)?;
                if model {
                    names.push(key.strip_suffix("_id").unwrap_or(&key).to_string());
                }
                if !names.contains(&key) {
                    names.push(key);
                }
            }
            ColumnKind::Morph { .. } => {
                names.extend([format!("{name}_type"), format!("{name}_id")]);
                if model {
                    names.push(name.clone());
                }
            }
            ColumnKind::Scalar(ScalarType::Enum { values }) if model => {
                check_enum(name, values)?;
                names.push(name.clone());
            }
            _ => names.push(name.clone()),
        }
        for column in names {
            if model && MODEL_METHODS.contains(&column.as_str()) {
                return refuse(format!(
                    "`{column}` cannot be the name of a field: every model has a `{column}` of \
                     its own. Pick another, like `{}`; the column can keep the name with \
                     `#[column(name = \"{column}\")]` on the field",
                    another(&column)
                ));
            }
            let by = format!("`{name}:{spec}`");
            if let Some(first) = seen.insert(column.clone(), by.clone()) {
                return refuse(format!(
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
        return refuse(format!(
            "`{name}` cannot be the name of a field: start with a letter and use lowercase \
             letters, digits and single underscores between words, like `published_at`"
        ));
    }
    if model && is_keyword(&snake) {
        return refuse(format!(
            "`{name}` cannot be the name of a field: `{snake}` is a word of Rust itself. Pick \
             another, like `{}`; the column can keep the name with `#[column(name = \
             \"{snake}\")]` on the field",
            another(&snake)
        ));
    }
    if snake != name {
        return refuse(format!(
            "`{name}` cannot be the name of a field: write `{snake}`, as columns are spelled"
        ));
    }
    if name.len() > LONGEST_IDENTIFIER {
        return refuse(format!(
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
fn check_enum(name: &str, values: &[String]) -> Result<()> {
    if ["column", "columns", "logger", "attributes"].contains(&name) {
        return refuse(format!(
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
            return refuse(format!(
                "`{value}` cannot be a value of the enum `{name}`: start with a letter and use \
                 letters, digits and underscores, like `in_review`"
            ));
        }
        if ENUM_VALUES.contains(&snake.as_str()) {
            return refuse(format!(
                "`{value}` cannot be a value of the enum `{name}`: every model has a `{snake}` of \
                 its own. Pick another, like `{}`",
                another(&snake)
            ));
        }
        if seen.contains(&snake) {
            return refuse(format!(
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
            return refuse(format!(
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

/// A migration that creates `table` is refused when the app has the table.
#[cfg(feature = "with-db")]
pub fn check_new_table(root: &Path, table: &str) -> Result<()> {
    if let Some(migration) = migration_creating(root, table) {
        return refuse(format!(
            "the table `{table}` is already created by `src/migrations/{migration}`. To change \
             it, generate `migration Add<Column>To{} <column>:<type>`",
            table.to_upper_camel_case()
        ));
    }
    Ok(())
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
        let model = model::model_module(rrgen, table);
        if table == own
            || rrgen.exists(&format!("src/models/{model}.rs"))
            || migration_creating(root, table).is_some()
        {
            continue;
        }
        return refuse(format!(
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
const MODEL_TYPES: [&str; 20] = [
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
    "Serialize",
    "StatusCode",
    "TeraView",
    "Timestamp",
    "Uuid",
];
