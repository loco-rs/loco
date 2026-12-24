//! `associations/has_and_belongs_to_many_associations_test.rb` rows taken over in the sprint (unit XN, D1970): a new record's
//! collection (`Graph` with `habtm`), and `build` on a collection (`Collection::build`, `save_built`).
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::h1::{Developer, Project};
use loco_orm_conformance::oracle::{check_held, check_holds};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

const FIXTURES: &[&str] = &["developers", "projects", "developers_projects"];

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_adding_before_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let no_of_devels = Developer::query().count().on(&tx).await.unwrap();
    let no_of_projects = Project::query().count().on(&tx).await.unwrap();
    let one = Project::find(1).on(&tx).await.unwrap();
    // `aredridel.projects.concat([Project.find(1), Project.new("name" => "Projekt")])`: nothing is stored yet.
    let graph = Graph::create(Developer::new().set(Developer::name, "Aredridel"))
        .habtm(Developer::projects, Graph::of(&one))
        .habtm(
            Developer::projects,
            Project::new().set(Project::name, "Projekt"),
        );
    check_held(
        "L256",
        &["refute_predicate"],
        Developer::query().count().on(&tx).await.unwrap() == no_of_devels,
    );
    check_held(
        "L257",
        &["refute_predicate"],
        Project::query().count().on(&tx).await.unwrap() == no_of_projects,
    );
    let saved = graph.save().on(&tx).await;
    check_held("L258", &["assert"], saved.is_ok());
    let aredridel = saved.unwrap();
    check_held(
        "L259",
        &["assert_predicate"],
        Developer::query().count().on(&tx).await.unwrap() == no_of_devels + 1,
    );
    check("L260", &(Developer::query().count().on(&tx).await.unwrap()));
    check("L261", &(Project::query().count().on(&tx).await.unwrap()));
    let size = aredridel
        .related(Developer::projects)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L262", &size);
    check("L263", &size);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_replace_on_new_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    let matz = Graph::create(Developer::new().set(Developer::name, "Matz"))
        .habtm(Developer::projects, Graph::of(&action_controller))
        .habtm(
            Developer::projects,
            Project::new().set(Project::name, "ActionWebSearch"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L635",
        &matz
            .related(Developer::projects)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

macro_rules! build_row {
    ($name:ident, $keys:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            let devel = Developer::find(1).on(&tx).await.unwrap();
            let projects = devel.assoc(Developer::projects).collection();
            let before = Project::query().count().on(&tx).await.unwrap();
            let (built, sql) = capture(async {
                devel
                    .assoc(Developer::projects)
                    .build_added(Project::new().set(Project::name, "Projekt"))
                    .unwrap()
            })
            .await;
            let k: [&str; 7] = $keys;
            check_held(k[0], &["assert_queries_count"], sql.statements.is_empty());
            check_held(k[1], &["refute_predicate"], !projects.loaded());
            // The shape is not a stored row.
            check_held(
                k[3],
                &["refute_predicate"],
                Project::query().count().on(&tx).await.unwrap() == before,
            );
            let project = built.create().on(&tx).await.unwrap();
            devel
                .assoc(Developer::projects)
                .push(&project)
                .on(&tx)
                .await
                .unwrap();
            check_held(
                k[4],
                &["assert_predicate"],
                Project::query().count().on(&tx).await.unwrap() == before + 1,
            );
            let stored = devel
                .related(Developer::projects)
                .order(Project::id)
                .all()
                .on(&tx)
                .await
                .unwrap();
            check(k[5], &stored.last());
            check(k[6], &stored.last());
        }
    };
}

build_row!(
    associations__has_and_belongs_to_many_associations__test_build,
    ["L305", "L306", "L308", "L311", "L313", "L314", "L315"]
);
build_row!(
    associations__has_and_belongs_to_many_associations__test_new_aliased_to_build,
    ["L321", "L322", "L324", "L327", "L329", "L330", "L331"]
);

// ---- `DeveloperWithSymbolsForKeys` / `ProjectWithSymbolsForKeys` (keys given as symbols are typed columns here) ----

#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: SymProject, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct SymDeveloper {
    pub id: Id<SymDeveloper>,
    pub name: Option<String>,
}

