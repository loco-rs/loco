//! `readonly_test.rb`: the rows once ruled n/a(R03) because they scope or join with a string (unit XC, D2223).
//! Whether a record is readonly is its type: a plain record is writable, `.readonly()` rows are `Readonly<T>` and
//! `.readonly().writable()` is Rails `readonly(false)`. `joins("  ")` / `joins(", projects")` are `joins_sql`.
use loco_orm::Readonly;
use loco_orm_conformance::ar::assoc::t3::Post;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::prelude::*;

/// Rails `readonly?`.
trait IsReadonly {
    fn is_readonly(&self) -> bool;
}

impl IsReadonly for Developer {
    fn is_readonly(&self) -> bool {
        false
    }
}
impl IsReadonly for Readonly<Developer> {
    fn is_readonly(&self) -> bool {
        true
    }
}
impl IsReadonly for Post {
    fn is_readonly(&self) -> bool {
        false
    }
}
impl IsReadonly for Readonly<Post> {
    fn is_readonly(&self) -> bool {
        true
    }
}

const FIXTURES: &[&str] = &[
    "developers",
    "projects",
    "developers_projects",
    "authors",
    "author_addresses",
    "posts",
    "comments",
];

#[tokio::test]
async fn readonly__test_find_with_joins_option_does_not_imply_readonly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for join in ["  ", ", projects"] {
        for d in Developer::query()
            .joins_sql(join)
            .all()
            .on(&tx)
            .await
            .unwrap()
        {
            check(if join == "  " { "L90" } else { "L93" }, &d.is_readonly());
        }
        let rows = Developer::query()
            .joins_sql(join)
            .readonly()
            .all()
            .on(&tx)
            .await
            .unwrap();
        for d in rows {
            check(if join == "  " { "L91" } else { "L94" }, &d.is_readonly());
        }
    }
}

#[tokio::test]
async fn readonly__test_readonly_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Each scope is the base query (`where("1=1")`, blank joins, a comma join, `readonly(true)`); `find(1)` reads one record.
    let scopes = [
        ("L124", Post::filter(loco_orm::raw::condition("1=1"))),
        ("L130", Post::query().joins_sql("   ")),
        ("L136", Post::query().joins_sql(", developers")),
    ];
    for (key, scope) in scopes {
        let plain = scope.clone().find(1_i64).on(&tx).await.unwrap();
        check(key, &!plain.is_readonly());
        let readonly = scope.clone().readonly().find(1_i64).on(&tx).await.unwrap();
        check(
            &key.replace("L124", "L125")
                .replace("L130", "L131")
                .replace("L136", "L137"),
            &readonly.is_readonly(),
        );
        let writable = scope
            .readonly()
            .writable()
            .find(1_i64)
            .on(&tx)
            .await
            .unwrap();
        check(
            &key.replace("L124", "L126")
                .replace("L130", "L132")
                .replace("L136", "L138"),
            &!writable.is_readonly(),
        );
    }
    // `Post.readonly(true).scoping`: a `ReadonlyQuery` has no `scoping`, so the block reads the relation itself and
    // that a `Scoped` hands the mark on is not checked.
    let scope = Post::query().readonly();
    check(
        "L142",
        &scope.find(1_i64).on(&tx).await.unwrap().is_readonly(),
    );
    let again = Post::query().readonly().find(1_i64).on(&tx).await.unwrap();
    check("L143", &again.is_readonly());
    let writable = Post::query()
        .readonly()
        .writable()
        .find(1_i64)
        .on(&tx)
        .await
        .unwrap();
    check("L144", &!writable.is_readonly());
}
