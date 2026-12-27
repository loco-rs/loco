//! A CHECK constraint of PostgreSQL is read as Rails reads it, `pg_get_constraintdef(oid, true)`,
//! and the text read makes the same constraint again.

use super::common::pg;
use loco_orm::{raw, Reflect as _};

#[tokio::test]
async fn a_check_is_read_without_the_parentheses_postgres_adds() {
    let Some(db) = pg("chk").await else { return };
    let run = async |sql: String| raw::execute(&sql).run().on(&db).await.unwrap();
    let columns = "(price numeric, discounted_price numeric, name text)";
    run(format!("CREATE TABLE chk_a {columns}")).await;
    run(format!("CREATE TABLE chk_b {columns}")).await;
    let checks = [
        ("price > discounted_price", "price > discounted_price"),
        (
            "(price > 0) AND (price > 5::numeric / 2 OR name IS NULL)",
            "price > 0::numeric AND (price > (5::numeric / 2::numeric) OR name IS NULL)",
        ),
        ("name <> 'a NOT VALID b'", "name <> 'a NOT VALID b'::text"),
    ];
    for (i, (written, _)) in checks.iter().enumerate() {
        run(format!(
            "ALTER TABLE chk_a ADD CONSTRAINT c{i} CHECK ({written})"
        ))
        .await;
    }
    let case = "CASE WHEN price IS NOT NULL THEN true ELSE false END";
    run(format!(
        "ALTER TABLE chk_a ADD CONSTRAINT c3 CHECK ({case}) NOT VALID"
    ))
    .await;

    let read = db.schema().check_constraints("chk_a").await.unwrap();
    for (check, (_, expected)) in read.iter().zip(&checks) {
        assert_eq!(check.expression, *expected);
    }
    let words = read[3].expression.split_whitespace().collect::<Vec<_>>();
    assert_eq!(words.join(" "), case);
    assert!(!read[3].validated);

    // PostgreSQL prints a `CASE` over several lines; the dump holds it in one string literal.
    let expression = &read[3].expression;
    assert!(expression.contains('\n'), "{expression}");
    let only = loco_orm::migrate::DumpOptions::new().only(&["chk_a"]);
    let text = db.dump_schema(&only).await.unwrap().render();
    let line = text.lines().find(|line| line.contains("\"c3\"")).unwrap();
    let literal = line
        .split_once("\"c3\", ")
        .unwrap()
        .1
        .strip_suffix(");")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<String>(literal).unwrap(),
        *expression
    );

    for check in &read {
        let (name, text) = (check.name.as_deref().unwrap(), &check.expression);
        run(format!(
            "ALTER TABLE chk_b ADD CONSTRAINT {name} CHECK ({text})"
        ))
        .await;
    }
    let again = db.schema().check_constraints("chk_b").await.unwrap();
    assert_eq!(again.len(), 4);
    for (a, b) in read.iter().zip(&again) {
        assert_eq!(a.expression, b.expression);
    }
}
