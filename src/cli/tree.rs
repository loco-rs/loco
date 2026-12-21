//! Terminal output for `cargo loco routes` and the generator's
//! "files created" summary. Pure formatting: no dispatch, no app state.

use std::{collections::BTreeMap, fmt::Write, path::PathBuf};

use crate::cli::output::say;
use colored::Colorize;

use crate::{
    app::{AppContext, Hooks},
    boot::list_route_entries,
    controller::{
        route_table,
        routing::{RouteFilter, RouteReport, RouteRow},
        RouteEntry,
    },
};

/// How `cargo loco routes` prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum RoutesFormat {
    /// Rails' columns.
    Table,
    /// One JSON document, for tooling.
    Json,
}

pub fn show_list_endpoints<H: Hooks>(
    ctx: &AppContext,
    filter: &RouteFilter,
    expanded: bool,
    format: RoutesFormat,
) -> serde_json::Value {
    let mut entries = list_route_entries::<H>(ctx);
    entries.sort_by(|a, b| a.uri.cmp(&b.uri));
    let report =
        RouteReport::new(entries.iter().map(RouteRow::of_entry).collect()).filtered(filter);
    match (format, expanded) {
        (RoutesFormat::Json, _) => say!("{}", report.json()),
        (RoutesFormat::Table, true) => say!("{}", report.expanded().trim_end_matches('\n')),
        (RoutesFormat::Table, false) => say!("{}", report.table().trim_end_matches('\n')),
    }
    if format == RoutesFormat::Table {
        show_route_check(&entries);
    }
    serde_json::from_str(&report.json()).unwrap_or_default()
}

/// What the boot-time route check has to say, under the table.
fn show_route_check(entries: &[RouteEntry]) {
    let report = route_table::check(entries);
    if !report.errors.is_empty() {
        say!();
        say!("{}", report.error_message().red());
    }
    if !report.warnings.is_empty() {
        say!();
        say!("{}", report.warning_message().yellow());
    }
    for note in &report.notes {
        say!("note: {note}");
    }
}

#[must_use]
pub fn format_templates_as_tree(paths: Vec<PathBuf>) -> String {
    let mut categories: BTreeMap<String, BTreeMap<String, Vec<PathBuf>>> = BTreeMap::new();

    for path in paths {
        if let Some(parent) = path.parent() {
            let parent_str = parent.to_string_lossy().to_string();
            let mut components = parent_str.split('/');
            if let Some(top_level) = components.next() {
                let top_key = top_level.to_string();
                let sub_key = components.next().unwrap_or("").to_string();

                categories
                    .entry(top_key)
                    .or_default()
                    .entry(sub_key)
                    .or_default()
                    .push(path);
            }
        }
    }

    let mut output = "Available templates and directories to copy:".to_string();
    let _ = writeln!(output);
    let _ = writeln!(output);

    for (top_level, sub_categories) in &categories {
        let _ = writeln!(output, "{}", top_level.clone().yellow());

        for (sub_category, paths) in sub_categories {
            if !sub_category.is_empty() {
                let _ = writeln!(output, "{}", format!(" └── {sub_category}").yellow());
            }

            for path in paths {
                let _ = writeln!(
                    output,
                    "   └── {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
            }
        }
    }

    let _ = writeln!(output);
    let _ = writeln!(output);
    let _ = writeln!(output, "{}", "Usage Examples:".bold().green());
    let _ = writeln!(output);
    let _ = writeln!(output, "{}", "Override a Specific File:".bold());

    let _ = writeln!(
        output,
        " * cargo loco generate override {}",
        "scaffold/api/controller.t".yellow()
    );
    let _ = writeln!(
        output,
        " * cargo loco generate override {}",
        "migration/add_columns.t".yellow()
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "{}", "Override All Files in a Folder:".bold());
    let _ = writeln!(
        output,
        " * cargo loco generate override {}",
        "scaffold/api".yellow()
    );

    let _ = writeln!(
        output,
        " * cargo loco generate override {}",
        "task".yellow()
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "{}", "Override All templates:".bold());
    let _ = writeln!(output, " * cargo loco generate override {}", ".".yellow());

    output
}
