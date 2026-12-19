//! Grouped statements write integer arithmetic operands into the SQL (Arel: `year / 10`), so the
//! select list, `GROUP BY` and `ORDER BY` carry the same expression; PostgreSQL rejects `$1` and
//! `$2` as different expressions (D2510, corpus app `groupx`). Ungrouped statements still bind.

use loco_orm::expr::count;
use loco_orm::prelude::*;
use loco_orm::Dialect;

#[model(table_name = "xf_group_books")]
pub struct Book {
    pub id: Id<Book>,
    pub year: Option<i32>,
}

#[test]
fn grouped_arithmetic_is_inlined_and_ungrouped_is_bound() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let grouped = Book::query()
            .group(Book::year / 10)
            .select((Book::year / 10, count()))
            .order(Book::year / 10)
            .to_sql(dialect)
            .unwrap();
        assert!(
            !grouped.contains('?') && !grouped.contains('$'),
            "{grouped}"
        );
        assert_eq!(grouped.matches("/ 10").count(), 3, "{grouped}");
        let plain = Book::filter((Book::year / 10).gt(1))
            .to_sql(dialect)
            .unwrap();
        assert!(!plain.contains("/ 10"), "{plain}");
    }
}

#[tokio::test]
async fn postgres_groups_by_an_expression() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    loco_orm::raw::execute("DROP TABLE IF EXISTS xf_group_books")
        .run()
        .on(&db)
        .await
        .unwrap();
    loco_orm::raw::execute("CREATE TABLE xf_group_books (id bigserial primary key, year integer)")
        .run()
        .on(&db)
        .await
        .unwrap();
    loco_orm::raw::execute(
        "INSERT INTO xf_group_books (year) VALUES (1991), (1995), (2003), (NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let rows: Vec<(Option<i32>, i64)> = Book::query()
        .group(Book::year / 10)
        .select((Book::year / 10, count()))
        .order(Book::year / 10)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows, [(Some(199), 2), (Some(200), 1), (None, 1)]);
}
