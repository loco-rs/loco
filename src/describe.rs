//! The app's models as `Hooks::models` lists them, and the app as `cargo loco
//! describe` prints it: models with their columns, associations and scopes,
//! routes, jobs and tasks.
//!
//! The JSON is for tools and agents: it is read from the compiled app, so it
//! cannot disagree with the code.

use std::fmt::Write as _;

use serde::Serialize;

use crate::{
    app::{
        object::{hooks_of, AnyApp},
        Hooks,
    },
    controller::routing::{Endpoint, RouteTable},
};

/// The app's models, as `Hooks::models` lists them.
///
/// ```rust,ignore (needs an app)
/// fn models(models: &mut Models) {
///     models.register::<Post>().register::<Comment>();
/// }
/// ```
#[derive(Default)]
pub struct Models {
    #[cfg(loco_db)]
    entries: Vec<ModelInfo>,
    #[cfg(loco_db)]
    schema: Vec<ModelTable>,
    #[cfg(all(feature = "console", loco_db))]
    console: Vec<fn(&mut loco_orm::console::rhai::Engine)>,
    #[cfg(loco_db)]
    key_checks: Vec<ModelTable>,
}

/// What the checks and `describe` read of a model.
#[cfg(loco_db)]
#[derive(Clone, Copy, Debug)]
struct ModelTable {
    path: &'static str,
    name: &'static str,
    table: &'static str,
    columns: &'static [loco_orm::model::ColumnInfo],
    created_at: &'static [&'static str],
    updated_at: &'static [&'static str],
    in_root: bool,
    writable: bool,
    relations: fn() -> Vec<loco_orm::load::RelationInfo>,
    scopes: fn() -> &'static [&'static str],
}

