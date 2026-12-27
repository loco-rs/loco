use std::{collections::BTreeSet, path::Path};

use crate::inflect::Inflect;
use crate::RRgen;
use heck::{ToLowerCamelCase, ToSnakeCase, ToUpperCamelCase};
use serde_json::{json, Value};

use crate::{
    column::{self, Column, ColumnKind, ScalarType},
    files, model, render_template, AppInfo, GenerateResults, Result,
};

/// Which pages a scaffold writes, by the app it runs in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    /// A JSON API under `/api`, and React pages over it when the app has a
    /// client-side `frontend/`.
    Api { frontend: bool },
    /// All seven actions, as Inertia pages.
    Inertia,
    /// All seven actions, as HTML pages in `assets/views`.
    Html,
}

/// The model, its view type and its controller, with request tests. An app
/// that renders Tera views gets HTML pages for all seven actions, an Inertia
/// app gets React pages for them, and any other a JSON API.
///
/// `auth` is the default: the routes need a signed-in user. `--no-auth` draws
/// them in `allow_unauthenticated`.
pub fn generate(
    rrgen: &RRgen,
    name: &str,
    with_tz: bool,
    fields: &[(String, String)],
    frontend: bool,
    auth: bool,
    appinfo: &AppInfo,
) -> Result<GenerateResults> {
    // - scaffold is never a link table
    // - never run with migration_only, because the controllers will refer to the
    //   models. the models only arrive after migration and entities sync.
    if let Some((field, _)) = fields.iter().find(|(n, s)| {
        matches!(
            column::parse_column(n, s).map(|c| c.kind),
            Ok(ColumnKind::Morph { .. })
        )
    }) {
        return Err(crate::Error::InvalidField(format!(
            "`{field}` is a polymorphic reference, which a scaffold cannot edit as a form field: \
             generate the model (`generate model`) and write the controller by hand"
        )));
    }
    let flavor = if crate::is_inertia(&appinfo.working_dir) {
        Flavor::Inertia
    } else if !frontend && rrgen.exists("src/initializers/view_engine.rs") {
        Flavor::Html
    } else {
        Flavor::Api { frontend }
    };
    let protected = crate::has_authentication(rrgen);
    if auth && !protected {
        // `generate authentication` refuses an app that has users of its own.
        return Err(crate::Error::AppNotReady(
            if crate::has_model(rrgen, "user", "users") {
                "this app signs users in its own way, and a scaffold is put behind the sessions of \
                 a new app: pass `--no-auth`, and draw the new routes where your own sign-in \
                 protects them"
            } else {
                "this app has no sign-in to put the scaffold behind: run `cargo loco generate \
                 authentication` first, or pass `--no-auth` for one anyone can open"
            }
            .to_string(),
        ));
    }
    let exports = frontend || flavor == Flavor::Inertia;
    let typescript = has_ts_rs(&appinfo.working_dir);
    if exports && !typescript {
        return Err(crate::Error::AppNotReady(
            "the pages of the frontend read types that the `ts-rs` crate writes, and this app \
             does not depend on it: add `ts-rs = { version = \"12\", features = \
             [\"chrono-impl\", \"serde-compat\"] }` to `[dependencies]` in Cargo.toml"
                .to_string(),
        ));
    }
    let missing = if exports {
        crate::frontend::missing(&appinfo.working_dir, flavor != Flavor::Inertia)?
    } else {
        Vec::new()
    };
    let mut gen_result = model::generate(rrgen, name, with_tz, fields, appinfo)?;

    let api_columns = column::columns_from_fields(fields)?;
    let model_module = model::model_module(rrgen, name);
    let mut api_vars = build_api_context(name, &model_module, &api_columns, with_tz, auth, appinfo);

    // The views derive `TS` in an app with ts-rs, but `#[ts(export)]` makes `cargo test`
    // *write* the bindings — into `../frontend/src/bindings/`. In an app with
    // no frontend that conjured a `frontend/` tree out of nothing every time
    // the suite ran, so the attribute has to follow the same condition the
    // frontend templates do.
    api_vars["frontend"] = json!(exports);
    api_vars["typescript"] = json!(typescript);

    let user_module = model::model_module(rrgen, "user");
    api_vars["model_after_users"] = json!(model_module > user_module);
    api_vars["user_module"] = json!(user_module);
    api_vars["open"] = json!(!auth && protected);

    let templates: &[&str] = match flavor {
        Flavor::Api { frontend: false } => &["scaffold/api"],
        Flavor::Api { frontend: true } => &["scaffold/api", "scaffold/frontend"],
        // The view type is the same; the controller renders pages with it.
        Flavor::Inertia => &["scaffold/api/view.t", "scaffold/inertia"],
        Flavor::Html => &["scaffold/api/view.t", "scaffold/html"],
    };
    for template in templates {
        let res = render_template(rrgen, Path::new(template), &api_vars)?;
        gen_result.rrgen.extend(res.rrgen);
        gen_result.local_templates.extend(res.local_templates);
    }
    for file in missing {
        files::write(&file.path, file.content)?;
        gen_result.rrgen.push(crate::GenResult::Generated {
            message: Some(file.message),
        });
    }
    Ok(gen_result)
}

