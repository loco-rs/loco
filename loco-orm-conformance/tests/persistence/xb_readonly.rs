//! `readonly_test.rb` rows that join with SQL text (unit XB, sprint): a join written as text does not
//! make the rows readonly (Rails <= 4 did); `readonly` and `readonly(false)` still say what they say.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::f1::Post;
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "developers",
    "projects",
    "developers_projects",
];

#[tokio::test]
async fn readonly__test_find_with_joins_option_does_not_imply_readonly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.joins("  ").each { |d| assert_not d.readonly? }`
    let rows = Developer::query().join_sql("  ").all(&tx).await.unwrap();
    for (at, d) in rows.iter().enumerate() {
        check(&format!("L90#{at}"), &d.readonly_p());
    }
    let rows = Developer::query()
        .join_sql("  ")
        .readonly()
        .all(&tx)
        .await
        .unwrap();
    for (at, d) in rows.iter().enumerate() {
        check(&format!("L91#{at}"), &d.readonly_p());
    }
    // `Developer.joins(", projects")`
    let rows = Developer::query()
        .join_sql(", projects")
        .all(&tx)
        .await
        .unwrap();
    for (at, d) in rows.iter().enumerate() {
        check(&format!("L93#{at}"), &d.readonly_p());
    }
    let rows = Developer::query()
        .join_sql(", projects")
        .readonly()
        .all(&tx)
        .await
        .unwrap();
    for (at, d) in rows.iter().enumerate() {
        check(&format!("L94#{at}"), &d.readonly_p());
    }
}

#[tokio::test]
async fn readonly__test_readonly_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = || Id::<Post>::new(1);
    // `Post.where("1=1").scoping { .. }`: the scope is the query; `Post.find` is `scope.find`.
    let base = || Post::query();
    check("L124", &!base().find(id(), &tx).await.unwrap().readonly_p());
    check(
        "L125",
        &base()
            .readonly()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    check(
        "L126",
        &!base()
            .readonly()
            .writable()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    // `Post.joins("   ").scoping { .. }`
    let blank = || Post::query().join_sql("   ");
    check(
        "L130",
        &!blank().find(id(), &tx).await.unwrap().readonly_p(),
    );
    check(
        "L131",
        &blank()
            .readonly()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    check(
        "L132",
        &!blank()
            .readonly()
            .writable()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    // `Post.joins(", developers").scoping { .. }`
    let cross = || Post::query().join_sql(", developers");
    check(
        "L136",
        &!cross().find(id(), &tx).await.unwrap().readonly_p(),
    );
    check(
        "L137",
        &cross()
            .readonly()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    check(
        "L138",
        &!cross()
            .readonly()
            .writable()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    // `Post.readonly(true).scoping { .. }`
    check(
        "L142",
        &base()
            .readonly()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    check(
        "L143",
        &base()
            .readonly()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
    check(
        "L144",
        &!base()
            .readonly()
            .writable()
            .find(id(), &tx)
            .await
            .unwrap()
            .readonly_p(),
    );
}
