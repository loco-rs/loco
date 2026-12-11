//! `readonly_test.rb`: the rows once ruled n/a(R03) because they scope or join with a string (unit XC, D2223).
//! Whether a record is readonly is its type: a plain record is writable, `.readonly()` rows are `Readonly<T>` and
//! `.readonly().writable()` is Rails `readonly(false)`. `joins("  ")` / `joins(", projects")` are `join_sql`.
use loco_orm::Readonly;
use loco_orm_conformance::ar::assoc::t3::Post;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::prelude::*;

/// Rails `readonly?`.
trait IsReadonly {
    fn readonly(&self) -> bool;
}

impl IsReadonly for Developer {
    fn readonly(&self) -> bool {
        false
    }
}
impl IsReadonly for Readonly<Developer> {
    fn readonly(&self) -> bool {
        true
    }
}
impl IsReadonly for Post {
    fn readonly(&self) -> bool {
        false
    }
}
impl IsReadonly for Readonly<Post> {
    fn readonly(&self) -> bool {
        true
    }
}

const FIXTURES: &[&str] = &["developers", "projects", "developers_projects", "authors", "author_addresses", "posts", "comments"];

#[tokio::test]
async fn readonly__test_find_with_joins_option_does_not_imply_readonly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for join in ["  ", ", projects"] {
        for d in Developer::query().join_sql(join).all(&tx).await.unwrap() {
            check(if join == "  " { "L90" } else { "L93" }, &!d.readonly());
        }
        let rows = Developer::query().join_sql(join).readonly().all(&tx).await.unwrap();
        for d in rows {
            check(if join == "  " { "L91" } else { "L94" }, &d.readonly());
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
        ("L130", Post::query().join_sql("   ")),
        ("L136", Post::query().join_sql(", developers")),
    ];
    for (key, scope) in scopes {
        let plain = scope.clone().find(1_i64, &tx).await.unwrap();
        check(key, &!plain.readonly());
        let readonly = scope.clone().readonly().find(1_i64, &tx).await.unwrap();
        check(&key.replace("L124", "L125").replace("L130", "L131").replace("L136", "L137"), &readonly.readonly());
        let writable = scope.readonly().writable().find(1_i64, &tx).await.unwrap();
        check(&key.replace("L124", "L126").replace("L130", "L132").replace("L136", "L138"), &!writable.readonly());
    }
    // `Post.readonly(true).scoping`: the scope itself is readonly.
    let scope = Post::query().readonly();
    check("L142", &scope.find(1_i64, &tx).await.unwrap().readonly());
    let again = Post::query().readonly().find(1_i64, &tx).await.unwrap();
    check("L143", &again.readonly());
    let writable = Post::query().readonly().writable().find(1_i64, &tx).await.unwrap();
    check("L144", &!writable.readonly());
}