/// Whether the app depends on ts-rs. An app without a readable manifest is
/// taken for one made by `loco new`, which does.
fn has_ts_rs(root: &Path) -> bool {
    files::read_to_string(&root.join("Cargo.toml"))
        .map_or(true, |manifest| manifest.contains("ts-rs"))
}

/// What the HTML form needs to know about a column: how the submitted text is
/// read (`form_attr`), the control's `type` and `step`, the value of an empty
/// form (a Tera literal) and the text the generated test sends.
fn html_form(col: &Column) -> Value {
    let reader = |name: &str| {
        let optional = if col.nullable { "default, " } else { "" };
        format!("#[serde({optional}deserialize_with = \"loco_rs::controller::form::{name}\")]")
    };
    let is_checkbox = frontend_input_kind(col) == "checkbox";
    let form_attr = match &col.kind {
        _ if is_json_text(col) && col.nullable => Some(reader("json_or_none")),
        _ if is_json_text(col) => Some(reader("json")),
        ColumnKind::Scalar(ScalarType::DateTime | ScalarType::DateTimeTz) if col.nullable => {
            Some(reader("datetime_or_none"))
        }
        ColumnKind::Scalar(ScalarType::DateTime | ScalarType::DateTimeTz) => {
            Some(reader("datetime"))
        }
        _ if col.nullable => Some(reader("blank_as_none")),
        // An unchecked box is not in the form at all.
        _ if is_checkbox => Some("#[serde(default)]".to_string()),
        _ => None,
    };
    let (html_type, html_step) = match &col.kind {
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => ("number", Value::Null),
        ColumnKind::Scalar(ScalarType::Date) => ("date", Value::Null),
        ColumnKind::Scalar(ScalarType::Time) => ("time", json!("1")),
        ColumnKind::Scalar(ScalarType::DateTime | ScalarType::DateTimeTz) => {
            ("datetime-local", json!("1"))
        }
        ColumnKind::Scalar(
            ScalarType::Decimal
            | ScalarType::DecimalLen { .. }
            | ScalarType::Money
            | ScalarType::Float
            | ScalarType::Double,
        ) => ("number", json!("any")),
        _ if frontend_input_kind(col) == "number" => ("number", Value::Null),
        _ => ("text", Value::Null),
    };
    let form_default = match &col.kind {
        _ if is_checkbox && !col.nullable => "false",
        ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb) if !col.nullable => "{}",
        _ if is_json_text(col) && !col.nullable => "[]",
        _ => "\"\"",
    };
    json!({
        "form_attr": form_attr,
        "html_type": html_type,
        "html_step": html_step,
        "form_default": form_default,
    })
}

