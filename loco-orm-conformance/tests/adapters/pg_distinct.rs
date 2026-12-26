//! `adapters/postgresql/postgresql_adapter_test.rb`, the `columns_for_distinct` rows (unit XN,
//! D3300): `loco_orm::pg::columns_for_distinct`. Rails' `with_arel_order` passes an Arel
//! node: `columns_for_distinct_by`.
use loco_orm::pg::{columns_for_distinct, columns_for_distinct_by};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_zero_orders() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L528", &columns_for_distinct("posts.id", &[]));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_one_order() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L533",
        &columns_for_distinct("posts.id", &["posts.created_at desc"]),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_few_orders() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L538",
        &columns_for_distinct("posts.id", &["posts.created_at desc", "posts.position asc"]),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_with_case() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L543",
        &columns_for_distinct(
            "posts.id",
            &["CASE WHEN author.is_active THEN UPPER(author.name) ELSE UPPER(author.email) END"],
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_blank_not_nil_orders()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L551",
        &columns_for_distinct("posts.id", &["posts.created_at desc", "", "   "]),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_with_arel_order() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L559",
        &columns_for_distinct_by::<Post, _>(
            "posts.id",
            loco_orm::sql::raw_expr::<String>("posts.created_at").desc(),
        )
        .unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_with_nulls() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L566",
        &columns_for_distinct("posts.title", &["posts.updater_id desc nulls first"]),
    );
    check(
        "L567",
        &columns_for_distinct("posts.title", &["posts.updater_id desc nulls last"]),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_columns_for_distinct_without_order_specifiers(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L571",
        &columns_for_distinct("posts.title", &["posts.updater_id"]),
    );
    check(
        "L574",
        &columns_for_distinct("posts.title", &["posts.updater_id nulls last"]),
    );
    check(
        "L577",
        &columns_for_distinct("posts.title", &["posts.updater_id nulls first"]),
    );
}