#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: SymDeveloper, join_table = "developers_projects", foreign_key = "project_id", association_foreign_key = "developer_id")]
pub struct SymProject {
    pub id: Id<SymProject>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_symbols_as_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `project.developers << developer; project.save!` on two new records.
    let project = Graph::create(SymProject::new().set(SymProject::name, "Rails Testing"))
        .habtm(
            SymProject::developers,
            SymDeveloper::new().set(SymDeveloper::name, "David"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L803",
        &project
            .related(SymProject::developers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let developer = project
        .related(SymProject::developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L804",
        &developer
            .related(SymDeveloper::projects)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_redefine_habtm() {
    use loco_orm_conformance::ar::assoc::h1::SpecialProject;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `child = SubDeveloper.new(name: "Aredridel"); child.special_projects << SpecialProject.new(..); child.save`
    let saved = Graph::create(Developer::new().set(Developer::name, "Aredridel"))
        .habtm(
            Developer::special_projects,
            SpecialProject::new().set(SpecialProject::name, "Special Project"),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L914", &["assert"], saved.is_ok());
}

/// `Project` with `has_and_belongs_to_many :developers, -> { order "developers.name desc, developers.id desc" }`: one text.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: SymDeveloper, join_table = "developers_projects", foreign_key = "project_id", association_foreign_key = "developer_id",
    scope = |q| q.order(loco_orm::sql::raw_expr::<i64>("developers.name desc, developers.id desc")))]
pub struct OrdProject {
    pub id: Id<OrdProject>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_should_append_to_association_order(
) {
    use loco_orm::sql::raw_expr;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = OrdProject::find(1).on(&tx).await.unwrap();
    // `projects(:active_record).developers.order("projects.id")`: the association's own order, then the one asked for.
    let ordered = active_record
        .related(OrdProject::developers)
        .order(raw_expr::<i64>("projects.id"));
    check("L584", &ordered.order_values(tx.dialect()).unwrap());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_build_by_new_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.new(name: "Marcel", salary: 75000)` with two projects built on it, then saved.
    let marcel = Graph::create(
        Developer::new()
            .set(Developer::name, "Marcel")
            .set(Developer::salary, 75000),
    )
    .habtm(
        Developer::projects,
        Project::new().set(Project::name, "Make bed"),
    )
    .habtm(
        Developer::projects,
        Project::new().set(Project::name, "Lie in it"),
    )
    .save()
    .on(&tx)
    .await
    .unwrap();
    let projects = marcel
        .related(Developer::projects)
        .order(Project::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held("L341", &["assert_predicate"], !projects.is_empty());
    check("L343", &projects.last());
    let found = Developer::filter(Developer::name.eq("Marcel"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L344",
        &found
            .related(Developer::projects)
            .order(Project::id)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .last(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_collection_size_from_build()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let devel = Developer::new()
        .set(Developer::name, "Fred Wu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let grimetime = Project::new()
        .set(Project::name, "Grimetime")
        .create()
        .on(&tx)
        .await
        .unwrap();
    devel
        .assoc(Developer::projects)
        .push(&grimetime)
        .on(&tx)
        .await
        .unwrap();
    // `devel.projects.build`: a new record in the target, counted with the stored one.
    let mut projects = devel.assoc(Developer::projects).collection();
    projects.build(Project::new());
    check(
        "L290",
        &i64::try_from(projects.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_saving_multiple_relationships(
) {
    use crate::common::relation;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Four developers, created last to first; two of them go through `developer_ids=`, two through the second relation's ids.
    let mut developers = Vec::new();
    for i in (0..4).rev() {
        developers.push(
            Developer::new()
                .set(Developer::name, format!("JME {i}"))
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let new_project = Graph::create(Project::new().set(Project::name, "Grimetime"))
        .set_ids(Project::developers, [developers[0].id, developers[1].id])
        .habtm(Project::non_unique_developers, Graph::of(&developers[2]))
        .habtm(Project::non_unique_developers, Graph::of(&developers[3]));
    let saved = new_project.save().on(&tx).await;
    check_held("L273", &["assert"], saved.is_ok());
    let project = saved.unwrap();
    check(
        "L276",
        &project
            .related(Project::developers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let listed = project
        .related(Project::developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L277", &relation("Developer", &Ok(listed)));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_include_method_in_has_and_belongs_to_many_association_should_return_true_for_instance_added_with_build(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `project = Project.new; developer = project.developers.build; project.developers.include?(developer)`
    let graph = Graph::create(Project::new()).habtm(Project::developers, Developer::new());
    let drafts = crate::common::drafts_of(
        &graph.targets(Project::developers),
        &Developer::query().build(Developer::new()),
        &tx,
    )
    .await;
    loco_orm_conformance::oracle::check_member("L842", &drafts);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_associations_on_new_records_use_null_relations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.new.projects`: a relation of a record that is not stored reads nothing and sends no query.
    let (rows, sql) = Box::pin(capture(async {
        let projects = Developer::new().related(Developer::projects);
        let all = projects.all().on(&tx).await.unwrap();
        let count = Developer::new()
            .related(Developer::projects)
            .count()
            .on(&tx)
            .await
            .unwrap();
        (all.len(), count)
    }))
    .await;
    let sent = sql.statements.len();
    check("L857", &(rows == (0, 0)).then_some(sent));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_new_with_values_in_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = Developer::filter(Developer::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let david = Developer::filter(Developer::name.eq("David"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `project.developers << jamis; project.save!`, and the project's `after_create` adds David. A model's hooks hold no
    // connection here, so the second link is written with the first, in the one save.
    let project = Graph::create(Project::new().set(Project::name, "Cooking with Bertie"))
        .habtm(Project::developers, Graph::of(&jamis))
        .habtm(Project::developers, Graph::of(&david))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let members = project
        .related(Project::developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let members: Vec<_> = members
        .iter()
        .map(loco_orm_conformance::ser::record)
        .collect();
    loco_orm_conformance::oracle::check_member("L600", &members);
    loco_orm_conformance::oracle::check_member("L601", &members);
}