/// A JSON literal the generated request test can send for this column, or
/// `Null` for a key to a row that must exist.
fn sample_json(col: &Column) -> Value {
    let scalar = match &col.kind {
        ColumnKind::Scalar(scalar) => scalar,
        ColumnKind::Array(_) => return json!("[]"),
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } if col.nullable => {
            return json!("null")
        }
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => return Value::Null,
    };
    let lit = match scalar {
        ScalarType::String | ScalarType::Text => "\"sample\"",
        ScalarType::SmallInt
        | ScalarType::Int
        | ScalarType::BigInt
        | ScalarType::SmallUnsigned
        | ScalarType::Unsigned
        | ScalarType::BigUnsigned => "1",
        ScalarType::Float | ScalarType::Double => "1.5",
        ScalarType::Bool => "true",
        ScalarType::Date => "\"2024-02-29\"",
        ScalarType::Time => "\"12:30:00\"",
        ScalarType::DateTime => "\"2024-02-29T12:30:00\"",
        ScalarType::DateTimeTz => "\"2024-02-29T12:30:00Z\"",
        ScalarType::Uuid => "\"5f0c1c1e-4d5b-4a8e-9d3c-2b1a0f9e8d7c\"",
        ScalarType::Json | ScalarType::Jsonb => "{}",
        ScalarType::Blob | ScalarType::VarBinary { .. } | ScalarType::BinaryLen { .. } => "[1, 2]",
        ScalarType::Decimal => "\"1.5\"",
        // The last digit of the scale: PostgreSQL pads a shorter value with
        // zeros and SQLite does not, so only this one reads back the same.
        ScalarType::Money => "\"1.0001\"",
        ScalarType::DecimalLen { scale: 0, .. } => "\"1\"",
        ScalarType::DecimalLen { scale, .. } => {
            return json!(format!("\"0.{:0>width$}\"", 1, width = *scale as usize))
        }
        ScalarType::Enum { .. } => return Value::Null,
    };
    json!(lit)
}

/// The text a form sends for [`sample_json`]: no quotes, and a blank for `null`.
fn form_sample(sample: &Value) -> Value {
    sample.as_str().map_or(Value::Null, |json| match json {
        "null" => json!(""),
        _ => json!(json.trim_matches('"')),
    })
}

/// The `loco_rs::prelude` name this column's view type (or its conversion)
/// needs imported, or `None` when it maps to a primitive/`String`/enum type.
const fn prelude_import_for(col: &Column) -> Option<&'static str> {
    let scalar = match &col.kind {
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => return None,
        ColumnKind::Array(scalar) | ColumnKind::Scalar(scalar) => scalar,
    };
    match scalar {
        ScalarType::Decimal | ScalarType::DecimalLen { .. } | ScalarType::Money => Some("Decimal"),
        ScalarType::DateTimeTz => Some("Timestamp"),
        ScalarType::Date => Some("Date"),
        ScalarType::Time => Some("Time"),
        ScalarType::Uuid => Some("Uuid"),
        _ => None,
    }
}

/// Human-friendly label for a column, used by the frontend List/New/Edit/Show
/// templates, e.g. `published_at` -> `Published at` (only the leading
/// character is capitalized -- matches `examples/reference_spa`'s
/// hand-written labels such as "Created at").
fn humanize_label(field_name: &str) -> String {
    let mut label = field_name.replace('_', " ");
    if let Some(first) = label.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    label
}

/// The HTML form control the frontend New/Edit templates should render for
/// this column. Finer-grained than `column::FormKind`: splits `Date` from
/// `Time`/`DateTime`/`DateTimeTz` (only a bare `Date` column gets
/// `type="date"`, the rest get `type="datetime-local"`), and splits
/// `Decimal`/`DecimalLen`/`Money` -- which round-trip through TS as plain
/// strings, so the reference SPA edits them as text, not `type="number"` --
/// from true numeric types.
const fn frontend_input_kind(col: &Column) -> &'static str {
    match &col.kind {
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => "number",
        ColumnKind::Array(_) => "textarea",
        ColumnKind::Scalar(scalar) => match scalar {
            ScalarType::Enum { .. } => "select",
            ScalarType::Bool => "checkbox",
            ScalarType::Date => "date",
            ScalarType::Time | ScalarType::DateTime | ScalarType::DateTimeTz => "datetime",
            ScalarType::Decimal | ScalarType::DecimalLen { .. } | ScalarType::Money => {
                "text_number"
            }
            ScalarType::Text
            | ScalarType::Json
            | ScalarType::Jsonb
            | ScalarType::Blob
            | ScalarType::VarBinary { .. }
            | ScalarType::BinaryLen { .. } => "textarea",
            ScalarType::SmallInt
            | ScalarType::Int
            | ScalarType::BigInt
            | ScalarType::SmallUnsigned
            | ScalarType::Unsigned
            | ScalarType::BigUnsigned
            | ScalarType::Float
            | ScalarType::Double => "number",
            ScalarType::String | ScalarType::Uuid => "text",
        },
    }
}

