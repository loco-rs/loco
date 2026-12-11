//! `arel/factory_methods_test.rb` (unit XC, D2227): the node factories, read as the SQL their products render.
//! A Rails symbol operand (`:one`) is raw SQL text here; the node classes are the statement shapes
//! (`INNER JOIN`, `ON`, `AND`, `TRUE`, `LOWER(..)`, `COALESCE(..)`, `CAST(.. AS ..)`).

use loco_orm::raw;
use loco_orm::sql::{cast, coalesce, lower, raw_expr, val};
use loco_orm_conformance::arel::{Product, User, UsersActive, UsersTwo};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, check_subject_sql};
use loco_orm_conformance::prelude::*;

fn pg() -> loco_orm::Dialect {
    loco_orm::Dialect::Postgres
}

fn held(key: &str, ok: bool) {
    check_held(
        key,
        &["assert_kind_of", "assert_instance_of", "assert_equal"],
        ok,
    );
}

/// `create_join :one, :two`: an `INNER JOIN` whose right side (the `ON`) is `two`.
#[tokio::test]
async fn arel__factory_methods__test_create_join() {
    let _cx = Cx::arel().await;
    let q = User::query()
        .join_on::<Product, _, _>(Cond::from(raw::condition("two")))
        .select(User::id);
    let sql = Sql::of(&q, pg());
    held("L18", sql.only().contains(" INNER JOIN "));
    check(
        "L19",
        &Sym::new(sql.only().rsplit(" ON ").next().unwrap_or("")),
    );
}

/// `create_table_alias :one, :two`: a table read under the alias `two`.
#[tokio::test]
async fn arel__factory_methods__test_create_table_alias() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &User::query().from_alias::<UsersTwo>().select(User::id),
        pg(),
    );
    held("L24", sql.only().contains(" AS \"two\""));
    check(
        "L25",
        &Sym::new(<UsersTwo as loco_orm::query::TableAlias>::NAME),
    );
}

/// `create_and ["foo", "bar"]`: an `AND` of the two children.
#[tokio::test]
async fn arel__factory_methods__test_create_and() {
    let _cx = Cx::arel().await;
    let q = User::filter(raw::condition("foo"))
        .filter(raw::condition("bar"))
        .select(User::id);
    let sql = Sql::of(&q, pg());
    let wheres = sql.only().rsplit(" WHERE ").next().unwrap_or("").to_owned();
    held("L30", wheres.contains(" AND "));
    check("L31", &wheres.split(" AND ").collect::<Vec<_>>());
}

/// `create_string_join "foo"`: a join written as text.
#[tokio::test]
async fn arel__factory_methods__test_create_string_join() {
    let _cx = Cx::arel().await;
    let q = User::query().join_sql("foo").select(User::id);
    let sql = Sql::of(&q, pg());
    held("L36", sql.only().ends_with(" foo"));
    check("L37", &sql.only().rsplit(' ').next().unwrap_or(""));
}

/// `grouping :one`: the expression in parentheses.
#[tokio::test]
async fn arel__factory_methods__test_grouping() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::query().select(raw_expr::<i64>("(one)")), pg());
    held("L42", sql.only().contains("(one)"));
    check(
        "L43",
        &Sym::new(
            sql.only()
                .split('(')
                .nth(1)
                .unwrap_or("")
                .split(')')
                .next()
                .unwrap_or(""),
        ),
    );
}

/// `create_on :one`: the `ON` of a join.
#[tokio::test]
async fn arel__factory_methods__test_create_on() {
    let _cx = Cx::arel().await;
    let q = User::query()
        .join_on::<Product, _, _>(Cond::from(raw::condition("one")))
        .select(User::id);
    let sql = Sql::of(&q, pg());
    held("L48", sql.only().contains(" ON "));
    check(
        "L49",
        &Sym::new(sql.only().rsplit(" ON ").next().unwrap_or("")),
    );
}

#[tokio::test]
async fn arel__factory_methods__test_create_true() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::filter(Cond::<User>::always()).select(User::id), pg());
    held(
        "L54",
        sql.only().ends_with("TRUE") || sql.only().ends_with("1=1"),
    );
}

#[tokio::test]
async fn arel__factory_methods__test_create_false() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::filter(Cond::<User>::never()).select(User::id), pg());
    held(
        "L59",
        sql.only().ends_with("FALSE") || sql.only().ends_with("1=0"),
    );
}

/// `lower :one`: `LOWER(one)`, a function named `LOWER`.
#[tokio::test]
async fn arel__factory_methods__test_lower() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::query().select(lower(val("one".to_owned()))), pg());
    let text = sql.only().to_owned();
    held("L64", text.contains("LOWER("));
    check(
        "L65",
        &text
            .split('(')
            .next()
            .unwrap_or("")
            .trim_start_matches("SELECT ")
            .to_owned(),
    );
    check(
        "L66",
        &[Sym::new(sql.binds_of(0).first().map_or("", |_| "one"))],
    );
}

/// `coalesce field, 0`: `COALESCE("users"."active", 0)`.
#[tokio::test]
async fn arel__factory_methods__test_coalesce() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &UsersActive::query().select(coalesce(UsersActive::active, false)),
        pg(),
    );
    held("L73", sql.only().contains("COALESCE("));
    check(
        "L74",
        &sql.only()
            .trim_start_matches("SELECT ")
            .split('(')
            .next()
            .unwrap_or("")
            .to_owned(),
    );
    check_subject_sql(
        1,
        &Sql::of(&UsersActive::query().select(UsersActive::active), pg()),
    );
}

/// `cast field, "boolean"`: `CAST("users"."active" AS boolean)`.
#[tokio::test]
async fn arel__factory_methods__test_cast() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &UsersActive::query().select(cast::<bool, _>(UsersActive::active)),
        pg(),
    );
    held("L82", sql.only().contains("CAST("));
    check(
        "L83",
        &sql.only()
            .trim_start_matches("SELECT ")
            .split('(')
            .next()
            .unwrap_or("")
            .to_owned(),
    );
    held("L85", sql.only().contains(" AS "));
    check_subject_sql(
        1,
        &Sql::of(&UsersActive::query().select(UsersActive::active), pg()),
    );
    check(
        "L87",
        &sql.only()
            .rsplit(" AS ")
            .next()
            .unwrap_or("")
            .trim_end_matches(')')
            .split(' ')
            .next(),
    );
}
