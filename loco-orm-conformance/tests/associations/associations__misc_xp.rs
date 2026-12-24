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
    Author as TAuthor, Category as TCategory, Developer as TDeveloper, Project as TProject,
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
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L693", &i64::try_from(projects.len()).unwrap());
}

#[tokio::test]
async fn associations__join_model__test_calculations_on_has_many_through_should_not_disambiguate_fields_unless_necessary(
) {
    let cx = Cx::new(&["authors", "categories", "categorizations"]).await;
    let tx = cx.tx().await;
    let david = TAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    // `authors(:david).categories.maximum("categories.id")`
    let most = david
        .related(TAuthor::categories)
        .select(max(TCategory::id))
        .first()
        .on(&tx)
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
        .includes(RComment::post)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ((first, second), sql) =
        capture(async { (comments[0].post().cloned(), comments[1].post().cloned()) }).await;
    let shared = first.is_some() && first == second;
    check("L708", &shared.then_some(sql.statements.len()));
}

#[tokio::test]
async fn associations__left_outer_join_association__test_does_not_override_select() {
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    // `Author.select("authors.name, (..) as addr_id").left_outer_joins(:posts)`
    let authors = || {
        RAuthor::query().left_joins(RAuthor::posts).select((
            raw_expr::<String>("authors.name"),
            raw_expr::<String>(
                "(authors.author_address_id || ' ' || authors.author_address_extra_id) as addr_id",
            ),
        ))
    };
    check("L115", &authors().exists().on(&tx).await.unwrap());
    // `assert_respond_to authors.first, :addr_id`: the second select value is read.
    let first = authors().first().on(&tx).await;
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
        .first()
        .on(&tx)
        .await
        .unwrap()
        .flatten()
        .map_or(0, loco_orm::Id::into_inner);
    let gaga = F1Person::new()
        .set(F1Person::id, Id::new(past + 100))
        .set(F1Person::first_name, "Gaga")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Person.where(id:).where("readers.id = 1 or 1=1").references(:readers).includes(:posts)`
    let person = F1Person::filter(F1Person::id.eq(gaga.id))
        .eager_load(F1Person::posts)
        .filter(condition("readers.id = 1 or 1=1"))
        .first()
        .on(&tx)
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
    let david = TDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    // `developers(:david).projects.merge(where: "foo").to_sql.include?("foo")`
    let sql = david
        .related(TDeveloper::projects)
        .filter(condition("foo"))
        .to_sql(cx.db().dialect())
        .unwrap();
    check("L622", &sql.contains("foo"));
}

// ---- coordinator rulings on D3509 (habtm aliases and grouping, hmt partial select) ----

loco_orm::alias!(
    /// Rails' name for the second read of `developers_projects` in
    /// `Developer.includes(projects: :developers)`.
    DevelopersProjectsProjectsJoin = CDevelopersProject as "developers_projects_projects_join"
);
loco_orm::alias!(
    /// Rails' name for the second read of `developers` in the same tree.
    DevelopersProjects2 = TDeveloper as "developers_projects_2"
);

/// `Developer.includes(projects: :developers).where.not("developers_projects_projects_join.joined_on": nil)`:
/// the nested `eager_load`, then Rails' alias for the inner join table brought into scope.
macro_rules! developers_with_joined_on {
    () => {
        TDeveloper::query()
            .eager_load(TDeveloper::projects.eager_load(TProject::developers))
            .reads_alias::<DevelopersProjectsProjectsJoin>()
            .filter(
                DevelopersProjectsProjectsJoin::col(CDevelopersProject::joined_on).is_not_null(),
            )
    };
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_join_table_alias() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developers = developers_with_joined_on!().all().on(&tx).await.unwrap();
    check("L700", &i64::try_from(developers.len()).unwrap());
}

type AtRoot = loco_orm::expr::ByExpr<loco_orm::scope::Pos<5, 0>>;
type RootDeveloper10 = (
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
    AtRoot,
);

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_join_with_group() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    // `.group(...)` over every column of `developers`, `developers_projects_2` and `projects`.
    let developers = developers_with_joined_on!()
        .reads_alias::<DevelopersProjects2>()
        // The root `developers` (scope position 0): the nested eager load's `developers` is in
        // the scope too, so the root's columns name their position.
        .group_records::<_, RootDeveloper10>((
            TDeveloper::id,
            TDeveloper::name,
            TDeveloper::first_name,
            TDeveloper::salary,
            TDeveloper::firm_id,
            TDeveloper::mentor_id,
            TDeveloper::legacy_created_at,
            TDeveloper::legacy_updated_at,
            TDeveloper::legacy_created_on,
            TDeveloper::legacy_updated_on,
        ))
        .group_records((
            DevelopersProjects2::col(TDeveloper::id),
            DevelopersProjects2::col(TDeveloper::name),
            DevelopersProjects2::col(TDeveloper::first_name),
            DevelopersProjects2::col(TDeveloper::salary),
            DevelopersProjects2::col(TDeveloper::firm_id),
            DevelopersProjects2::col(TDeveloper::mentor_id),
            DevelopersProjects2::col(TDeveloper::legacy_created_at),
            DevelopersProjects2::col(TDeveloper::legacy_updated_at),
            DevelopersProjects2::col(TDeveloper::legacy_created_on),
            DevelopersProjects2::col(TDeveloper::legacy_updated_on),
        ))
        .group_records((
            TProject::id,
            TProject::name,
            TProject::type_,
            TProject::firm_id,
            TProject::mentor_id,
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L713", &i64::try_from(developers.len()).unwrap());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_select_chosen_fields_only() {
    let cx = Cx::new(&["authors", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = RAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    // `authors(:david).comments.select("comments.body").first.attributes.keys.sort`: a partial
    // record keeps its key, as nil.
    let first = david
        .related(RAuthor::comments)
        .select_partial(RComment::body)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut keys = first.attribute_names();
    keys.sort_unstable();
    check("L1203", &keys);
}