/// Whether the column is an object or an array on the wire, which an Inertia
/// form edits as JSON text.
const fn is_json_text(col: &Column) -> bool {
    matches!(
        &col.kind,
        ColumnKind::Array(_)
            | ColumnKind::Scalar(
                ScalarType::Json
                    | ScalarType::Jsonb
                    | ScalarType::Blob
                    | ScalarType::VarBinary { .. }
                    | ScalarType::BinaryLen { .. }
            )
    )
}

/// The `New.tsx` initial-state JS literal for a non-enum column: `bool` gets
/// `false`, any nullable column gets `null`, numeric-input columns get `0`,
/// everything else (`text/textarea/text_number/date/datetime`) gets `""`. Enum
/// columns are handled separately by the caller (first enum value wins,
/// ahead of this nullable/number/string fallback chain).
fn frontend_initial_value(col: &Column, input_kind: &str) -> String {
    if matches!(&col.kind, ColumnKind::Scalar(ScalarType::Bool)) {
        "false".to_string()
    } else if col.nullable {
        "null".to_string()
    } else if input_kind == "number" {
        "0".to_string()
    } else if is_json_text(col) {
        match &col.kind {
            ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb) => "{}".to_string(),
            _ => "[]".to_string(),
        }
    } else {
        "\"\"".to_string()
    }
}

/// Builds the per-column template context for one user column (`fields` in
/// the view/controller/frontend templates), plus the enum definition it
/// carries when it's an enum column.
///
/// The exact
/// derivation rules: field naming, resource-prefixed enum types
/// (`{PascalSingular}{UpperCamel(column)}`, e.g. `PostStatus`), and the
/// `From<Model>`/`Set(...)` expressions per column shape. The `label`/
/// `is_enum`/`enum_type`/`options_const`/`nullable`/`input_kind`/
/// `initial_value` keys are frontend-only additions consumed by the
/// `frontend_*.t` templates (`loco-gen/src/templates/scaffold/frontend/`).
fn build_field(
    col: &Column,
    pascal_singular: &str,
    item: &str,
    model_module: &str,
    auth: bool,
) -> (Value, Option<Value>) {
    // A reference contributes a foreign-key column, not a column named after
    // the field: `user:references` is `user_id`. When the spec names the
    // column explicitly (`user:references:admin_id`), that name is what the
    // migration writes and therefore what the entity has -- so it has to be
    // what the view and `m.<field>`/`params.<field>` expressions use too.
    // Deriving `{target}_id` unconditionally made the scaffold reference a
    // column the entity does not have, and the generated app did not compile.
    let field_name = match &col.kind {
        ColumnKind::Reference { fk_field, .. } => fk_field
            .clone()
            .unwrap_or_else(|| format!("{}_id", col.name)),
        _ => col.name.clone(),
    };
    let label = humanize_label(&field_name);

    if let ColumnKind::Scalar(ScalarType::Enum { values }) = &col.kind {
        let (field, enum_entry) = build_enum_field(
            col,
            values,
            &field_name,
            &label,
            pascal_singular,
            item,
            model_module,
        );
        return (field, Some(enum_entry));
    }

    let input_kind = frontend_input_kind(col);
    let initial_value = frontend_initial_value(col, input_kind);

    // What the model stores differs from what the wire carries for two kinds:
    // a key is an `Id<Target>` in the model and a plain number on the wire,
    // and a json column is wrapped in `orm::Json`.
    let (from_expr, set_expr) = match &col.kind {
        ColumnKind::Reference { .. } if col.nullable => (
            format!("{item}.{field_name}.map(|id| id.into_inner())"),
            format!("params.{field_name}.map(Id::new)"),
        ),
        ColumnKind::Reference { .. } | ColumnKind::Morph { .. } => (
            format!("{item}.{field_name}.into_inner()"),
            format!("Id::new(params.{field_name})"),
        ),
        ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb) if col.nullable => (
            format!("{item}.{field_name}.as_ref().map(|json| json.0.clone())"),
            format!("params.{field_name}.map(orm::Json)"),
        ),
        ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb) => (
            format!("{item}.{field_name}.0.clone()"),
            format!("orm::Json(params.{field_name})"),
        ),
        _ if is_copy(col) => (
            format!("{item}.{field_name}"),
            format!("params.{field_name}"),
        ),
        _ => (
            format!("{item}.{field_name}.clone()"),
            format!("params.{field_name}"),
        ),
    };
    let rust_type = match &col.kind {
        ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb) => {
            if col.nullable {
                "Option<serde_json::Value>".to_string()
            } else {
                "serde_json::Value".to_string()
            }
        }
        _ => col.orm_rust_type(),
    };

    // A key to the auth model is the caller's, never the client's: the controller sets it from
    // the signed-in user, and the controller's params do not carry it.
    let owner = auth
        && matches!(&col.kind, ColumnKind::Reference { target, .. }
            if matches!(target.as_str(), "user" | "users"));
    let set_expr = match (owner, col.nullable) {
        (true, true) => "Some(user.id)".to_string(),
        (true, false) => "user.id".to_string(),
        (false, _) => set_expr,
    };
    let mut field = json!({
        "field_name": field_name,
        "rust_type": rust_type,
        "ts_override": col.ts_type(),
        "from_expr": from_expr,
        "set_expr": set_expr,
        "label": label,
        "nullable": col.nullable,
        "owner": owner,
        "sample": sample_json(col),
        "is_enum": false,
        "is_json": matches!(
            &col.kind,
            ColumnKind::Scalar(ScalarType::Json | ScalarType::Jsonb)
        ),
        "enum_type": Value::Null,
        "options_const": Value::Null,
        "input_kind": input_kind,
        "initial_value": initial_value,
        "json_text": is_json_text(col),
        "form_sample": form_sample(&sample_json(col)),
    });
    extend(&mut field, html_form(col));
    (field, None)
}

