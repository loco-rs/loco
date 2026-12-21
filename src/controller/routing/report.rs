//! The routes as `cargo loco routes` prints them: Rails' columns (Prefix,
//! Verb, URI Pattern, Controller#Action), a block per route with
//! `--expanded`, or JSON for tooling.

use std::fmt::Write as _;

use serde::Serialize;

use super::{Constraint, Route, RouteTable};

/// One printed route.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RouteRow {
    /// The route name (`api_post`); empty when the route has none.
    pub prefix: String,
    /// The verbs, `GET|HEAD`, or `ANY`.
    pub verb: String,
    /// The path pattern, `/api/posts/{id}`.
    pub uri: String,
    /// `controller#action`; empty for a redirect, a mount or a closure.
    pub action: String,
    /// Where it was drawn: `src/app.rs:14`; empty when unknown.
    pub source: String,
    /// The middleware around it, outermost first.
    pub layers: Vec<String>,
    /// The constraints, `id: /\d+/`.
    pub constraints: Vec<String>,
    /// Other than a handler: `redirect to /x`, `mount`.
    pub kind: String,
}

impl RouteRow {
    /// The row of one drawn route.
    #[must_use]
    pub fn of(route: &Route) -> Self {
        let verbs = route.verbs();
        let verb = if verbs.is_any() {
            "ANY".to_string()
        } else {
            verbs
                .methods()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("|")
        };
        let kind = match route.endpoint() {
            super::Endpoint::Handler(_) => String::new(),
            super::Endpoint::Redirect(to) => format!("redirect {} to {}", to.status(), to.to()),
            super::Endpoint::Mount(_) => "mount".to_string(),
        };
        let source = route.source();
        Self {
            prefix: route.route_name().unwrap_or_default().to_string(),
            verb,
            uri: route.path().as_str().to_string(),
            action: route.to_action(),
            source: format!("{}:{}", source.file(), source.line()),
            layers: route
                .layers()
                .iter()
                .map(|l| l.name().to_string())
                .collect(),
            constraints: route.constraints().iter().map(describe).collect(),
            kind,
        }
    }
}

impl RouteRow {
    /// The row of a route as the route table of the running app records it
    /// (no name, source or middleware).
    #[must_use]
    pub fn of_entry(entry: &crate::controller::RouteEntry) -> Self {
        let (controller, action) = entry
            .handler
            .map(super::route::controller_action)
            .unwrap_or_default();
        Self {
            verb: entry.method.as_str().to_string(),
            uri: entry.uri.clone(),
            action: if controller.is_empty() && action.is_empty() {
                String::new()
            } else {
                format!("{controller}#{action}")
            },
            ..Self::default()
        }
    }
}

fn describe(constraint: &Constraint) -> String {
    format!("{constraint:?}")
}

/// What to print: Rails' `-c` and `-g`.
#[derive(Debug, Clone, Default)]
pub struct RouteFilter {
    /// Only routes whose controller contains this (`-c posts`).
    pub controller: Option<String>,
    /// Only routes with this in the prefix, verb, URI or action (`-g
    /// comments`), case-insensitive.
    pub grep: Option<String>,
}

impl RouteFilter {
    fn keeps(&self, row: &RouteRow) -> bool {
        let controller = row.action.split('#').next().unwrap_or_default();
        if let Some(wanted) = &self.controller {
            if !controller.contains(wanted.as_str()) {
                return false;
            }
        }
        if let Some(needle) = &self.grep {
            let needle = needle.to_lowercase();
            let hay = format!("{} {} {} {}", row.prefix, row.verb, row.uri, row.action);
            if !hay.to_lowercase().contains(&needle) {
                return false;
            }
        }
        true
    }
}

/// The rows to print.
#[derive(Debug, Clone, Default)]
pub struct RouteReport {
    rows: Vec<RouteRow>,
    unlisted: Vec<String>,
}

impl RouteReport {
    /// A report of rows in drawing order.
    #[must_use]
    pub fn new(rows: Vec<RouteRow>) -> Self {
        Self {
            rows,
            unlisted: Vec::new(),
        }
    }

    /// The report of a route table.
    #[must_use]
    pub fn of(table: &RouteTable) -> Self {
        Self::new(table.routes().iter().map(RouteRow::of).collect())
    }

    /// Notes routes the table cannot see, those an app adds to the raw
    /// router in `after_routes`: they are named under the table, so nobody
    /// looks for them in it.
    #[must_use]
    pub fn with_unlisted(mut self, notes: impl IntoIterator<Item = String>) -> Self {
        self.unlisted.extend(notes);
        self
    }

    /// Keeps the rows `filter` lets through.
    #[must_use]
    pub fn filtered(mut self, filter: &RouteFilter) -> Self {
        self.rows.retain(|row| filter.keeps(row));
        self
    }

    /// The rows.
    #[must_use]
    pub fn rows(&self) -> &[RouteRow] {
        &self.rows
    }

