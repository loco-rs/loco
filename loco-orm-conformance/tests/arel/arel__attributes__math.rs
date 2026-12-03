//! `arel/attributes/math_test.rb`: aggregates and attributes under `*` and `/`.
//! Each test compiles the product, then the quotient, on one line (`L25`, `L25`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__math__test_maximum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(User::query().select(max(User::id) * two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L25", &sql);
    let (rows, sql) = capture(User::query().select(max(User::id) / two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L25", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_count_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) * 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) / 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_minimum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(User::query().select(min(User::id) * two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L32", &sql);
    let (rows, sql) = capture(User::query().select(min(User::id) / two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L32", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_count_should_be_compatible_with_math_operator_2() {
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) + 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) - 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).bit_and(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).bit_or(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).shift_left(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).shift_right(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55#6", &sql);
    // SQLite has no `^` (loco-orm renders `(a | b) - (a & b)`), PostgreSQL spells
    // XOR `#` where Rails writes `^`.
    if known_gap(OracleDialect::Sqlite, "sqlite-bit-xor")
        || known_gap(OracleDialect::Postgres, "postgres-bit-xor")
    {
        return;
    }
    // `^`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).bit_xor(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55#4", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_maximum_should_be_compatible_with_math_operator_2() {
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()) + 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()) - 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).bit_and(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).bit_or(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).shift_left(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).shift_right(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62#6", &sql);
    // SQLite has no `^` (loco-orm renders `(a | b) - (a & b)`), PostgreSQL spells
    // XOR `#` where Rails writes `^`.
    if known_gap(OracleDialect::Sqlite, "sqlite-bit-xor")
        || known_gap(OracleDialect::Postgres, "postgres-bit-xor")
    {
        return;
    }
    // `^`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).bit_xor(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62#4", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_minimum_should_be_compatible_with_math_operator_2() {
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()) + 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()) - 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).bit_and(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).bit_or(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).shift_left(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).shift_right(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69#6", &sql);
    // SQLite has no `^` (loco-orm renders `(a | b) - (a & b)`), PostgreSQL spells
    // XOR `#` where Rails writes `^`.
    if known_gap(OracleDialect::Sqlite, "sqlite-bit-xor")
        || known_gap(OracleDialect::Postgres, "postgres-bit-xor")
    {
        return;
    }
    // `^`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).bit_xor(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69#4", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_attribute_node_should_be_compatible_with_math_operator_2() {
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(User::query().select(User::id.raw() + 2_i64).all(cx.db())).await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `-`
    let (rows, sql) = capture(User::query().select(User::id.raw() - 2_i64).all(cx.db())).await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `&`
    let (rows, sql) = capture(User::query().select(User::id.raw().bit_and(2)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `|`
    let (rows, sql) = capture(User::query().select(User::id.raw().bit_or(2)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().shift_left(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().shift_right(2))
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76#6", &sql);
    // SQLite has no `^` (loco-orm renders `(a | b) - (a & b)`), PostgreSQL spells
    // XOR `#` where Rails writes `^`.
    if known_gap(OracleDialect::Sqlite, "sqlite-bit-xor")
        || known_gap(OracleDialect::Postgres, "postgres-bit-xor")
    {
        return;
    }
    // `^`
    let (rows, sql) = capture(User::query().select(User::id.raw().bit_xor(2)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L76#4", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_attribute_node_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(User::id.raw() * 2_i64).all(cx.db())).await;
    rows.expect("query");
    check_sql("L39", &sql);
    let (rows, sql) = capture(User::query().select(User::id.raw() / 2_i64).all(cx.db())).await;
    rows.expect("query");
    check_sql("L39", &sql);
}
