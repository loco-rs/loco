//! `adapters/postgresql/postgresql_adapter_test.rb`, the index rows (D2724, D4104): partial, `INCLUDE`, expression,
//! operator-class, `NULLS NOT DISTINCT` and commented indexes, made by `Schema::add_index` where Rails calls `add_index`
//! and read back through `Reflect::indexes`.
use loco_orm::migrate::Schema;
use loco_orm::raw;
use loco_orm::reflect::DbIndex;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{
    check_err, check_held, check_match, known_gap, rails_skipped, Dialect as OracleDialect,
};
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

/// `with_example_table(definition)`: `ex`, the migration `add` (Rails `add_index`), and the index read back by name.
async fn indexed(
    m: &mut Mig,
    definition: &str,
    add: impl Fn(&mut Schema) + Send + Sync + 'static,
    name: &str,
) -> DbIndex {
    run(m.db(), &format!("CREATE TABLE ex({definition})")).await;
    m.apply(add).await.unwrap();
    named(m, name)
        .await
        .unwrap_or_else(|| panic!("no index {name}"))
}

/// `indexes("ex").find { |idx| idx.name == name }`.
async fn named(m: &Mig, name: &str) -> Option<DbIndex> {
    m.db().schema().index_named("ex", name).await.unwrap()
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_partial_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        DEFAULT_DEFINITION,
        |s| {
            s.add_index("ex", ["id", "number"])
                .name("partial")
                .where_("number > 100");
        },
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
    // `where: "primary"`: Rails quotes a condition that is a column's name, `where_` writes it as it is.
    if known_gap(OracleDialect::Postgres, "index-where-column-name") {
        return;
    }
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        r#"id serial primary key, number integer, "primary" boolean"#,
        |s| {
            s.add_index("ex", "id").name("partial").where_("primary");
        },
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
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        DEFAULT_DEFINITION,
        |s| {
            s.add_index("ex", "id").name("include").include("number");
        },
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
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        DEFAULT_DEFINITION,
        |s| {
            s.add_index("ex", "id")
                .name("include")
                .include(["number", "data"]);
        },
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
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        "id integer, timestamp integer",
        |s| {
            s.add_index("ex", "id").name("include").include("timestamp");
        },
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
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        r#"id integer, "I""like""quotes" integer"#,
        |s| {
            s.add_index("ex", "id")
                .name("include")
                .include(r#"I"like"quotes"#);
        },
        "include",
    )
    .await;
    check("L445", &index.include);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_expression_index() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        DEFAULT_DEFINITION,
        |s| {
            s.add_index("ex", [""; 0])
                .expression("mod(id, 10), abs(number)")
                .name("expression");
        },
        "expression",
    )
    .await;
    check("L455", &index.expressions.join(", "));
    // `index_exists?("ex", expr, name: "expression")`
    let indexes = m.db().schema().indexes("ex").await.unwrap();
    check(
        "L456",
        &indexes.iter().any(|i| {
            i.name == "expression" && i.expressions.join(", ") == "mod(id, 10), abs(number)"
        }),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_opclass() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        DEFAULT_DEFINITION,
        |s| {
            s.add_index("ex", "data")
                .opclass("data", "varchar_pattern_ops");
        },
        "index_ex_on_data",
    )
    .await;
    check("L464", &index.columns);
    m.apply(|s| {
        s.remove_index("ex", "data");
    })
    .await
    .unwrap();
    check_held(
        "L467",
        &["refute"],
        named(&m, "index_ex_on_data").await.is_none(),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_not_distinct_nulls() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    // The Rails test sends this index as SQL too.
    run(m.db(), &format!("CREATE TABLE ex({DEFAULT_DEFINITION})")).await;
    run(
        m.db(),
        "CREATE UNIQUE INDEX index_ex_on_data ON ex (data) NULLS NOT DISTINCT WHERE number > 0",
    )
    .await;
    let index = m.db().schema().indexes("ex").await.unwrap().remove(0);
    check("L495", &index.unique);
    check_match("L496", &index.where_clause.unwrap_or_default(), "number");
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_keyword_column_name() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        "timestamp integer",
        |s| {
            s.add_index("ex", "timestamp").name("keyword");
        },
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
    let mut m = Mig::new().await;
    let index = indexed(
        &mut m,
        r#""I""like""quotes" integer"#,
        |s| {
            s.add_index("ex", r#"I"like"quotes"#).name("quotes");
        },
        "quotes",
    )
    .await;
    check("L512", &index.columns);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_index_with_comment_on_table_with_schema() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "index-comment-other-schema") {
        return;
    }
    let mut m = Mig::new().await;
    run(m.db(), "DROP SCHEMA IF EXISTS second_schema CASCADE").await;
    run(m.db(), "CREATE SCHEMA second_schema").await;
    m.apply(|s| {
        s.create_table("second_schema.posts", |t| {
            t.id();
        });
        s.add_index("second_schema.posts", "id")
            .comment("test comment");
    })
    .await
    .unwrap();
    let index = m
        .db()
        .schema()
        .indexes("second_schema.posts")
        .await
        .unwrap()
        .into_iter()
        .next();
    run(m.db(), "DROP SCHEMA second_schema CASCADE").await;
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
    // L478: `error.connection_pool`, which loco-orm keeps for `Error::Database` only.
    if known_gap(OracleDialect::Postgres, "error-connection-pool") {
        return;
    }
    let mut m = Mig::new().await;
    run(m.db(), &format!("CREATE TABLE ex({DEFAULT_DEFINITION})")).await;
    run(m.db(), "INSERT INTO ex (number) VALUES (1), (1)").await;
    let error = m
        .apply(|s| {
            s.add_index("ex", "number")
                .unique()
                .concurrently()
                .name("invalid_index");
        })
        .await;
    let db = m.db();
    check_err("L474", &error);
    check_held(
        "L478",
        &["assert_equal"],
        error
            .as_ref()
            .err()
            .and_then(loco_orm::Error::connection_pool)
            == Some(db.pool_id(loco_orm::Role::Writing)),
    );
    let message = error
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match("L477", &message, "could not create unique index");
    check("L480", &index_exists_valid(db, None).await);
    check("L481", &index_exists_valid(db, Some(true)).await);
    check("L482", &index_exists_valid(db, Some(false)).await);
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
