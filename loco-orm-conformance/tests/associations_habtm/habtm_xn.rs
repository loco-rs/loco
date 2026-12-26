//! `associations/has_and_belongs_to_many_associations_test.rb` rows taken over in the sprint (unit XN, D1970): a new record's
//! collection (`Graph` with `habtm`), and `build` on a collection (`Collection::build`, `save_built`).
use loco_orm::write::Entry;
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::h1::{Developer, Project};
use loco_orm_conformance::oracle::{check_held, known_gap, Dialect as TestDialect};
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
            let mut projects = devel.assoc(Developer::projects).collection();
            let stored_before = Project::query().count().on(&tx).await.unwrap();
            let k: [&str; 8] = $keys;
            let (proj, sql) = capture(async {
                projects
                    .build(Project::new().set(Project::name, "Projekt"))
                    .clone()
            })
            .await;
            check(k[0], &sql.statements.len());
            check(k[1], &!projects.loaded());

            // `last` is the new project: the only one built, unsaved, with its name.
            let last = projects.last_entry().on(&tx).await.unwrap().unwrap();
            let Entry::Built(last) = last else {
                panic!("the last project of the collection is a stored row")
            };
            check_held(
                k[2],
                &["assert_equal"],
                last.get(Project::name) == proj.get(Project::name)
                    && proj.get(Project::name) == Some("Projekt".to_owned()),
            );
            check(k[3], &projects.loaded());
            // `refute_predicate proj, :persisted?`: it waits in the collection and no row was written.
            check(
                k[4],
                &(projects.built().len() == 1
                    && Project::query().count().on(&tx).await.unwrap() == stored_before),
            );

            // `devel.save` saves the new records of the collection.
            projects.save_built().on(&tx).await.unwrap();
            check(
                k[5],
                &(projects.built().is_empty()
                    && Project::query().count().on(&tx).await.unwrap() == stored_before + 1),
            );
            check(
                k[6],
                &projects
                    .last_entry()
                    .on(&tx)
                    .await
                    .unwrap()
                    .unwrap()
                    .stored(),
            );
            // `Developer.find(1).projects.sort_by(&:id).last`.
            let found = Developer::find(1).on(&tx).await.unwrap();
            let mut all = found
                .related(Developer::projects)
                .all()
                .on(&tx)
                .await
                .unwrap();
            all.sort_by_key(|project| project.id);
            check(k[7], &all.last());
        }
    };
}

