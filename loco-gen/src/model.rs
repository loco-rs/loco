use std::path::Path;

use crate::inflect::{model_name, table_name, Inflect};
use crate::RRgen;
use heck::ToSnakeCase;
use heck::ToUpperCamelCase;
use serde_json::{json, Value};

use crate::{
    column::{self, ColumnKind},
    render_template, AppInfo, GenerateResults, Result,
};

/// One non-reference column, as the loco-orm templates consume it.
fn column_vars(col: &column::Column) -> Value {
    let (method, args) = col.orm_call();
    let enum_def = col.orm_enum();
    let rust_type = col.orm_rust_type();
    // Loco keeps a `Timestamp` of these names itself, and takes no other type unless told to.
    let unmanaged = matches!(col.name.as_str(), "created_at" | "updated_at")
        && !["Timestamp", "Option<Timestamp>"].contains(&rust_type.as_str());
    json!({
        "name": col.name,
        "method": method,
        "args": args,
        "mods": col.orm_modifiers(),
        "rust_type": rust_type,
        "unmanaged": unmanaged,
        "validate": col.orm_validate(),
        "default": col.is_counter(),
        "decimal": col.orm_decimal(),
        "enum_name": enum_def.as_ref().map(|(n, _)| n.clone()),
        "enum_variants": enum_def.map(|(_, v)| v),
    })
}

/// One `references` column: a `belongs_to` on the new model.
///
/// `user:references` gives relation `user` on key `user_id`, pointing at
/// `users`. `user:references:admin_id` keeps the table but names the key
/// `admin_id`, and the relation `admin`. `author:references{to_table=users}`
/// keeps the relation `author` and key `author_id` but points at `users`.
fn reference_vars(col: &column::Column, target: &str, fk_field: Option<&str>) -> Value {
    let fk = fk_field.map_or_else(|| format!("{}_id", col.name), ToString::to_string);
    let relation = fk_field.map_or_else(
        || col.name.to_snake_case(),
        |f| f.strip_suffix("_id").unwrap_or(f).to_string(),
    );
    let renamed = col.name.to_snake_case() != target.to_snake_case();
    json!({
        "relation": relation,
        "fk": fk,
        "custom_fk": fk_field.is_some() || renamed,
        "table": table_name(target),
        "module": default_module(target),
        "model": target.to_singular().to_upper_camel_case(),
        "nullable": col.nullable,
        "unique": col.unique,
    })
}

/// Splits the DSL fields into the template vars `(columns, references)`.
///
/// Parses every field through [`column::columns_from_fields`], the single
/// source of truth for column type information. References never appear in
/// `columns`: they become a `belongs_to` and a typed `Id<Target>` key.
pub fn get_columns_and_references(fields: &[(String, String)]) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut columns = Vec::new();
    let mut references = Vec::new();
    for col in column::columns_from_fields(fields)? {
        match &col.kind {
            ColumnKind::Reference { target, fk_field } => {
                references.push(reference_vars(&col, target, fk_field.as_deref()));
            }
            ColumnKind::Morph { .. } => {}
            _ => columns.push(column_vars(&col)),
        }
    }
    Ok((columns, references))
}

/// The polymorphic references among the DSL fields, as template vars: the field `name`, its
/// generated enum (`commentable` is a `Commentable`), and the `targets` (model and module).
pub fn morph_vars(fields: &[(String, String)]) -> Result<Vec<Value>> {
    let mut morphs = Vec::new();
    for col in column::columns_from_fields(fields)? {
        let ColumnKind::Morph { targets } = &col.kind else {
            continue;
        };
        let targets: Vec<Value> = targets
            .iter()
            .map(|t| json!({"model": t, "module": default_module(t)}))
            .collect();
        morphs.push(json!({
            "name": col.name,
            "enum_name": col.name.to_upper_camel_case(),
            "targets": targets,
        }));
    }
    Ok(morphs)
}

/// The `use super::<module>::<Model>;` lines of a model: its reference and polymorphic targets
/// (other than itself), deduplicated and ordered by module so the file is already rustfmt-sorted.
fn model_imports(self_module: &str, references: &[Value], morphs: &[Value]) -> Vec<Value> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut add = |module: &Value, model: &Value| {
        let (module, model) = (
            module.as_str().unwrap_or_default(),
            model.as_str().unwrap_or_default(),
        );
        if module != self_module && !found.iter().any(|(m, _)| m == module) {
            found.push((module.to_string(), model.to_string()));
        }
    };
    for r in references {
        add(&r["module"], &r["model"]);
    }
    for t in morphs
        .iter()
        .flat_map(|m| m["targets"].as_array().into_iter().flatten())
    {
        add(&t["module"], &t["model"]);
    }
    found.sort();
    found
        .into_iter()
        .map(|(module, model)| json!({"module": module, "model": model}))
        .collect()
}

