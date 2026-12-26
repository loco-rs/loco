//! `arel/attributes/math_test.rb`: aggregates and attributes under `*` and `/`.
//! Each test compiles the product, then the quotient, on one line (`L25`, `L25`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__math__test_maximum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id) * two())
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L25", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id) / two())
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L25", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_count_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) * 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) / 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_minimum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id) * two())
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L32", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id) / two())
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L32", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_count_should_be_compatible_with_math_operator_2() {
    if known_gap(OracleDialect::Sqlite, "arel-caret")
        || known_gap(OracleDialect::Postgres, "arel-caret")
    {
        return;
    }
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) + 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) - 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).bit_and(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).bit_or(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).shift_left(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id).shift_right(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L55#6", &sql);
    // Left out: `^` (`L..#4`). Arel writes `a ^ 2` on every dialect; PostgreSQL reads
    // that as a power and SQLite does not parse it. `bit_xor` is XOR on both
    // (`#`, and `(a | b) - (a & b)`), so the two texts are not the same statement:
    // an intentional divergence (R17, D79.10), not an equivalence.
}

#[tokio::test]
async fn arel__attributes__math__test_maximum_should_be_compatible_with_math_operator_2() {
    if known_gap(OracleDialect::Sqlite, "arel-caret")
        || known_gap(OracleDialect::Postgres, "arel-caret")
    {
        return;
    }
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()) + 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()) - 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).bit_and(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).bit_or(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).shift_left(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(max(User::id.raw()).shift_right(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L62#6", &sql);
    // Left out: `^` (`L..#4`). Arel writes `a ^ 2` on every dialect; PostgreSQL reads
    // that as a power and SQLite does not parse it. `bit_xor` is XOR on both
    // (`#`, and `(a | b) - (a & b)`), so the two texts are not the same statement:
    // an intentional divergence (R17, D79.10), not an equivalence.
}

#[tokio::test]
async fn arel__attributes__math__test_minimum_should_be_compatible_with_math_operator_2() {
    if known_gap(OracleDialect::Sqlite, "arel-caret")
        || known_gap(OracleDialect::Postgres, "arel-caret")
    {
        return;
    }
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()) + 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()) - 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).bit_and(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).bit_or(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).shift_left(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(min(User::id.raw()).shift_right(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L69#6", &sql);
    // Left out: `^` (`L..#4`). Arel writes `a ^ 2` on every dialect; PostgreSQL reads
    // that as a power and SQLite does not parse it. `bit_xor` is XOR on both
    // (`#`, and `(a | b) - (a & b)`), so the two texts are not the same statement:
    // an intentional divergence (R17, D79.10), not an equivalence.
}

#[tokio::test]
async fn arel__attributes__math__test_attribute_node_should_be_compatible_with_math_operator_2() {
    if known_gap(OracleDialect::Sqlite, "arel-caret")
        || known_gap(OracleDialect::Postgres, "arel-caret")
    {
        return;
    }
    let cx = Cx::arel().await;
    // `+`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw() + 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `-`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw() - 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `&`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().bit_and(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `|`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().bit_or(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76", &sql);
    // `<<`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().shift_left(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76#5", &sql);
    // `>>`
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw().shift_right(2))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L76#6", &sql);
    // Left out: `^` (`L..#4`). Arel writes `a ^ 2` on every dialect; PostgreSQL reads
    // that as a power and SQLite does not parse it. `bit_xor` is XOR on both
    // (`#`, and `(a | b) - (a & b)`), so the two texts are not the same statement:
    // an intentional divergence (R17, D79.10), not an equivalence.
}

#[tokio::test]
async fn arel__attributes__math__test_attribute_node_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw() * 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L39", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(User::id.raw() / 2_i64)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L39", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_average_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let q = User::query().select(avg(User::id.raw()) * 2.0);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L11", &sql);
    let q = User::query().select(avg(User::id.raw()) / 2.0);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L11", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_average_should_be_compatible_with_math_operator_2() {
    if known_gap(OracleDialect::Sqlite, "average-bitwise")
        || known_gap(OracleDialect::Postgres, "average-bitwise")
    {
        return;
    }
    let cx = Cx::arel().await;
    // `+`
    let q = User::query().select(avg(User::id.raw()) + 2.0);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L48", &sql);
    // `-`
    let q = User::query().select(avg(User::id.raw()) - 2.0);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L48", &sql);
    // Left out: `&`, `|`, `^`, `<<`, `>>`. An average is a float (`f64`), and the
    // bitwise operators are defined on integer expressions only (`Bits`):
    // PostgreSQL rejects `AVG(x) & 2` itself. See D79.10.
}