build_row!(
    associations__has_and_belongs_to_many_associations__test_build,
    ["L305", "L306", "L308", "L309", "L311", "L313", "L314", "L315"]
);
build_row!(
    associations__has_and_belongs_to_many_associations__test_new_aliased_to_build,
    ["L321", "L322", "L324", "L325", "L327", "L329", "L330", "L331"]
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
    let newest = SymDeveloper::query()
        .order(SymDeveloper::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let developers = project
        .related(SymProject::developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L803", &developers.len());
    let projects = newest
        .related(SymDeveloper::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L804", &projects.len());
    // The developer the save created, and the project that was saved.
    check_held(
        "L805",
        &["assert_equal"],
        developers[0].id == newest.id && developers[0].name.as_deref() == Some("David"),
    );
    check_held(
        "L806",
        &["assert_equal"],
        projects[0].id == project.id && projects[0].name.as_deref() == Some("Rails Testing"),
    );
}

/// `SubDeveloper` (`developer.rb`): `special_projects` again, with the two keys of the join table the other way round.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(special_projects: loco_orm_conformance::ar::assoc::h1::SpecialProject, join_table = "developers_projects",
    foreign_key = "project_id", association_foreign_key = "developer_id")]
pub struct SubDeveloper {
    pub id: Id<SubDeveloper>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_redefine_habtm() {
    use loco_orm_conformance::ar::assoc::h1::SpecialProject;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `child = SubDeveloper.new(name: "Aredridel"); child.special_projects << SpecialProject.new(..); child.save`
    let saved = Graph::create(SubDeveloper::new().set(SubDeveloper::name, "Aredridel"))
        .habtm(
            SubDeveloper::special_projects,
            SpecialProject::new().set(SpecialProject::name, "Special Project"),
        )
        .save()
        .on(&tx)
        .await;
    check("L914", &saved.is_ok());
    // The redefined keys are the ones written: the child's id is in `project_id`.
    let child = saved.unwrap();
    let written = loco_orm::raw::query::<(i64,)>(&format!(
        "SELECT count(*) FROM developers_projects WHERE project_id = {}",
        child.id.get()
    ))
    .one()
    .on(&tx)
    .await
    .unwrap();
    let project = child
        .related(SubDeveloper::special_projects)
        .first()
        .on(&tx)
        .await
        .unwrap();
    if written.0 != 1 || project.and_then(|p| p.name).as_deref() != Some("Special Project") {
        panic!("the join row was not written with the redefined keys");
    }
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
    let marcel = || {
        Developer::new()
            .set(Developer::name, "Marcel")
            .set(Developer::salary, 75000)
    };
    let devel = Graph::create(marcel())
        .habtm(
            Developer::projects,
            Project::new().set(Project::name, "Make bed"),
        )
        .habtm(
            Developer::projects,
            Project::new().set(Project::name, "Lie in it"),
        );
    let stored_before = Project::query().count().on(&tx).await.unwrap();
    {
        let targets = devel.targets(Developer::projects);
        let last = targets.last().unwrap();
        check_held(
            "L338",
            &["assert_equal"],
            targets.len() == 2 && last.get(Project::name) == Some("Lie in it".to_owned()),
        );
        check("L339", &last.new_record());
    }
    let marcel = devel.save().on(&tx).await.unwrap();
    // `persisted?`: both are rows now.
    let found = Developer::filter(Developer::name.eq("Marcel"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L341",
        &found.as_ref().is_some_and(|found| found.id == marcel.id),
    );
    let found = found.unwrap();
    let mut projects = marcel
        .related(Developer::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    projects.sort_by_key(|project| project.id);
    check(
        "L342",
        &(Project::query().count().on(&tx).await.unwrap() == stored_before + 2
            && projects.last().and_then(|p| p.name.as_deref()) == Some("Lie in it")),
    );
    check("L343", &projects.last());
    let mut projects = found
        .related(Developer::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    projects.sort_by_key(|project| project.id);
    check("L344", &projects.last());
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
    // Four developers, created last to first; two go through `developer_ids=`, two through the ids of a second
    // relation over the same join table (`developers_with_callback_ids=`).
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
        .set_ids(
            Project::non_unique_developers,
            [developers[2].id, developers[3].id],
        );
    let saved = new_project.save().on(&tx).await;
    check("L273", &saved.is_ok());
    let project = saved.unwrap().reload().on(&tx).await.unwrap();
    // The second list deletes the join rows the first one wrote: two developers are left of four.
    if known_gap(TestDialect::Sqlite, "graph-set-ids-same-join-table")
        || known_gap(TestDialect::Postgres, "graph-set-ids-same-join-table")
    {
        return;
    }
    let listed = project
        .related(Project::developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L276", &listed.len());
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
    // Rails asks for a `title`, which `projects` does not have: nothing is sent, so nothing notices.
    let projects = || Developer::new().related(Developer::projects);
    let (held, sql) = Box::pin(capture(async {
        let all = projects().all().on(&tx).await.unwrap();
        let named = projects()
            .filter(Project::name.eq("omg"))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let names: Vec<Option<String>> = projects().pluck(Project::name).on(&tx).await.unwrap();
        let count = projects().count().on(&tx).await.unwrap();
        (all.is_empty(), named.is_empty(), names, count)
    }))
    .await;
    check("L857", &sql.statements.len());
    let (all, named, names, count) = held;
    check_held("L857/0:assert_equal", &["assert_equal"], all);
    check_held("L857/2:assert_equal", &["assert_equal"], named);
    check("L857/4:assert_equal", &names);
    check("L857/6:assert_equal", &count);
}

/// `ProjectWithAfterCreateHook` (`has_and_belongs_to_many_associations_test.rb`): `after_create :add_david`, which is
/// `david = DeveloperForProjectWithAfterCreateHook.find_by_name("David"); david.projects << self`.
#[model(table_name = "projects", callbacks)]
#[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects", foreign_key = "project_id",
    association_foreign_key = "developer_id")]
pub struct ProjectWithAfterCreateHook {
    pub id: Id<ProjectWithAfterCreateHook>,
    pub name: Option<String>,
}

/// `DeveloperForProjectWithAfterCreateHook`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: ProjectWithAfterCreateHook, join_table = "developers_projects",
    foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct DeveloperForProjectWithAfterCreateHook {
    pub id: Id<DeveloperForProjectWithAfterCreateHook>,
    pub name: Option<String>,
}

impl Callbacks for ProjectWithAfterCreateHook {
    async fn after_write_in<E: Primary + loco_orm::Lockable>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Create {
            let david = DeveloperForProjectWithAfterCreateHook::filter(
                DeveloperForProjectWithAfterCreateHook::name.eq("David"),
            )
            .first()
            .await?
            .unwrap();
            david
                .assoc(DeveloperForProjectWithAfterCreateHook::projects)
                .push(self)
                .await?;
        }
        Ok(())
    }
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
    // `project.developers << jamis; project.save!`: the hook adds David while the project is saved. The hook's own
    // statements run on the database in scope, here the test's transaction.
    let project = tx
        .scope(async {
            Graph::create(
                ProjectWithAfterCreateHook::new()
                    .set(ProjectWithAfterCreateHook::name, "Cooking with Bertie"),
            )
            .habtm(ProjectWithAfterCreateHook::developers, Graph::of(&jamis))
            .save()
            .await
        })
        .await
        .unwrap();
    let project = project.reload().on(&tx).await.unwrap();
    let developers = project
        .assoc(ProjectWithAfterCreateHook::developers)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check_held("L600", &["assert_includes"], developers.contains(&jamis));
    check_held("L601", &["assert_includes"], developers.contains(&david));
}