impl Models {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the model `M`. Registering the same model twice is a no-op.
    #[cfg(all(feature = "console", loco_db))]
    #[allow(
        clippy::inline_always,
        reason = "what only passes a model on belongs in the model's own unit"
    )]
    #[inline(always)]
    pub fn register<M>(&mut self) -> &mut Self
    where
        M: loco_orm::Model + loco_orm::console::ConsoleRegister,
    {
        if self.add::<M>() {
            self.console.push(M::register);
        }
        self
    }

    /// Adds the model `M`. Registering the same model twice is a no-op.
    #[cfg(all(not(feature = "console"), loco_db))]
    pub fn register<M: loco_orm::Model>(&mut self) -> &mut Self {
        self.add::<M>();
        self
    }

    #[cfg(loco_db)]
    #[allow(
        clippy::inline_always,
        reason = "what only passes a model on belongs in the model's own unit"
    )]
    #[inline(always)]
    fn add<M: loco_orm::Model>(&mut self) -> bool {
        self.add_model(&ModelTable {
            path: std::any::type_name::<M>(),
            name: M::NAME,
            table: M::TABLE,
            columns: M::COLUMNS,
            created_at: M::CREATED_AT,
            updated_at: M::UPDATED_AT,
            in_root: M::DATABASE == loco_orm::Base::ROOT,
            writable: M::WRITABLE,
            relations: M::__relation_infos,
            scopes: M::__scope_names,
        })
    }

    /// [`add`](Self::add) of a model as plain data: a single copy serves every model.
    #[cfg(loco_db)]
    fn add_model(&mut self, model: &ModelTable) -> bool {
        crate::doctor::record_model(model.path);
        let new = !self
            .entries
            .iter()
            .any(|m| m.name == model.name && m.table == model.table);
        if new {
            self.entries.push(ModelInfo::of(model));
            if model.columns.iter().any(|c| c.encryption.is_some()) {
                self.key_checks.push(*model);
            }
            self.schema.push(*model);
        }
        new
    }

    /// Logs an error for every encrypted column that holds a value the
    /// configured keys do not decrypt. A read of such a value fails, but a
    /// lookup by it only finds nothing, which looks like a missing record.
    #[cfg(loco_db)]
    pub(crate) async fn report_wrong_keys(&self, db: &loco_orm::Db) {
        for check in &self.key_checks {
            match loco_orm::encryption::undecryptable_columns_of(check.table, check.columns, db)
                .await
            {
                Ok(columns) => {
                    for column in columns {
                        tracing::error!(
                            table = check.table,
                            column,
                            "an encrypted column holds values that the configured encryption \
                             keys do not decrypt: reading them fails, and a lookup by them finds \
                             no rows. Was a key under `active_record_encryption` changed?"
                        );
                    }
                }
                // Its table may be in another database, or not created yet.
                Err(err) => tracing::debug!(
                    table = check.table,
                    error = %err,
                    "the encryption keys were not checked"
                ),
            }
        }
    }

    /// The registered models, in registration order.
    #[cfg(loco_db)]
    #[must_use]
    pub fn list(&self) -> &[ModelInfo] {
        &self.entries
    }

    /// Where a model and its table disagree in a way that fails at run time: a
    /// missing table or column, or a column that takes `NULL` under a field
    /// that is not an `Option`. One line each, with what to change.
    ///
    /// Models with a database of their own are left out.
    ///
    /// # Errors
    ///
    /// When the catalog cannot be read.
    #[cfg(loco_db)]
    pub(crate) async fn schema_problems(&self, db: &loco_orm::Db) -> loco_orm::Result<Vec<String>> {
        let mut problems = Vec::new();
        for check in &self.schema {
            problems.extend(check.schema_problems(db).await?);
        }
        Ok(problems)
    }

    /// What the user of the connection may not do with the tables of the models, on PostgreSQL:
    /// one query. A right that comes from a role the user is a member of counts.
    ///
    /// Models with a database of their own are left out, and so are tables that do not exist:
    /// [`schema_problems`](Self::schema_problems) names those.
    ///
    /// # Errors
    ///
    /// When the catalog cannot be read.
    #[cfg(loco_db)]
    pub(crate) async fn missing_rights(
        &self,
        db: &loco_orm::Db,
    ) -> loco_orm::Result<Option<MissingRights>> {
        use loco_orm::raw::quoting::quote_table_name;
        type Row = (String, String, bool, bool, bool, bool, bool, Vec<String>);

        let tables: std::collections::BTreeSet<_> = self
            .schema
            .iter()
            .filter(|model| model.in_root)
            .map(|model| quote_table_name(model.table))
            .collect();
        let written: std::collections::BTreeSet<_> = self
            .schema
            .iter()
            .filter(|model| model.writable)
            .map(|model| quote_table_name(model.table))
            .collect();
        if db.dialect() != loco_orm::Dialect::Postgres || tables.is_empty() {
            return Ok(None);
        }
        // An insert calls `nextval` on the sequence a `serial` key has as its default. The sequence of
        // an identity column needs no right of its own. The `CASE` keeps the server from asking for the right
        // to a table, which is an error.
        let rows: Vec<Row> = loco_orm::raw::query(
            "SELECT current_user::text, t.name, c.relkind IN ('v', 'm'), \
             has_table_privilege(c.oid, 'SELECT'), has_table_privilege(c.oid, 'INSERT'), \
             has_table_privilege(c.oid, 'UPDATE'), has_table_privilege(c.oid, 'DELETE'), \
             ARRAY(SELECT s.oid::regclass::text FROM pg_index i \
                 JOIN pg_attrdef d ON d.adrelid = c.oid AND d.adnum = ANY (i.indkey) \
                 JOIN pg_depend p ON p.classid = 'pg_attrdef'::regclass AND p.objid = d.oid \
                     AND p.refclassid = 'pg_class'::regclass \
                 JOIN pg_class s ON s.oid = p.refobjid \
                 WHERE i.indrelid = c.oid AND i.indisprimary AND CASE s.relkind \
                     WHEN 'S' THEN NOT has_sequence_privilege(s.oid, 'USAGE, UPDATE') \
                     ELSE false END) \
             FROM unnest($1::text[]) AS t(name) JOIN pg_class c ON c.oid = to_regclass(t.name) \
             ORDER BY t.name",
        )
        .bind(tables.into_iter().collect::<Vec<String>>())
        .all()
        .on(db)
        .await?;
        let mut missing = MissingRights {
            tables: rows.len(),
            ..MissingRights::default()
        };
        for (role, table, view, select, insert, update, delete, sequences) in rows {
            missing.role = role;
            if !select {
                missing.read.push(table.clone());
            }
            // Nothing writes to a view.
            if view || !written.contains(&table) {
                continue;
            }
            if insert {
                missing.sequences.extend(sequences);
            }
            for (right, given) in [("INSERT", insert), ("UPDATE", update), ("DELETE", delete)] {
                if !given {
                    missing.write.entry(right).or_default().push(table.clone());
                }
            }
        }
        Ok(Some(missing))
    }

    /// Registers every model on the console's `engine`.
    #[cfg(all(feature = "console", loco_db))]
    pub(crate) fn register_on(&self, engine: &mut loco_orm::console::rhai::Engine) {
        for register in &self.console {
            register(engine);
        }
    }
}

