//! R03 rows of `has_and_belongs_to_many_associations_test.rb`, `join_model_test.rb`,
//! `left_outer_join_association_test.rb`, `has_many_through_associations_test.rb` and
//! `associations_test.rb` (unit XP, D3509): the string conditions are `raw::condition`, the
//! `"table.column"` hash keys the typed joined column, and a raw select list `sql::raw_expr`.

use loco_orm::raw::condition;
use loco_orm::sql::{max, raw_expr};
use loco_orm_conformance::ar::assoc::c1::{CDevelopersProject, CProject};
use loco_orm_conformance::ar::assoc::f1::{Person as F1Person, Reader as F1Reader};
use loco_orm_conformance::ar::assoc::r3::{RAuthor, RComment};
use loco_orm_conformance::ar::assoc::t3::{
    Author as TAuthor, Category as TCategory, Developer as TDeveloper,
};
use loco_orm_conformance::oracle::{check_held, check_holds};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_join_middle_table_alias() {
    let cx = Cx::new(&["projects", "developers", "developers_projects"]).await;
    let tx = cx.tx().await;
    // `Project.includes(:developers_projects).where.not("developers_projects.joined_on": nil).to_a.size`
    let projects = CProject::query()
        .eager_load(CProject::developers_projects)
        .filter(CDevelopersProject::joined_on.is_not_null())
        .all(&tx)
        .await
        .unwrap();
    check("L693", &(projects.len() as i64));
}

#[tokio::test]
async fn associations__join_model__test_calculations_on_has_many_through_should_not_disambiguate_fields_unless_necessary(
) {
    let cx = Cx::new(&["authors", "categories", "categorizations"]).await;
    let tx = cx.tx().await;
    let david = TAuthor::find(Id::new(1), &tx).await.unwrap();
    // `authors(:david).categories.maximum("categories.id")`
    let most = david
        .related(TAuthor::categories)
        .select(max(TCategory::id))
        .first(&tx)
        .await;
    check_holds("L638", most.is_ok());
}

#[tokio::test]
async fn associations__join_model__test_belongs_to_shared_parent() {
    let cx = Cx::new(&["posts", "comments", "authors"]).await;
    let tx = cx.tx().await;
    // `Comment.all.merge!(includes: :post, where: "post_id = 1").to_a`: the posts are preloaded,
    // so comparing two comments' posts reads nothing (a loaded handle cannot send a statement).
    let comments = RComment::filter(condition("post_id = 1"))
        .with(RComment::post)
        .all(&tx)
        .await
        .unwrap();
    let first = comments[0].post().cloned();
    let second = comments[1].post().cloned();
    check_held(
        "L708",
        &["assert_no_queries"],
        first.is_some() && first == second,
    );
}

#[tokio::test]
async fn associations__left_outer_join_association__test_does_not_override_select() {
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    // `Author.select("authors.name, (..) as addr_id").left_outer_joins(:posts)`
    let authors = || {
        RAuthor::query().left_join(RAuthor::posts).select((
            raw_expr::<String>("authors.name"),
            raw_expr::<String>(
                "(authors.author_address_id || ' ' || authors.author_address_extra_id) as addr_id",
            ),
        ))
    };
    check("L115", &authors().exists(&tx).await.unwrap());
    // `assert_respond_to authors.first, :addr_id`: the second select value is read.
    let first = authors().first(&tx).await;
    check_held(
        "L116",
        &["assert_respond_to"],
        first.is_ok_and(|row| row.is_some()),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preloading_empty_through_association_via_joins(
) {
    let cx = Cx::new(&["people", "readers", "posts"]).await;
    let tx = cx.tx().await;
    // `Person.create!(first_name: "Gaga")`: a person no reader names. Rails' run gave it an id
    // past every id earlier tests had used; the fixture reader `bob_welcome` names person 4,
    // which the people fixtures do not have, so the new id here is taken past every reader's.
    let past = F1Reader::query()
        .select(max(F1Reader::person_id))
        .first(&tx)
        .await
        .unwrap()
        .flatten()
        .map_or(0, |id| id.into_inner());
    let gaga = F1Person::new()
        .id(Id::new(past + 100))
        .first_name("Gaga")
        .create(&tx)
        .await
        .unwrap();
    // `Person.where(id:).where("readers.id = 1 or 1=1").references(:readers).includes(:posts)`
    let person = F1Person::filter(F1Person::id.eq(gaga.id))
        .eager_load(F1Person::posts)
        .filter(condition("readers.id = 1 or 1=1"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_predicate person.posts, :loaded?`: `posts()` exists only on the eager-loaded row.
    check(
        "L1307",
        &serde_json::json!({ "__relation": "Post", "records": person.posts().ser() }),
    );
}

#[tokio::test]
async fn associations__test_scoped_allows_conditions() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let david = TDeveloper::find(Id::new(1), &tx).await.unwrap();
    // `developers(:david).projects.merge(where: "foo").to_sql.include?("foo")`
    let sql = david
        .related(TDeveloper::projects)
        .filter(condition("foo"))
        .to_sql(cx.db().dialect())
        .unwrap();
    check("L622", &sql.contains("foo"));
}