    /// Rails' table. A prefix that repeats the row above is left blank, as
    /// Rails does.
    #[must_use]
    pub fn table(&self) -> String {
        if self.rows.is_empty() {
            return self.footer("No routes found.\n");
        }
        let mut prefixes = Vec::with_capacity(self.rows.len());
        let mut last = "";
        for row in &self.rows {
            let shown = if row.prefix == last {
                ""
            } else {
                row.prefix.as_str()
            };
            prefixes.push(shown);
            if !row.prefix.is_empty() {
                last = &row.prefix;
            }
        }
        let targets: Vec<String> = self.rows.iter().map(RouteRow::target).collect();
        let width =
            |head: &str, cells: &mut dyn Iterator<Item = usize>| cells.fold(head.len(), usize::max);
        let w_prefix = width("Prefix", &mut prefixes.iter().map(|p| p.len()));
        let w_verb = width("Verb", &mut self.rows.iter().map(|r| r.verb.len()));
        let w_uri = width("URI Pattern", &mut self.rows.iter().map(|r| r.uri.len()));
        let mut out = String::new();
        let _ = writeln!(
            out,
            "{:>w_prefix$} {:<w_verb$} {:<w_uri$} Controller#Action",
            "Prefix", "Verb", "URI Pattern"
        );
        for ((row, prefix), target) in self.rows.iter().zip(&prefixes).zip(&targets) {
            let _ = writeln!(
                out,
                "{prefix:>w_prefix$} {:<w_verb$} {:<w_uri$} {target}",
                row.verb, row.uri
            );
        }
        self.footer(&out)
    }

    /// Rails' `--expanded`: a block per route, with where it was drawn, its
    /// middleware and its constraints.
    #[must_use]
    pub fn expanded(&self) -> String {
        let mut out = String::new();
        for (i, row) in self.rows.iter().enumerate() {
            let _ = writeln!(out, "--[ Route {} ]--", i + 1);
            let field = |out: &mut String, name: &str, value: &str| {
                let _ = writeln!(out, "{name:<18} | {value}");
            };
            field(&mut out, "Prefix", &row.prefix);
            field(&mut out, "Verb", &row.verb);
            field(&mut out, "URI", &row.uri);
            field(&mut out, "Controller#Action", &row.target());
            if !row.source.is_empty() {
                field(&mut out, "Source Location", &row.source);
            }
            if !row.layers.is_empty() {
                field(&mut out, "Middleware", &row.layers.join(", "));
            }
            if !row.constraints.is_empty() {
                field(&mut out, "Constraints", &row.constraints.join(", "));
            }
            out.push('\n');
        }
        if self.rows.is_empty() {
            out.push_str("No routes found.\n");
        }
        self.footer(&out)
    }

    /// The routes as JSON, for tooling.
    ///
    /// # Panics
    ///
    /// Never: the rows are plain strings.
    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(&serde_json::json!({
            "routes": self.rows,
            "unlisted": self.unlisted,
        }))
        .expect("route rows are plain strings")
    }

    fn footer(&self, body: &str) -> String {
        let mut out = body.to_string();
        if !self.unlisted.is_empty() {
            out.push_str("\nNot listed (added in `after_routes`):\n");
            for note in &self.unlisted {
                let _ = writeln!(out, "  {note}");
            }
        }
        out
    }
}

impl RouteRow {
    /// `controller#action`, or what else the route is.
    fn target(&self) -> String {
        if self.action.is_empty() {
            self.kind.clone()
        } else {
            self.action.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::routing::RouteSet;

    mod controllers {
        pub mod posts {
            pub async fn index() -> &'static str {
                ""
            }
            pub async fn show() -> &'static str {
                ""
            }
        }
        pub mod comments {
            pub async fn index() -> &'static str {
                ""
            }
        }
    }
    use controllers::{comments, posts};

    fn report() -> RouteReport {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes.post("/posts", posts::index);
        routes.get("/posts/{id}", posts::show).name("post");
        routes
            .get("/posts/{id}/comments", comments::index)
            .name("post_comments");
        routes.redirect("/old", "/posts", 301);
        RouteReport::of(&RouteTable::from_routes(&routes))
    }

    #[test]
    fn prints_rails_columns_and_blanks_a_repeated_prefix() {
        let table = report().table();
        let lines: Vec<&str> = table.lines().collect();
        assert!(lines[0].contains("Prefix") && lines[0].ends_with("Controller#Action"));
        assert!(lines[1].trim_start().starts_with("posts GET"), "{table}");
        assert!(
            lines[2].starts_with(' ') && lines[2].contains("POST"),
            "{table}"
        );
        assert!(table.contains("/posts/{id}/comments"));
        assert!(table.contains("comments#index"));
        assert!(table.contains("redirect 301 to /posts"), "{table}");
    }

    #[test]
    fn filters_by_controller_and_grep() {
        let by_controller = report().filtered(&RouteFilter {
            controller: Some("comments".into()),
            grep: None,
        });
        assert_eq!(by_controller.rows().len(), 1);
        let grepped = report().filtered(&RouteFilter {
            controller: None,
            grep: Some("#show".into()),
        });
        assert_eq!(grepped.rows().len(), 1);
        assert!(report()
            .filtered(&RouteFilter {
                controller: None,
                grep: Some("nothing".into())
            })
            .table()
            .starts_with("No routes found."));
    }

    #[test]
    fn expanded_names_the_source_and_json_lists_every_route() {
        let expanded = report().expanded();
        assert!(expanded.starts_with("--[ Route 1 ]--"));
        assert!(expanded.contains("Source Location"), "{expanded}");
        assert!(expanded.contains("report.rs"), "{expanded}");
        let json: serde_json::Value = serde_json::from_str(&report().json()).unwrap();
        assert_eq!(json["routes"].as_array().unwrap().len(), 5);
        assert_eq!(json["routes"][2]["action"], "posts#show");
    }

    #[test]
    fn notes_the_routes_it_cannot_list() {
        let table = report().with_unlisted(["GET /metrics".to_string()]).table();
        assert!(table.contains("Not listed (added in `after_routes`):"));
        assert!(table.contains("GET /metrics"));
    }
}