/// A polymorphic target must be a model of the app (the model is imported by it).
fn require_morph_targets(rrgen: &RRgen, self_module: &str, morphs: &[Value]) -> Result<()> {
    for m in morphs {
        for t in m["targets"].as_array().into_iter().flatten() {
            let module = t["module"].as_str().unwrap_or_default();
            if module == self_module || rrgen.exists(&format!("src/models/{module}.rs")) {
                continue;
            }
            return Err(crate::Error::InvalidField(format!(
                "`{}:morph{{..}}` names `{}`, but there is no model `src/models/{module}.rs`. \
                 Generate it first (`generate model {module} ...`)",
                m["name"].as_str().unwrap_or_default(),
                t["model"].as_str().unwrap_or_default(),
            )));
        }
    }
    Ok(())
}

/// The module a model is written to: `post` for `Post`, as in Rails.
fn default_module(name: &str) -> String {
    let singular = model_name(name);
    if crate::names::is_keyword(&singular) {
        table_name(name)
    } else {
        singular
    }
}

/// The module the model `name` lives in: the file the app already has, or
/// [`default_module`]. An app may have named its file after the table
/// (`src/models/posts.rs`); that file is found and kept.
pub fn model_module(rrgen: &RRgen, name: &str) -> String {
    let module = default_module(name);
    let plural = table_name(name);
    let exists = |module: &str| rrgen.exists(&format!("src/models/{module}.rs"));
    if !exists(&module) && exists(&plural) {
        return plural;
    }
    module
}

/// Points `target` at the file the app keeps that model in.
fn find_module(rrgen: &RRgen, target: &mut Value) {
    let module = model_module(rrgen, target["model"].as_str().unwrap_or_default());
    target["module"] = json!(module);
}

/// The references whose target model file exists in the app: those models
/// get a `has_many` back to the new one. A target that is not there yet
/// (or is the model itself) is left alone.
fn has_many_targets(rrgen: &RRgen, self_module: &str, references: &[Value]) -> Vec<Value> {
    references
        .iter()
        .filter(|r| {
            let module = r["module"].as_str().unwrap_or_default();
            module != self_module && rrgen.exists(&format!("src/models/{module}.rs"))
        })
        .cloned()
        .collect()
}

/// A `references` column must point at a model that exists: generating
/// `author:references` used to invent an `authors` table and
/// `use super::author::Author`, which does not compile.
fn require_reference_targets(rrgen: &RRgen, self_module: &str, references: &[Value]) -> Result<()> {
    for r in references {
        let module = r["module"].as_str().unwrap_or_default();
        if module == self_module || rrgen.exists(&format!("src/models/{module}.rs")) {
            continue;
        }
        let relation = r["relation"].as_str().unwrap_or_default();
        return Err(crate::Error::InvalidField(format!(
            "`{relation}:references` points at the model `{module}`, but there is no model \
             `src/models/{module}.rs`. Generate it first (`generate model {module} ...`), or \
             name the model the key points at: `{relation}:references{{to_table=<table>}}`"
        )));
    }
    Ok(())
}

/// Whether there is an `src/app.rs` whose `Hooks::models` lists the models.
pub fn lists_models(rrgen: &RRgen) -> bool {
    rrgen.exists("src/app.rs")
}

