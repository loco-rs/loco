//! `adapters/postgresql/postgresql_adapter_test.rb`, the index rows (D2724): partial, `INCLUDE`, expression, operator-class,
//! `NULLS NOT DISTINCT` and commented indexes, read back through `Reflect::indexes`.
use loco_orm::raw;
use loco_orm::reflect::DbIndex;
use loco_orm_conformance::oracle::{check_err, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

const DEFAULT_DEFINITION: &str =
    "id serial primary key, number integer, data character varying(255)";

async fn run(db: &Db, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `with_example_table(definition)`: `ex`, an index on it, and the index read back by name.
async fn indexed(db: &Db, definition: &str, create: &str, name: &str) -> DbIndex {
    run(db, "DROP TABLE IF EXISTS ex").await;
    run(db, &format!("CREATE TABLE ex({definition})")).await;
    run(db, create).await;
    let indexes = db.schema().indexes("ex").await.unwrap();
    run(db, "DROP TABLE IF EXISTS ex").await;
    indexes
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no index {name}"))
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_partial_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        DEFAULT_DEFINITION,
        r#"CREATE INDEX partial ON ex (id, number) WHERE number > 100"#,
        "partial",
    )
    .await;
    check("L404", &index.where_clause);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_partial_index_on_column_named_like_keyword()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        r#"id serial primary key, number integer, "primary" boolean"#,
        r#"CREATE INDEX partial ON ex (id) WHERE "primary""#,
        "partial",
    )
    .await;
    check("L412", &index.where_clause);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_include_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        DEFAULT_DEFINITION,
        r#"CREATE INDEX include ON ex (id) INCLUDE (number)"#,
        "include",
    )
    .await;
    check("L421", &index.include);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_include_multiple_columns_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        DEFAULT_DEFINITION,
        r#"CREATE INDEX include ON ex (id) INCLUDE (number, data)"#,
        "include",
    )
    .await;
    check("L429", &index.include);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_include_keyword_column_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        r#"id integer, timestamp integer"#,
        r#"CREATE INDEX include ON ex (id) INCLUDE ("timestamp")"#,
        "include",
    )
    .await;
    check("L437", &index.include);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_include_escaped_quotes_column_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        r#"id integer, "I""like""quotes" integer"#,
        r#"CREATE INDEX include ON ex (id) INCLUDE ("I""like""quotes")"#,
        "include",
    )
    .await;
    check("L445", &index.include);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_opclass() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        DEFAULT_DEFINITION,
        r#"CREATE INDEX index_ex_on_data ON ex (data varchar_pattern_ops)"#,
        "index_ex_on_data",
    )
    .await;
    check("L464", &index.columns);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_keyword_column_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        r#"timestamp integer"#,
        r#"CREATE INDEX keyword ON ex ("timestamp")"#,
        "keyword",
    )
    .await;
    check("L504", &index.columns);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_escaped_quotes_column_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        r#""I""like""quotes" integer"#,
        r#"CREATE INDEX quotes ON ex ("I""like""quotes")"#,
        "quotes",
    )
    .await;
    check("L512", &index.columns);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_expression_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let expr = "mod(id, 10), abs(number)";
    let index = indexed(
        db,
        DEFAULT_DEFINITION,
        "CREATE INDEX expression ON ex (mod(id, 10), abs(number))",
        "expression",
    )
    .await;
    check("L455", &index.expressions.join(", "));
    check("L456", &(index.expressions.join(", ") == expr));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_not_distinct_nulls() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let index = indexed(
        cx.db(),
        DEFAULT_DEFINITION,
        "CREATE UNIQUE INDEX index_ex_on_data ON ex (data) NULLS NOT DISTINCT WHERE number > 0",
        "index_ex_on_data",
    )
    .await;
    check("L495", &index.unique);
    check_match("L496", &index.where_clause.unwrap_or_default(), "number");
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_comment_on_table_with_schema() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    run(db, "CREATE SCHEMA second_schema").await;
    run(
        db,
        "CREATE TABLE second_schema.posts (id bigserial primary key)",
    )
    .await;
    run(
        db,
        "CREATE INDEX index_posts_on_id ON second_schema.posts (id)",
    )
    .await;
    run(
        db,
        "COMMENT ON INDEX second_schema.index_posts_on_id IS 'test comment'",
    )
    .await;
    let index = db
        .schema()
        .indexes("second_schema.posts")
        .await
        .unwrap()
        .into_iter()
        .next();
    run(db, "DROP SCHEMA second_schema CASCADE").await;
    check("L522", &index.and_then(|i| i.comment));
}

/// `index_exists?(:ex, :number, name: :invalid_index, valid: ..)`: the index by name and key, filtered on validity.
async fn index_exists_valid(db: &Db, valid: Option<bool>) -> bool {
    db.schema().indexes("ex").await.unwrap().iter().any(|i| {
        i.name == "invalid_index" && i.columns == ["number"] && valid.is_none_or(|v| i.valid == v)
    })
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_invalid_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    run(db, "DROP TABLE IF EXISTS ex").await;
    run(db, &format!("CREATE TABLE ex({DEFAULT_DEFINITION})")).await;
    run(db, "INSERT INTO ex (number) VALUES (1), (1)").await;
    let error =
        raw::execute(r#"CREATE UNIQUE INDEX CONCURRENTLY "invalid_index" ON "ex" ("number")"#)
            .run()
            .on(db)
            .await;
    check_err("L474", &error);
    // L478 compares `error.connection_pool` with the pool: a Rust error holds no pool.
    let message = error
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match("L477", &message, "could not create unique index");
    check("L480", &index_exists_valid(db, None).await);
    check("L481", &index_exists_valid(db, Some(true)).await);
    check("L482", &index_exists_valid(db, Some(false)).await);
    run(db, "DROP TABLE IF EXISTS ex").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_table_alias_length() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check(
        "L348",
        &cx.db().schema().table_alias_length().await.unwrap(),
    );
}