/// See [`Models::missing_rights`]. The names of tables are quoted.
#[cfg(loco_db)]
#[derive(Debug, Default)]
pub(crate) struct MissingRights {
    /// The user of the connection.
    pub(crate) role: String,
    /// How many tables were looked at.
    pub(crate) tables: usize,
    /// The tables that may not be read.
    pub(crate) read: Vec<String>,
    /// The tables that lack `INSERT`, `UPDATE` or `DELETE`.
    pub(crate) write: std::collections::BTreeMap<&'static str, Vec<String>>,
    /// The sequences that number the rows of a table that may be inserted into, and may not be used.
    pub(crate) sequences: Vec<String>,
}

#[cfg(loco_db)]
impl MissingRights {
    /// The `GRANT` that gives `rights` on `objects`.
    pub(crate) fn grant(&self, rights: &str, objects: &[String]) -> String {
        format!(
            "GRANT {rights} ON {} TO {};",
            objects.join(", "),
            loco_orm::raw::quoting::quote_column_name(&self.role)
        )
    }
}

#[cfg(loco_db)]
impl ModelTable {
    /// The problems of this model for [`Models::schema_problems`].
    async fn schema_problems(&self, db: &loco_orm::Db) -> loco_orm::Result<Vec<String>> {
        use loco_orm::{migrate::DriftKind, Dialect};
        if !self.in_root {
            return Ok(vec![]);
        }
        let (model, table) = (self.name, self.table);
        let drifts = db
            .check_table(self.table, self.columns, self.created_at, self.updated_at)
            .await?;
        // SQLite keeps a value of any type in any column.
        let typed = db.dialect() == Dialect::Postgres;
        Ok(drifts
            .into_iter()
            .filter_map(|drift| {
                let column = drift.column.unwrap_or_default();
                let nullable = self
                    .columns
                    .iter()
                    .any(|info| info.name == column && info.nullable);
                match drift.kind {
                    DriftKind::MissingTable => Some(format!(
                        "`{model}`: the table `{table}` does not exist. Run `cargo loco db \
                         prepare`, or write the migration that creates it"
                    )),
                    DriftKind::MissingColumn => Some(format!(
                        "`{model}.{column}`: the table `{table}` has no such column. Write the \
                         migration that adds it, or run `cargo loco db migrate`"
                    )),
                    DriftKind::NullabilityMismatch if !nullable => Some(format!(
                        "`{model}.{column}`: the column accepts NULL, and reading one fails. \
                         Declare the field as an `Option`, or make the column NOT NULL in a \
                         migration"
                    )),
                    DriftKind::TypeMismatch if typed => Some(format!(
                        "`{model}.{column}`: {}, and PostgreSQL does not turn the one into the \
                         other: writing or reading a value fails. Give the field a type of \
                         that column (`loco_rs::orm::pg` has those only PostgreSQL has), or \
                         change the column in a migration",
                        drift.detail
                    )),
                    _ => None,
                }
            })
            .collect())
    }
}

/// One model: its table, columns, associations and scopes.
#[cfg(loco_db)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    /// The struct's name (`Post`).
    pub name: &'static str,
    /// Its table (`posts`).
    pub table: &'static str,
    /// Its columns, in declaration order.
    pub columns: Vec<ColumnInfo>,
    /// Its associations, in declaration order.
    pub associations: Vec<AssociationInfo>,
    /// Its `#[scope]` functions, in declaration order.
    pub scopes: Vec<&'static str>,
}