pub fn generate(
    rrgen: &RRgen,
    name: &str,
    with_tz: bool,
    fields: &[(String, String)],
    appinfo: &AppInfo,
) -> Result<GenerateResults> {
    let pkg_name: &str = &appinfo.app_name;
    let ts = crate::migration::next_timestamp(&appinfo.working_dir);

    let (mut columns, mut references) = get_columns_and_references(fields)?;
    for reference in &mut references {
        find_module(rrgen, reference);
    }
    // Enums are namespaced by their model (`PostStatus`), so two models can
    // both have a `status` column.
    let prefix = name.to_singular().to_upper_camel_case();
    for col in &mut columns {
        let Some(base) = col["enum_name"].as_str().map(ToString::to_string) else {
            continue;
        };
        let full = format!("{prefix}{base}");
        // The last one: `Option<Option>` is a nullable column named `option`.
        let mut rust = col["rust_type"].as_str().unwrap_or_default().to_string();
        if let Some(at) = rust.rfind(&base) {
            rust.replace_range(at..at + base.len(), &full);
        }
        col["enum_name"] = json!(full);
        col["rust_type"] = json!(rust);
    }
    let module = model_module(rrgen, name);
    require_reference_targets(rrgen, &module, &references)?;
    let mut morphs = morph_vars(fields)?;
    for target in morphs
        .iter_mut()
        .filter_map(|m| m["targets"].as_array_mut())
        .flatten()
    {
        find_module(rrgen, target);
    }
    require_morph_targets(rrgen, &module, &morphs)?;
    let targets = has_many_targets(rrgen, &module, &references);
    let imports = model_imports(&module, &references, &morphs);
    let enums: Vec<&Value> = columns
        .iter()
        .filter(|c| !c["enum_name"].is_null())
        .collect();

    let vars = json!({
        "name": name,
        "table": table_name(name),
        "fixtures": crate::fixture::vars(rrgen, &column::columns_from_fields(fields)?),
        "module": module,
        "lists_models": lists_models(rrgen),
        "ts": ts,
        "with_tz": with_tz,
        "pkg_name": pkg_name,
        "columns": columns,
        "references": references,
        "morphs": morphs,
        "imports": imports,
        "has_many_targets": targets,
        "enums": enums,
    });
    render_template(rrgen, Path::new("model"), &vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_field(name: &str, field_type: &str) -> (String, String) {
        (name.to_string(), field_type.to_string())
    }

    fn parse(fields: &[(String, String)]) -> (Vec<Value>, Vec<Value>) {
        get_columns_and_references(fields).expect("Failed to parse fields")
    }

    #[test]
    fn string_columns_carry_nullability_and_validation() {
        let (cols, refs) = parse(&[
            to_field("expect_string_null", "string"),
            to_field("expect_string", "string!"),
            to_field("expect_unique", "string^"),
        ]);
        assert!(refs.is_empty());
        assert_eq!(cols[0]["method"], "string");
        assert_eq!(cols[0]["mods"], ".null()");
        assert_eq!(cols[0]["rust_type"], "Option<String>");
        assert_eq!(cols[1]["mods"], "");
        assert_eq!(cols[1]["rust_type"], "String");
        assert_eq!(cols[1]["validate"], "#[validate(presence)]");
        assert_eq!(cols[2]["mods"], ".unique()");
    }

    #[test]
    fn array_columns_use_the_element_builder() {
        let (cols, _) = parse(&[to_field("tags", "array:string!")]);
        assert_eq!(cols[0]["method"], "array");
        assert_eq!(cols[0]["rust_type"], "Vec<String>");
        assert!(cols[0]["args"].as_str().unwrap().contains("e.string()"));
    }

    #[test]
    fn references_are_never_columns() {
        let (cols, refs) = parse(&[
            to_field("user", "references"),
            to_field("post", "references"),
        ]);
        assert!(cols.is_empty());
        assert_eq!(refs[0]["fk"], "user_id");
        assert_eq!(refs[0]["table"], "users");
        assert_eq!(refs[0]["model"], "User");
        assert_eq!(refs[0]["relation"], "user");
        assert_eq!(refs[1]["fk"], "post_id");
    }

    #[test]
    fn custom_reference_key_names_the_relation() {
        let (_, refs) = parse(&[to_field("user", "references:admin_id")]);
        assert_eq!(refs[0]["fk"], "admin_id");
        assert_eq!(refs[0]["relation"], "admin");
        assert_eq!(refs[0]["table"], "users");
        assert_eq!(refs[0]["custom_fk"], true);
    }

    #[test]
    fn unknown_or_malformed_types_are_rejected() {
        assert!(get_columns_and_references(&[to_field("name", "string:2")]).is_err());
        assert!(get_columns_and_references(&[to_field("post", "strng")]).is_err());
    }

    #[test]
    fn integers_are_64_bit_and_decimals_are_decimal() {
        let (cols, _) = parse(&[
            to_field("hits", "int!"),
            to_field("views", "big_int!"),
            to_field("small", "small_int!"),
            to_field("price", "decimal!"),
        ]);
        assert_eq!(cols[0]["rust_type"], "i64");
        assert_eq!(cols[1]["rust_type"], "i64");
        assert_eq!(cols[2]["rust_type"], "i16");
        assert_eq!(cols[3]["rust_type"], "Decimal");
    }
}
