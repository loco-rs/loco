//! The statement text `#[model]` writes at compile time (D3798): find-by-key, insert-every-column
//! and update-by-key, for SQLite and PostgreSQL, as the renderer of loco-orm writes them. The
//! runtime sends a text only after it has compared it once with the rendered statement of the
//! same shape (`loco_orm::model::StaticSql`), so a difference here costs speed, never SQL.

use proc_macro2::TokenStream as Tokens;
use quote::quote;

/// One column of the model, as the statements need it.
pub(crate) struct SqlColumn<'a> {
    /// The column name.
    pub(crate) name: &'a str,
    /// The primary key column.
    pub(crate) key: bool,
    /// `#[column(generated)]`: never inserted or updated.
    pub(crate) generated: bool,
    /// `#[column(readonly)]`: inserted, never updated.
    pub(crate) readonly: bool,
}

/// `"na""me"`: an identifier quoted as the renderer's `ident` does.
fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The placeholder of the `n`th bind (1-based): `?` on SQLite, `$n` on PostgreSQL.
fn placeholder(postgres: bool, n: usize) -> String {
    if postgres {
        format!("${n}")
    } else {
        "?".to_owned()
    }
}

/// `SELECT "t"."a", .. FROM "t" WHERE "t"."key" = ? LIMIT ?`.
fn find(table: &str, key: &str, columns: &[SqlColumn<'_>], postgres: bool) -> String {
    let t = ident(table);
    let list: Vec<String> = columns
        .iter()
        .map(|c| format!("{t}.{}", ident(c.name)))
        .collect();
    format!(
        "SELECT {} FROM {t} WHERE {t}.{} = {} LIMIT {}",
        list.join(", "),
        ident(key),
        placeholder(postgres, 1),
        placeholder(postgres, 2),
    )
}

/// ` RETURNING "a", "b"`: every column, as `create` and `update` read the row back.
fn returning(columns: &[SqlColumn<'_>]) -> String {
    let list: Vec<String> = columns.iter().map(|c| ident(c.name)).collect();
    format!(" RETURNING {}", list.join(", "))
}

/// `INSERT INTO "t" ("a", ..) VALUES (?, ..) RETURNING ..`, or `DEFAULT VALUES` without columns.
fn insert(table: &str, written: &[&str], columns: &[SqlColumn<'_>], postgres: bool) -> String {
    let t = ident(table);
    let body = if written.is_empty() {
        " DEFAULT VALUES".to_owned()
    } else {
        let names: Vec<String> = written.iter().map(|c| ident(c)).collect();
        let values: Vec<String> = (1..=written.len())
            .map(|n| placeholder(postgres, n))
            .collect();
        format!(" ({}) VALUES ({})", names.join(", "), values.join(", "))
    };
    format!("INSERT INTO {t}{body}{}", returning(columns))
}

/// `UPDATE "t" SET "a" = ?, .. WHERE "t"."key" = ? RETURNING ..`.
fn update(
    table: &str,
    key: &str,
    written: &[&str],
    columns: &[SqlColumn<'_>],
    postgres: bool,
) -> String {
    let t = ident(table);
    let sets: Vec<String> = written
        .iter()
        .enumerate()
        .map(|(at, c)| format!("{} = {}", ident(c), placeholder(postgres, at + 1)))
        .collect();
    format!(
        "UPDATE {t} SET {} WHERE {t}.{} = {}{}",
        sets.join(", "),
        ident(key),
        placeholder(postgres, written.len() + 1),
        returning(columns),
    )
}

/// `Model::__static_sql` for a model with one key column and plain columns over a table named
/// without a schema; `None` (no override, the trait's default) for any other.
pub(crate) fn static_sql_fn(
    krate: &Tokens,
    table: &str,
    key: &str,
    columns: &[SqlColumn<'_>],
) -> Option<Tokens> {
    // A schema-qualified or pre-quoted table name is split by the renderer: left to it.
    if table.contains('.') || table.starts_with('"') {
        return None;
    }
    let inserted: Vec<&str> = columns
        .iter()
        .filter(|c| !c.key && !c.generated)
        .map(|c| c.name)
        .collect();
    let updated: Vec<&str> = columns
        .iter()
        .filter(|c| !c.key && !c.generated && !c.readonly)
        .map(|c| c.name)
        .collect();
    let [find_lite, find_pg] = [false, true].map(|pg| find(table, key, columns, pg));
    let [insert_lite, insert_pg] = [false, true].map(|pg| insert(table, &inserted, columns, pg));
    let [update_lite, update_pg] =
        [false, true].map(|pg| update(table, key, &updated, columns, pg));
    Some(quote! {
        fn __static_sql() -> ::core::option::Option<&'static #krate::model::StaticSql> {
            static SQL: #krate::model::StaticSql = #krate::model::StaticSql::new(
                [#find_lite, #find_pg],
                [#insert_lite, #insert_pg],
                &[#(#inserted),*],
                [#update_lite, #update_pg],
                &[#(#updated),*],
            );
            ::core::option::Option::Some(&SQL)
        }
    })
}