/// One column of a model.
#[cfg(loco_db)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[allow(clippy::struct_excessive_bools)] // Independent facts, each a JSON key.
pub struct ColumnInfo {
    /// The column's name.
    pub name: &'static str,
    /// Its type, as the migrations made it (`varchar`, `bigint`, `timestamp`).
    #[serde(rename = "type")]
    pub ty: String,
    /// Whether it takes `NULL`.
    pub nullable: bool,
    /// Whether the database fills it when it is not given.
    pub default: bool,
    /// Whether it is (part of) the primary key.
    pub primary_key: bool,
    /// Whether its value is stored encrypted.
    pub encrypted: bool,
}

/// One association of a model.
#[cfg(loco_db)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssociationInfo {
    /// Its name (`comments`).
    pub name: &'static str,
    /// `belongs_to`, `has_one`, `has_many` or `has_and_belongs_to_many`.
    pub kind: &'static str,
    /// The model it reaches (`Comment`).
    pub model: &'static str,
    /// The foreign key column; `None` for a `through` association.
    pub foreign_key: Option<&'static str>,
    /// Whether it goes through another association.
    pub through: bool,
}

#[cfg(loco_db)]
impl ModelInfo {
    fn of(model: &ModelTable) -> Self {
        Self {
            name: model.name,
            table: model.table,
            columns: model
                .columns
                .iter()
                .map(|c| ColumnInfo {
                    name: c.name,
                    ty: c.logical.name().into_owned(),
                    nullable: c.nullable,
                    // The app sets the timestamps, not the database.
                    default: c.has_default
                        && !model.created_at.contains(&c.name)
                        && !model.updated_at.contains(&c.name),
                    primary_key: c.primary_key,
                    encrypted: c.encryption.is_some(),
                })
                .collect(),
            associations: (model.relations)()
                .iter()
                .map(|r| AssociationInfo {
                    name: r.name,
                    kind: r.kind,
                    model: r.target,
                    foreign_key: r.foreign_key.map(loco_orm::load::RelColumn::name),
                    through: r.through,
                })
                .collect(),
            scopes: (model.scopes)().to_vec(),
        }
    }
}

/// One route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RouteDescription {
    /// The HTTP verbs: `GET`, `PUT|PATCH`, or `ANY`.
    pub method: String,
    /// The path pattern (`/api/posts/{id}`).
    pub path: String,
    /// The route's name (`api_post`), which `path()` in a template takes.
    pub name: Option<String>,
    /// `controller#action`, as Rails prints it: `api/posts#show`.
    pub to: Option<String>,
    /// The handler's path; `None` for a redirect or a mounted router.
    pub handler: Option<&'static str>,
}

/// One task of `cargo loco task`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskDescription {
    /// Its name.
    pub name: String,
    /// What it does.
    pub detail: String,
}

/// The whole app, as `cargo loco describe --json` prints it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppDescription {
    /// `Hooks::app_name`.
    pub app: &'static str,
    /// The `Hooks::models` list.
    #[cfg(loco_db)]
    pub models: Vec<ModelInfo>,
    /// Every route the app serves.
    pub routes: Vec<RouteDescription>,
    /// The `Hooks::jobs` list, by name.
    pub jobs: Vec<&'static str>,
    /// The registered tasks.
    pub tasks: Vec<TaskDescription>,
}

/// The models of `H`.
#[must_use]
pub fn models<H: Hooks>() -> Models {
    models_of(hooks_of::<H>())
}

pub(crate) fn models_of(hooks: AnyApp) -> Models {
    let mut models = Models::new();
    hooks.models(&mut models);
    models
}

/// Describes the app `H`.
#[must_use]
pub fn describe<H: Hooks>() -> AppDescription {
    describe_of(hooks_of::<H>())
}