/// Adds the keys of one JSON object to another.
fn extend(field: &mut Value, more: Value) {
    if let (Some(field), Value::Object(more)) = (field.as_object_mut(), more) {
        field.extend(more);
    }
}

/// Whether the column's Rust type is `Copy`, so the view reads it from a
/// borrowed model without a `clone`.
const fn is_copy(col: &Column) -> bool {
    !is_json_text(col)
        && !matches!(
            &col.kind,
            ColumnKind::Scalar(ScalarType::String | ScalarType::Text)
        )
}

/// The name of one record in the generated code: `post`, or `item` where that
/// is a keyword or a name the handlers already use.
fn item_name(snake_singular: &str) -> &str {
    let taken = [
        "user",
        "params",
        "session",
        "inertia",
        "input",
        "path",
        "page",
        "pagination",
        "location",
        "id",
        "to",
        "v",
        "created",
        "updated",
        "errors",
        "err",
        "index",
        "show",
        "new",
        "create",
        "edit",
        "update",
        "destroy",
        "format",
        "orm",
    ];
    if taken.contains(&snake_singular) || crate::names::is_keyword(snake_singular) {
        "item"
    } else {
        snake_singular
    }
}

/// The field and the enum entry of an enum column, for [`build_field`].
fn build_enum_field(
    col: &Column,
    values: &[String],
    field_name: &str,
    label: &str,
    pascal_singular: &str,
    item: &str,
    model_module: &str,
) -> (Value, Value) {
    let enum_base = col.name.to_singular().to_upper_camel_case();
    let enum_type = format!("{pascal_singular}{enum_base}");
    let options_const = format!("{}_OPTIONS", col.name.to_uppercase());

    let variants: Vec<Value> = values
        .iter()
        .map(|v| json!({ "variant": v.to_upper_camel_case(), "value": v, "label": humanize_label(v) }))
        .collect();

    let rust_type = if col.nullable {
        format!("Option<{enum_type}>")
    } else {
        enum_type.clone()
    };
    // The model's enum (`#[db_enum]`) and the view's are two types with the
    // same variants; `From` impls in the view file convert between them.
    let from_expr = if col.nullable {
        format!("{item}.{field_name}.map({enum_type}::from)")
    } else {
        format!("{enum_type}::from({item}.{field_name})")
    };
    // Spelled out: a bare `.into()` leaves the setter's argument type ambiguous (E0283).
    let model_enum = format!("{model_module}::{enum_type}");
    let set_expr = if col.nullable {
        format!("params.{field_name}.map({model_enum}::from)")
    } else {
        format!("{model_enum}::from(params.{field_name})")
    };

    let mut field = json!({
        "field_name": field_name,
        "rust_type": rust_type,
        "ts_override": Value::Null,
        "from_expr": from_expr,
        "set_expr": set_expr,
        "label": label,
        "nullable": col.nullable,
        "owner": false,
        "sample": format!("\"{}\"", values[0]),
        "is_enum": true,
        "enum_type": enum_type,
        "options_const": options_const,
        "input_kind": "select",
        "initial_value": format!("\"{}\"", values[0]),
        "form_sample": values[0],
        "variants": variants,
    });
    extend(&mut field, html_form(col));
    let enum_entry = json!({
        "enum_type": enum_type,
        "variants": variants,
        "options_const": options_const,
    });
    (field, enum_entry)
}

