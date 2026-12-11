//! `arel/collectors/*_test.rb`: the SQL string, bind, composite and substitute-binds collectors.
//! A statement compiles to its text and its binds together (`Sql::of`); the collectors of
//! `loco_orm::query::collectors` hold the pieces apart. The query is Rails' `ast_with_binds`:
//! `users` where `age = ?` and `name = ?`, the binds `hello` and `world` (text here, so the
//! columns are text).
use loco_orm::query::collectors::{
    substitute_binds, BindCollector, Composite, Retryable, SqlString,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;

/// `users` with the two columns of `ast_with_binds`, both text.
#[model(table = "users", key = none)]
pub struct CollectedUser {
    pub age: Option<String>,
    pub name: Option<String>,
}

/// The bound texts of the one statement, as `Bind` collects them.
fn texts(sql: &Sql) -> Vec<String> {
    sql.binds[0]
        .iter()
        .map(|v| v.as_str().unwrap_or_default().to_owned())
        .collect()
}

/// `ast_with_binds([a, b])`, compiled without running it.
fn compiled(cx: &Cx, a: &str, b: &str) -> Sql {
    let q = CollectedUser::query()
        .filter(CollectedUser::age.eq(a))
        .filter(CollectedUser::name.eq(b))
        .select(CollectedUser::name);
    Sql::of(&q, cx.db().dialect())
}

#[tokio::test]
async fn arel__collectors__bind__test_compile_gathers_all_bind_params() {
    let cx = Cx::arel().await;
    let sql = compiled(&cx, "hello", "world");
    check(
        "L33",
        &BindCollector {
            binds: texts(&sql),
            retryable: false,
        }
        .binds,
    );
    let sql = compiled(&cx, "hello2", "world3");
    check(
        "L36",
        &BindCollector {
            binds: texts(&sql),
            retryable: false,
        }
        .binds,
    );
}

#[tokio::test]
async fn arel__collectors__sql_string__test_compile() {
    let cx = Cx::arel().await;
    let sql = compiled(&cx, "hello", "world");
    check_sql("L32", &sql);
}

#[tokio::test]
async fn arel__collectors__sql_string__test_returned_sql_uses_utf8_encoding() {
    let cx = Cx::arel().await;
    // `sql.encoding` is `Encoding::UTF_8` (recorded opaque): a `String` is UTF-8 by type.
    let sql = compiled(&cx, "hello", "world");
    let collected = SqlString {
        sql: sql.only().to_owned(),
        retryable: false,
    };
    let _ = std::str::from_utf8(collected.sql.as_bytes()).expect("UTF-8");
}

#[tokio::test]
async fn arel__collectors__composite__test_composite_collector_performs_multiple_collections_at_once(
) {
    let cx = Cx::arel().await;
    for (sql_key, bind_key, a, b) in [
        ("L38", "L39", "hello", "world"),
        ("L42", "L43", "hello2", "world3"),
    ] {
        let sql = compiled(&cx, a, b);
        let collector = Composite::new(
            SqlString {
                sql: sql.only().to_owned(),
                retryable: false,
            },
            BindCollector {
                binds: texts(&sql),
                retryable: false,
            },
        );
        check_sql(sql_key, &sql);
        check(bind_key, &collector.right.binds);
    }
}

#[tokio::test]
async fn arel__collectors__composite__test_retryable_on_composite_collector_propagates() {
    let _cx = Cx::arel().await;
    let mut collector = Composite::new(SqlString::default(), BindCollector::<String>::default());
    collector.set_retryable(true);
    check("L52", &collector.left.retryable);
    check("L53", &collector.right.retryable);
}

/// `quoter.quote(val)`: `val.to_s` (the text as is) and `val.inspect` (the text in double quotes).
#[tokio::test]
async fn arel__collectors__substitute_bind_collector__test_compile() {
    let cx = Cx::arel().await;
    let sql = compiled(&cx, "hello", "world");
    let text = substitute_binds(sql.only(), &sql.binds[0], |v| {
        v.as_str().unwrap_or_default().to_owned()
    });
    check_sql(
        "L35",
        &Sql {
            statements: vec![text],
            binds: vec![Vec::new()],
        },
    );
}

#[tokio::test]
async fn arel__collectors__substitute_bind_collector__test_quoting_is_delegated_to_quoter() {
    let cx = Cx::arel().await;
    let sql = compiled(&cx, "hello", "world");
    let text = substitute_binds(sql.only(), &sql.binds[0], |v| {
        format!("\"{}\"", v.as_str().unwrap_or_default())
    });
    check_sql(
        "L44",
        &Sql {
            statements: vec![text],
            binds: vec![Vec::new()],
        },
    );
}