/// Gives each column the type its migration gave it. One type of field reads several types of
/// column (`String` a `varchar` and a `text`, `Timestamp` a `timestamp` and a `timestamptz`), so
/// the model alone cannot tell. A column no migration is known to make keeps its field's type.
#[cfg(loco_db)]
fn as_migrated(
    mut models: Vec<ModelInfo>,
    migrations: &loco_orm::migrate::Migrations,
) -> Vec<ModelInfo> {
    let made = migrations
        .column_types(loco_orm::Dialect::Postgres)
        .unwrap_or_default();
    for model in &mut models {
        for column in &mut model.columns {
            let key = (model.table.to_owned(), column.name.to_owned());
            if let Some(name) = made.get(&key).and_then(type_name) {
                column.ty = name;
            }
        }
    }
    models
}

/// The name of a type that a field's own type does not settle.
#[cfg(loco_db)]
fn type_name(ty: &loco_orm::migrate::ColType) -> Option<String> {
    use loco_orm::migrate::ColType as T;
    Some(match ty {
        T::String(None) => "varchar".to_owned(),
        T::String(Some(length)) => format!("varchar({length})"),
        T::Char(length) => format!("char({length})"),
        T::Text => "text".to_owned(),
        T::Decimal(Some((precision, scale))) => format!("decimal({precision},{scale})"),
        T::DateTime => "timestamp".to_owned(),
        T::Timestamp => "timestamptz".to_owned(),
        T::Jsonb => "jsonb".to_owned(),
        _ => return None,
    })
}

pub(crate) fn describe_of(hooks: AnyApp) -> AppDescription {
    let mut jobs = crate::jobs::Jobs::new();
    hooks.jobs(&mut jobs);
    let mut tasks = crate::task::Tasks::default();
    hooks.tasks(&mut tasks);
    let mut tasks: Vec<_> = tasks
        .list()
        .into_iter()
        .map(|t| TaskDescription {
            name: t.name,
            detail: t.detail,
        })
        .collect();
    tasks.sort_by(|a, b| a.name.cmp(&b.name));

    AppDescription {
        app: hooks.app_name(),
        #[cfg(loco_db)]
        models: as_migrated(models_of(hooks).entries, &hooks.migrations()),
        routes: RouteTable::from_routes(&crate::boot::drawn_routes_of(hooks))
            .routes()
            .iter()
            .map(|r| RouteDescription {
                method: r.verbs().to_string(),
                path: r.path().to_string(),
                name: r.route_name().map(ToString::to_string),
                to: (!r.action().is_empty()).then(|| format!("{}#{}", r.controller(), r.action())),
                handler: match r.endpoint() {
                    Endpoint::Handler(handler) => Some(handler.type_name()),
                    _ => None,
                },
            })
            .collect(),
        jobs: jobs.names().to_vec(),
        tasks,
    }
}

impl AppDescription {
    /// The description as text for a person.
    #[must_use]
    pub fn to_text(&self) -> String {
        // Writing into a `String` cannot fail.
        let mut out = String::new();
        #[cfg(loco_db)]
        self.write_models(&mut out);
        let _ = writeln!(out, "routes");
        for r in &self.routes {
            let _ = writeln!(
                out,
                "  {:<7} {}  {}",
                r.method,
                r.path,
                r.to.as_deref().or(r.handler).unwrap_or_default()
            );
        }
        let _ = writeln!(out, "jobs");
        for job in &self.jobs {
            let _ = writeln!(out, "  {job}");
        }
        let _ = writeln!(out, "tasks");
        for t in &self.tasks {
            let _ = writeln!(out, "  {:<30} {}", t.name, t.detail);
        }
        out.lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[cfg(loco_db)]
    fn write_models(&self, out: &mut String) {
        for m in &self.models {
            let _ = writeln!(out, "{} ({})", m.name, m.table);
            for c in &m.columns {
                let null = if c.nullable { "" } else { " not null" };
                let _ = writeln!(out, "  {}: {}{null}", c.name, c.ty);
            }
            for a in &m.associations {
                let _ = writeln!(out, "  {} {}: {}", a.kind, a.name, a.model);
            }
            for s in &m.scopes {
                let _ = writeln!(out, "  scope {s}");
            }
        }
    }
}