/// Builds the full Tera context for the API scaffold's `view.t`/`controller.t`
/// templates: resource name forms, per-column field data, enum
/// definitions, and the `loco_rs::prelude` import line.
#[allow(clippy::too_many_lines)]
fn build_api_context(
    name: &str,
    model_module: &str,
    columns: &[Column],
    with_tz: bool,
    auth: bool,
    appinfo: &AppInfo,
) -> Value {
    let singular_raw = name.to_singular();
    let plural_raw = name.to_plural();
    let pascal_singular = singular_raw.to_upper_camel_case();
    let snake_plural = plural_raw.to_snake_case();
    let snake_singular = singular_raw.to_snake_case();
    // Frontend-only resource-name forms: `pascal_plural` for
    // `ListPostsParams`/`useListPosts`/the `List.tsx` `<h1>`, `camel_singular`
    // for the `postKeys` query-key object and the `List.tsx` row-lambda
    // binding.
    let pascal_plural = plural_raw.to_upper_camel_case();
    let camel_singular = singular_raw.to_lower_camel_case();

    let item = item_name(&snake_singular);

    let mut fields = Vec::new();
    let mut enums = Vec::new();
    let mut prelude_imports: BTreeSet<&'static str> = BTreeSet::new();

    for col in columns {
        if let Some(import) = prelude_import_for(col) {
            prelude_imports.insert(import);
        }
        let (field, enum_entry) = build_field(col, &pascal_singular, item, model_module, auth);
        fields.push(field);
        if let Some(enum_entry) = enum_entry {
            enums.push(enum_entry);
        }
    }

    if with_tz {
        prelude_imports.insert("Timestamp");
    }
    let prelude_use = if prelude_imports.is_empty() {
        Value::Null
    } else {
        let names = prelude_imports.into_iter().collect::<Vec<_>>();
        if let [one] = names.as_slice() {
            Value::String(format!("use loco_rs::prelude::{one};"))
        } else {
            Value::String(format!("use loco_rs::prelude::{{{}}};", names.join(", ")))
        }
    };

    // `Show.tsx`'s `<h1>` picks the first bare (non-`text`, non-nullable-vs-
    // nullable-agnostic) `string` column as the "title" -- e.g. `title` in
    // the reference `post` resource -- and the `<dl>` below it renders every
    // *other* field. Falls back to the first column at all when no bare
    // `string` column exists, so the template always has something to head
    // the page with.
    let title_field_name = columns
        .iter()
        .find(|c| matches!(c.kind, ColumnKind::Scalar(ScalarType::String)))
        .or_else(|| columns.first())
        .map(|c| match &c.kind {
            ColumnKind::Reference { fk_field, .. } => {
                fk_field.clone().unwrap_or_else(|| format!("{}_id", c.name))
            }
            _ => c.name.clone(),
        });

    // Route-injection payloads for `frontend/src/routes.tsx` (see
    // `frontend_list.t`'s `injections`): built here, rather than looped in
    // the template, because YAML block-scalar indentation inside a Tera
    // frontmatter is fragile -- a single quoted flow scalar with `\n`
    // (literal backslash-n, decoded to a real newline by `serde_yaml`) per
    // line sidesteps that entirely. `frontend/src/routes.tsx` must carry the
    // `// scaffold:imports` / `// scaffold:routes` anchor comments (a 2c
    // dependency on the once-per-app base `routes.tsx`).
    //
    // Every resource's pages are named `List`/`New`/`Show`/`Edit`, so the
    // imports MUST be aliased per resource (`List as PostsList`). Importing
    // them bare meant the second `generate scaffold` in an app injected a
    // duplicate binding for all four names into one module -- a TypeScript
    // `Duplicate identifier` error, with the route elements silently bound to
    // whichever import won. Scaffolding one resource worked; scaffolding two
    // broke the SPA build.
    let frontend_imports_injection = ["Edit", "List", "New", "Show"]
        .iter()
        .map(|component| {
            format!(
                "import {{ {component} as {pascal_plural}{component} }} from \
                 './pages/{snake_plural}/{component}'"
            )
        })
        .collect::<Vec<_>>()
        .join("\\n");
    let frontend_routes_injection = [
        (String::new(), "List"),
        ("/new".to_string(), "New"),
        ("/:id".to_string(), "Show"),
        ("/:id/edit".to_string(), "Edit"),
    ]
    .iter()
    .map(|(suffix, component)| {
        format!(
            "          {{ path: '{snake_plural}{suffix}', element: <{pascal_plural}{component} \
             /> }},"
        )
    })
    .collect::<Vec<_>>()
    .join("\\n");
    // Without this the generated app is a dead end: every route exists and
    // nothing on the home page reaches it, so a freshly scaffolded resource is
    // only findable by typing its URL.
    //
    // The quotes are backslash-escaped for the same reason the joins above use
    // a literal `\\n`: this string is interpolated into the template's YAML
    // frontmatter, which Tera renders *before* the YAML is parsed. A bare `"`
    // would close the `content:` scalar and the whole template would fail to
    // parse.
    let frontend_nav_injection =
        format!("          <li><Link to=\\\"/{snake_plural}\\\">{pascal_plural}</Link></li>");

    let inertia_nav_injection =
        format!("          <li><Link href=\\\"/{snake_plural}\\\">{pascal_plural}</Link></li>");

    let owners: Vec<(&str, &str)> = fields
        .iter()
        .filter(|f| f["owner"] == true)
        .filter_map(|f| Some((f["field_name"].as_str()?, f["set_expr"].as_str()?)))
        .collect();
    let owned_by = owners
        .iter()
        .map(|(field, id)| format!("self.{field} == {id}"))
        .collect::<Vec<_>>()
        .join(" && ");
    let list_query = if owners.is_empty() {
        format!("{pascal_singular}::query()")
    } else {
        let filters = owners
            .iter()
            .map(|(field, _)| format!("filter({pascal_singular}::{field}.eq(user.id))"))
            .collect::<Vec<_>>()
            .join(".");
        format!("{pascal_singular}::{filters}")
    };
    let human_singular = snake_singular.replace('_', " ");
    let human_plural = snake_plural.replace('_', " ");
    // The generated request test creates a row only when every field the client
    // sends has a value it can invent; a key to another table has none.
    let crud_test = fields
        .iter()
        .all(|f| f["owner"] == true || !f["sample"].is_null());
    json!({
        "has_owner": !owners.is_empty(),
        "owned_by": owned_by,
        "list_query": list_query,
        "item": item,
        "human_singular_title": humanize_label(&human_singular),
        "human_plural_title": humanize_label(&human_plural),
        "human_singular": human_singular,
        "human_plural": human_plural,
        "has_json": fields.iter().any(|f| f["is_json"] == true),
        "crud_test": crud_test,
        "pascal_singular": pascal_singular,
        "pascal_plural": pascal_plural,
        "camel_singular": camel_singular,
        "snake_plural": snake_plural,
        "snake_singular": snake_singular,
        // `_form.html` is the form, also for a model called `Form`.
        "record_partial": if snake_singular == "form" { "form_record" } else { &snake_singular },
        "model_module": model_module,
        "pkg_name": appinfo.app_name,
        "with_tz": with_tz,
        // Only the owner is set: there is nothing to read from what the client sends.
        "params": if fields.iter().all(|f| f["owner"] == true) { "_params" } else { "params" },
        "auth": auth,
        "prelude_use": prelude_use,
        "fields": fields,
        "enums": enums,
        "title_field_name": title_field_name,
        "frontend_imports_injection": frontend_imports_injection,
        "frontend_routes_injection": frontend_routes_injection,
        "frontend_nav_injection": frontend_nav_injection,
        "inertia_nav_injection": inertia_nav_injection,
    })
}
