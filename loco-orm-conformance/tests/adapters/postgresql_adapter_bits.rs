//! `adapters/postgresql/{bind_parameter,connection,case_insensitive}_test.rb`, the rows left from the first batch (D2913).
use super::xm_pg_support::connect_same_db;
use loco_orm::raw;
use loco_orm::types::Bind;
use loco_orm::Dialect;
use loco_orm_conformance::ar::rq::expect_eq;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_match, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

const POSTS: &[&str] = &["posts"];

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    // `Post.where("title = ?", "Welcome to the weblog").to_sql`: the value is quoted into the text.
    let quoted = raw::quoting::quote(
        &Bind::Text("Welcome to the weblog".to_owned()),
        Dialect::Postgres,
    )
    .unwrap();
    check(
        "L39",
        &format!("SELECT \"posts\".* FROM \"posts\" WHERE (title = {quoted})"),
    );
    // `relation.count`: the same value as a bind.
    let n = Post::filter(Post::title.eq("Welcome to the weblog"))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L46", &n);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_prepare_false_with_binds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    // `prepared_statements` stubbed to false: a pool that prepares nothing.
    let db = connect_same_db(cx.db(), |o| o.prepared_statements(false)).await;
    expect_eq(
        "prepared_statements",
        &db.prepared_statements_enabled(),
        &false,
    );
    // `exec_query("SELECT $1::integer", "SQL", [42], prepare: false).rows`
    let rows = raw::query::<(i32,)>("SELECT $1::integer")
        .bind(42_i32)
        .all()
        .on(&db)
        .await
        .unwrap();
    // `prepare: false`: the statement did not enter the registry.
    expect_eq(
        "the registry",
        &db.prepared_statements(),
        &Vec::<String>::new(),
    );
    check(
        "L148",
        &rows.into_iter().map(|r| vec![r.0]).collect::<Vec<_>>(),
    );
}

/// `defaults` with a uniqueness check without case on each kind of text column.
#[model(table_name = "defaults")]
pub struct CaseDefault {
    pub id: Id<CaseDefault>,
    #[column(char(1), default)]
    #[validate(uniqueness(case_insensitive))]
    pub char1: Option<String>,
    #[column(max_len = 50, default)]
    #[validate(uniqueness(case_insensitive))]
    pub char2: Option<String>,
    #[column(default)]
    #[validate(uniqueness(case_insensitive))]
    pub char3: Option<String>,
    #[column(default)]
    #[validate(uniqueness(case_insensitive))]
    pub multiline_default: Option<String>,
}

#[tokio::test]
async fn adapters__postgresql__case_insensitive__test_case_insensitiveness() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `case_insensitive_comparison` is what a uniqueness check without case compares a column with.
    let row = CaseDefault::new()
        .set(CaseDefault::char1, "x")
        .set(CaseDefault::char2, "x")
        .set(CaseDefault::char3, "x")
        .set(CaseDefault::multiline_default, "x");
    let (valid, sql) = capture(async { row.validate_with().on(&tx).await }).await;
    valid.unwrap();
    for (key, column) in [
        ("L13", "char1"),
        ("L17", "char2"),
        ("L21", "char3"),
        ("L25", "multiline_default"),
    ] {
        let name = format!("\"{column}\"");
        let asked: Vec<&String> = sql
            .statements
            .iter()
            .filter(|sql| sql.contains(&name))
            .collect();
        let [asked] = asked.as_slice() else {
            panic!("one statement for {column}, got {asked:?}");
        };
        check_match(
            key,
            asked,
            &format!(r#"(?i)lower\([^()]*"{column}"\) = lower\("#),
        );
    }
}

#[model(table_name = "ex")]
pub struct ExDomain {
    pub id: Id<ExDomain>,
    #[validate(uniqueness(case_insensitive))]
    pub number: Option<i32>,
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_only_check_for_insensitive_comparison_capability_once(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    for s in [
        "CREATE DOMAIN example_type AS integer",
        "CREATE TABLE ex(id SERIAL PRIMARY KEY, number example_type)",
    ] {
        raw::execute(s).run().on(cx.db()).await.unwrap();
    }
    // `case_insensitive_comparison(attribute, "foo")` twice: Rails asks the database once whether the domain's base type
    // is text, then remembers. A case-insensitive uniqueness rule makes the comparison here; the type of the field says
    // whether to write `LOWER`, so the second time sends no more than the first: the lookup of the value.
    let mut asked = Vec::new();
    for _ in 0..2 {
        let (valid, sql) = loco_orm_conformance::sql::capture(async {
            ExDomain::new()
                .set(ExDomain::number, 1)
                .validate_with()
                .on(cx.db())
                .await
        })
        .await;
        valid.unwrap();
        asked.push(sql.statements);
    }
    // L680 counts Rails' own question about the type of the column.
    unchecked(
        "L680",
        &["assert_queries_count"],
        "the type of the field answers it: no statement is sent",
    );
    // `assert_no_queries`: the second comparison asks nothing about the type.
    let questions = |statements: &[String]| {
        statements
            .iter()
            .filter(|s| !s.contains(r#"FROM "ex" WHERE "ex"."number" ="#))
            .count()
    };
    check("L683", &questions(&asked[1]));
}
