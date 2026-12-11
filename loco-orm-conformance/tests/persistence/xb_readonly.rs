//! `readonly_test.rb` rows that join with SQL text (unit XB, sprint): a join written as text does not
//! make the rows readonly (Rails <= 4 did); `readonly` and `readonly(false)` still say what they say.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::f1::Post;
use loco_orm_conformance::ar::rq::expect_eq;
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

// ---- persistence_test.rb: `update` that keeps going (unit XB, sprint) ----------------------------

#[tokio::test]
async fn persistence__test_returns_object_even_if_validations_failed() {
    use loco_orm_conformance::ar::ValidDeveloper;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.update(salary: 1_000_000)`: every row is tried, a failing validation does not stop
    // the run, and the rows come back as they were found.
    let all = ValidDeveloper::query()
        .order_by(ValidDeveloper::id)
        .all(&tx)
        .await
        .unwrap();
    let tried = ValidDeveloper::query()
        .order_by(ValidDeveloper::id)
        .try_update_each(&tx, |c| c.salary(Some(1_000_000)))
        .await
        .unwrap();
    let returned: Vec<ValidDeveloper> = tried.iter().map(|(d, _)| d.clone()).collect();
    // Every row is in the answer, and every write was refused by the range rule.
    check("L198", &returned);
    expect_eq("every row answered", &all.len(), &returned.len());
    expect_eq(
        "every write refused",
        &tried.iter().all(|(_, outcome)| outcome.is_err()),
        &true,
    );
}

// ---- secure_token_test.rb (unit XB, sprint) -------------------------------------------------------

#[tokio::test]
async fn secure_token__test_generating_token_on_initialize_is_skipped_if_column_was_not_selected() {
    use loco_orm_conformance::ar::rr::RrInitUser;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `model.create!`, then `model.select(:id).last` must not raise: a read that leaves the
    // token column out does not try to generate one.
    RrInitUser::new().create(&tx).await.unwrap();
    let last = RrInitUser::query()
        .select(RrInitUser::id)
        .order_by(RrInitUser::id.desc())
        .first(&tx)
        .await;
    loco_orm_conformance::oracle::check_held(
        "L57",
        &["assert_nothing_raised"],
        matches!(last, Ok(Some(_))),
    );
}

// ---- persistence_test.rb: a model with no key (unit XB, sprint) ---------------------------------------

/// `Class.new(ActiveRecord::Base) { self.table_name = "developers_projects" }`.
#[model(table = "developers_projects", key = none)]
pub struct KeylessLink {
    pub developer_id: i32,
    pub project_id: i32,
}

#[tokio::test]
async fn persistence__test_query_constraints_list_is_nil_if_primary_key_is_nil() {
    use loco_orm::migrate::reflect::Reflect;
    let cx = Cx::new(&["developers_projects"]).await;
    let tx = cx.tx().await;
    // `assert_nil klass.primary_key`: the table has none.
    let key = tx
        .schema()
        .primary_key("developers_projects")
        .await
        .unwrap();
    check("L1755", &key.first().cloned());
    // `assert_nil klass.query_constraints_list`
    check(
        "L1756",
        &<KeylessLink as loco_orm::Model>::declared_query_constraints(),
    );
}
