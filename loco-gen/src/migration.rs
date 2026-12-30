use std::path::Path;

use crate::rrgen::GenResult;
use crate::RRgen;
use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use serde_json::{json, Value};

use crate::{
    infer,
    model::{get_columns_and_references, morph_vars},
    names, render_template, AppInfo, GenerateResults, Result,
};

pub fn generate(
    rrgen: &RRgen,
    name: &str,
    with_tz: bool,
    fields: &[(String, String)],
    appinfo: &AppInfo,
) -> Result<GenerateResults> {
    let pkg_name: &str = &appinfo.app_name;
    let ts = next_timestamp(&appinfo.working_dir);

    let (kind, fields) = infer::join_table_from_fields(name, fields)
        .unwrap_or_else(|| (infer::guess_migration_type(name), fields));
    let has_table = |own: &str, references: &[serde_json::Value]| {
        names::check_reference_tables(rrgen, &appinfo.working_dir, own, references)
    };
    let warning = match &kind {
        infer::MigrationType::AddColumns { table }
        | infer::MigrationType::RemoveColumns { table }
        | infer::MigrationType::AddReference { table }
        | infer::MigrationType::RenameColumn { table, .. } => {
            names::missing_table(rrgen, &appinfo.working_dir, table)
        }
        _ => None,
    };
    let mut required = Vec::new();
    let mut results = match kind {
        // NOTE: re-uses the 'new model' migration template!
        infer::MigrationType::CreateTable { table } => {
            names::check_new_table(&appinfo.working_dir, &table)?;
            let (columns, references) = get_columns_and_references(fields)?;
            has_table(&table, &references)?;
            let vars = json!({"name": table, "ts": ts, "with_tz": with_tz,"pkg_name": pkg_name, "is_link": false, "columns": columns, "references": references, "morphs": morph_vars(fields)?});
            render_template(rrgen, Path::new("model/migration.t"), &vars)
        }
        infer::MigrationType::AddColumns { table } => {
            let (columns, references) = get_columns_and_references(fields)?;
            has_table(&table, &references)?;
            let morphs = morph_vars(fields)?;
            required = without_a_value(&columns, &references, &morphs);
            let vars = json!({"name": name, "table": table, "ts": ts, "pkg_name": pkg_name, "is_link": false, "columns": columns, "references": references, "morphs": morphs});
            render_template(rrgen, Path::new("migration/add_columns.t"), &vars)
        }
        infer::MigrationType::RemoveColumns { table } => {
            let (columns, references) = get_columns_and_references(fields)?;
            let vars = json!({"name": name, "table": table, "ts": ts, "pkg_name": pkg_name, "columns": columns, "references": references});
            render_template(rrgen, Path::new("migration/remove_columns.t"), &vars)
        }
        infer::MigrationType::AddReference { table } => {
            let (columns, references) = get_columns_and_references(fields)?;
            has_table(&table, &references)?;
            required = without_a_value(&columns, &references, &[]);
            let vars = json!({"name": name, "table": table, "ts": ts, "pkg_name": pkg_name, "columns": columns, "references": references});
            render_template(rrgen, Path::new("migration/add_references.t"), &vars)
        }
        infer::MigrationType::RenameColumn { table, from, to } => {
            let vars = json!({"name": name, "table": table, "ts": ts, "pkg_name": pkg_name, "from": from, "to": to});
            render_template(rrgen, Path::new("migration/rename_column.t"), &vars)
        }
        infer::MigrationType::CreateJoinTable { table_a, table_b } => {
            let table = format!("{table_a}_{table_b}");
            let (columns, extra_references) = get_columns_and_references(fields)?;
            has_table(&table, &extra_references)?;
            names::check_new_join_table(
                &appinfo.working_dir,
                &crate::inflect::table_name(&table_a),
                &crate::inflect::table_name(&table_b),
            )?;

            // The join table's own keys (`<a>_id`, `<b>_id`) come from
            // `create_join_table`; only extra references are written out.
            let vars = json!({"name": name, "table": table, "table_a": table_a, "table_b": table_b, "ts": ts, "with_tz": with_tz, "pkg_name": pkg_name, "columns": columns, "references": extra_references});
            render_template(rrgen, Path::new("migration/join_table.t"), &vars)
        }
        infer::MigrationType::Empty => {
            if let Some((field, _)) = fields.first() {
                return Err(crate::Error::InvalidName(format!(
                    "the name `{name}` does not say what to do with `{field}`. Names Loco \
                     understands: CreateMovies, AddNameToUsers, RemoveNameFromUsers, \
                     AddUserRefToPosts, RenameTitleToNameOnMovies, \
                     CreateJoinTableUsersAndGroups. Without fields, `{name}` is an empty \
                     migration to write by hand"
                )));
            }
            let vars = json!({"name": name, "ts": ts, "pkg_name": pkg_name});
            render_template(rrgen, Path::new("migration/empty.t"), &vars)
        }
    }?;
    let required = (!required.is_empty()).then(|| {
        format!(
            "NOT NULL without a default: {}. The migration fails on a table that has rows, and \
             whatever creates a record has to set a value from now on: fixtures, seeds and tests \
             too. For a column that may be empty, leave the `!` out (`references?` for a \
             reference); for one with a default, add `.default(..)` in the migration.",
            required.join(", ")
        )
    });
    results.rrgen.extend(
        warning
            .into_iter()
            .chain(required)
            .map(|warning| GenResult::Generated {
                message: Some(warning),
            }),
    );
    Ok(results)
}

/// The new columns that a row without a value for them cannot have.
fn without_a_value(columns: &[Value], references: &[Value], morphs: &[Value]) -> Vec<String> {
    let quoted = |value: &Value| value.as_str().map(|name| format!("`{name}`"));
    let columns = columns.iter().filter(|column| {
        column["mods"]
            .as_str()
            .is_some_and(|mods| !mods.contains(".null()") && !mods.contains(".default("))
    });
    let references = references
        .iter()
        .filter(|reference| reference["nullable"] != json!(true));
    columns
        .filter_map(|column| quoted(&column["name"]))
        .chain(references.filter_map(|reference| quoted(&reference["fk"])))
        .chain(morphs.iter().filter_map(|morph| quoted(&morph["name"])))
        .collect()
}

/// The timestamp for a new migration: now, but strictly after every migration
/// already in `src/migrations/`. Generating several migrations within one
/// second would otherwise give them the same version, which loco-orm rejects.
pub fn next_timestamp(root: &Path) -> DateTime<Utc> {
    let now = Utc::now();
    let now = now - TimeDelta::nanoseconds(i64::from(now.timestamp_subsec_nanos()));
    let latest = crate::files::names_in(&root.join("src/migrations"))
        .into_iter()
        .filter_map(|name| {
            let stamp = name.strip_prefix('m')?.get(..15)?.to_string();
            NaiveDateTime::parse_from_str(&stamp, "%Y%m%d_%H%M%S").ok()
        })
        .max()
        .map(|n| n.and_utc());
    match latest {
        Some(l) if l >= now => l + TimeDelta::seconds(1),
        _ => now,
    }
}
