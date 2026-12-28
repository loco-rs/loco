//! `associations/has_and_belongs_to_many_associations_test.rb`.
//!
//! `has_and_belongs_to_many` names its join table and has no join model (D101). Rails'
//! `david.projects << project` is `david.assoc(Developer::projects).push(&project)`, and
//! `david.projects.delete(project)` / `destroy(project)` is `delete(&project)` (the project row stays).
//! A test that looks at one collection before and after a write holds one `Collection`: `size` answers
//! from memory when it is loaded, `reload` reads again. `project_ids` is `ids_with_built`.
//!
//! `assert_includes` / `assert_not_empty` record the relation with its SQL text: those lines are held
//! to what they say about the rows (`check_held`).
use crate::common::relation;
use loco_orm::sql::sum;
use loco_orm::{raw, Transaction};
use loco_orm_conformance::ar::assoc::h1::{
    select_all, Country, Developer, Lesson, Parrot, Pirate, Project, Student, Treaty,
};
use loco_orm_conformance::ar::assoc::nq::{NqArticle, NqDeveloper, NqMagazine};
use loco_orm_conformance::ar::au::{AuCourse, AuProfessor};
use loco_orm_conformance::ar::js::{JsDeveloper, JsProject, JsSpecialProject};
use loco_orm_conformance::ar::ms::{MsCategory, MsDeveloper, MsPost, MsProject};
use loco_orm_conformance::oracle::{
    check_held, check_holds, check_member, check_pair_equal, known_gap, unchecked,
    Dialect as TestDialect,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::t::Tag;
use loco_orm_conformance::ser::Ser;
use loco_orm_conformance::sql::capture;

/// `fixtures :accounts, :companies, :categories, :posts, :categories_posts, :developers,
/// :projects, :developers_projects, :parrots, :pirates, :parrots_pirates, :treasures,
/// :price_estimates, :tags, :taggings, :computers` (`has_and_belongs_to_many_associations_test.rb:128`).
const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "categories",
    "posts",
    "categories_posts",
    "developers",
    "projects",
    "developers_projects",
    "parrots",
    "pirates",
    "parrots_pirates",
    "treasures",
    "price_estimates",
    "tags",
    "taggings",
    "computers",
];

const JOIN_COLUMNS: [&str; 4] = ["developer_id", "project_id", "joined_on", "access_level"];

/// `select_all("SELECT * FROM developers_projects WHERE developer_id = ..")`, as the oracle
/// records it (an empty result is the only one the tests assert).
#[allow(
    clippy::format_push_string,
    reason = "a one-off test string; test code"
)]
async fn join_rows(db: &impl Executor, developer: i64, project: Option<i64>) -> serde_json::Value {
    let mut sql = format!(
        "SELECT developer_id, project_id FROM developers_projects WHERE developer_id = {developer}"
    );
    if let Some(p) = project {
        sql.push_str(&format!(" AND project_id = {p}"));
    }
    let rows = raw::query::<(i64, i64)>(&sql).all().on(db).await.unwrap();
    select_all(
        &JOIN_COLUMNS,
        &rows
            .iter()
            .map(|(d, p)| vec![d.to_string(), p.to_string()])
            .collect::<Vec<_>>(),
    )
}

/// `setup_data_for_habtm_case`: a country `c1` and a treaty `t1`, linked.
async fn setup_data_for_habtm_case(tx: &Transaction<'_>) -> (Country, Treaty) {
    raw::execute("DELETE FROM countries_treaties")
        .run()
        .on(tx)
        .await
        .unwrap();
    let country = Country::new()
        .set(Country::country_id, "c1")
        .set(Country::name, "India")
        .create()
        .on(tx)
        .await
        .unwrap();
    let treaty = Treaty::new()
        .set(Treaty::treaty_id, "t1")
        .set(Treaty::name, "peace")
        .create()
        .on(tx)
        .await
        .unwrap();
    country
        .assoc(Country::treaties)
        .push(&treaty)
        .on(tx)
        .await
        .unwrap();
    (country, treaty)
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_should_property_quote_string_primary_keys(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_data_for_habtm_case(&tx).await;
    let record =
        raw::query::<(String, String)>("SELECT country_id, treaty_id FROM countries_treaties")
            .all()
            .on(&tx)
            .await
            .unwrap()
            .pop()
            .unwrap();
    check("L157", &record.0);
    check("L158", &record.1);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_proper_usage_of_primary_keys_and_join_table(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup_data_for_habtm_case(&tx).await;
    // `Country.primary_key` / `Treaty.primary_key`: the declared `#[primary_key]` column.
    check("L164", &<Country as Keyed>::KEY_COLUMN);
    check("L165", &<Treaty as Keyed>::KEY_COLUMN);
    let country = Country::query().first().on(&tx).await.unwrap().unwrap();
    check(
        "L168",
        &country
            .related(Country::treaties)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let projects = david.assoc(Developer::projects).collection();
    check_held(
        "L174",
        &["refute_empty"],
        !projects.empty().on(&tx).await.unwrap(),
    );
    check("L175", &projects.size().on(&tx).await.unwrap());

    let active_record = Project::find(1).on(&tx).await.unwrap();
    let developers = active_record.assoc(Project::developers).collection();
    check_held(
        "L178",
        &["refute_empty"],
        !developers.empty().on(&tx).await.unwrap(),
    );
    check("L179", &developers.size().on(&tx).await.unwrap());
    let rows = active_record.related(Project::developers).all().on(&tx);
    let rows = rows.await.unwrap();
    let rows: Vec<_> = rows
        .iter()
        .filter(|developer| developer.id == david.id)
        .map(loco_orm_conformance::ser::record::<Developer>)
        .collect();
    check_member("L180", &rows);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_adding_single() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = Developer::find(2).on(&tx).await.unwrap();
    let mut projects = jamis
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    let mut developers = action_controller.assoc(Project::developers).collection();
    check("L187", &projects.size().on(&tx).await.unwrap());
    check("L188", &developers.size().on(&tx).await.unwrap());

    jamis
        .assoc(Developer::projects)
        .push(&action_controller)
        .on(&tx)
        .await
        .unwrap();

    projects.append(action_controller.clone());
    check("L192", &projects.size().on(&tx).await.unwrap());
    check("L193", &projects.reload().on(&tx).await.unwrap().len());
    check("L194", &developers.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_adding_from_the_project() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = Developer::find(2).on(&tx).await.unwrap();
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    let mut developers = action_controller
        .assoc(Project::developers)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let mut projects = jamis.assoc(Developer::projects).collection();
    check("L207", &projects.size().on(&tx).await.unwrap());
    check("L208", &developers.size().on(&tx).await.unwrap());

    action_controller
        .assoc(Project::developers)
        .push(&jamis)
        .on(&tx)
        .await
        .unwrap();

    check("L212", &projects.reload().on(&tx).await.unwrap().len());
    developers.append(jamis.clone());
    check("L213", &developers.size().on(&tx).await.unwrap());
    check("L214", &developers.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_adding_from_the_project_fixed_timestamp(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let jamis = Developer::find(2).on(&tx).await.unwrap();
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    let mut developers = action_controller
        .assoc(Project::developers)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let mut projects = jamis.assoc(Developer::projects).collection();
    check("L221", &projects.size().on(&tx).await.unwrap());
    check("L222", &developers.size().on(&tx).await.unwrap());
    let updated_at = jamis.legacy_updated_at;

    action_controller
        .assoc(Project::developers)
        .push(&jamis)
        .on(&tx)
        .await
        .unwrap();

    // `updated_at` is `legacy_updated_at`: the row as the database has it now is not touched either.
    let jamis_now = Developer::find(2).on(&tx).await.unwrap();
    check_held(
        "L227",
        &["assert_equal"],
        updated_at.is_some() && jamis_now.legacy_updated_at == updated_at,
    );
    check("L228", &projects.reload().on(&tx).await.unwrap().len());
    developers.append(jamis.clone());
    check("L229", &developers.size().on(&tx).await.unwrap());
    check("L230", &developers.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_adding_multiple() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aredridel = Developer::new()
        .set(Developer::name, "Aredridel")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut projects = aredridel
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let pushed = [
        Project::find(1).on(&tx).await.unwrap(),
        Project::find(2).on(&tx).await.unwrap(),
    ];
    aredridel
        .assoc(Developer::projects)
        .push_all(&pushed)
        .on(&tx)
        .await
        .unwrap();
    for project in pushed {
        projects.append(project);
    }
    check("L238", &projects.size().on(&tx).await.unwrap());
    check("L239", &projects.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_adding_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aredridel = Developer::new()
        .set(Developer::name, "Aredridel")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut projects = aredridel
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `concat([..])` is the same call as `push(.., ..)`: the list is given as one value.
    let list = vec![
        Project::find(1).on(&tx).await.unwrap(),
        Project::find(2).on(&tx).await.unwrap(),
    ];
    aredridel
        .assoc(Developer::projects)
        .push_all(&list)
        .on(&tx)
        .await
        .unwrap();
    for project in list {
        projects.append(project);
    }
    check("L247", &projects.size().on(&tx).await.unwrap());
    check("L248", &projects.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_distinct_order_preserved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let distinct = active_record
        .related(Project::non_unique_developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L281", &relation("Developer", &Ok(distinct)));
    let developers = active_record
        .related(Project::developers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L282", &relation("Developer", &Ok(developers)));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_distinct_after_the_fact() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = Developer::query()
        .filter(Developer::name.eq("Jamis"))
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let active_record = Project::find(1).on(&tx).await.unwrap();
    dev.assoc(Developer::projects)
        .push(&active_record)
        .on(&tx)
        .await
        .unwrap();
    dev.assoc(Developer::projects)
        .push(&active_record)
        .on(&tx)
        .await
        .unwrap();

    // `Developer#projects` is not distinct: every join row is a record.
    let projects = dev
        .related(Developer::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let size = dev
        .assoc(Developer::projects)
        .collection()
        .size()
        .on(&tx)
        .await
        .unwrap();
    check("L378", &(size == projects.len()).then_some(size));
    // `projects.uniq`: the same project is one record.
    let mut keys: Vec<i64> = projects.iter().map(|p| *p.id.get()).collect();
    keys.sort_unstable();
    keys.dedup();
    check("L379", &keys.len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_distinct_before_the_fact() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let jamis = Developer::query()
        .filter(Developer::name.eq("Jamis"))
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let david = Developer::find(1).on(&tx).await.unwrap();
    active_record
        .assoc(Project::developers)
        .push(&jamis)
        .on(&tx)
        .await
        .unwrap();
    active_record
        .assoc(Project::developers)
        .push(&david)
        .on(&tx)
        .await
        .unwrap();
    // `Project#developers` is `distinct`: the pushed duplicates are not new records.
    check(
        "L385",
        &active_record
            .assoc(Project::developers)
            .collection()
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_distinct_option_prevents_duplicate_push(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    let jamis = Developer::query()
        .filter(Developer::name.eq("Jamis"))
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let david = Developer::find(1).on(&tx).await.unwrap();
    project
        .assoc(Project::developers)
        .push(&jamis)
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(Project::developers)
        .push(&david)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L392",
        &project
            .assoc(Project::developers)
            .collection()
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );

    project
        .assoc(Project::developers)
        .push(&david)
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(Project::developers)
        .push(&jamis)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L396",
        &project
            .assoc(Project::developers)
            .collection()
            .size()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_distinct_when_association_already_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    let jamis = Developer::query()
        .filter(Developer::name.eq("Jamis"))
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let david = Developer::find(1).on(&tx).await.unwrap();
    for developer in [&jamis, &david, &jamis, &david] {
        project
            .assoc(Project::developers)
            .push(developer)
            .on(&tx)
            .await
            .unwrap();
    }
    let loaded = Project::query()
        .includes(Project::developers)
        .find(project.id)
        .on(&tx)
        .await
        .unwrap();
    check("L402", &loaded.developers().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_deleting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let mut projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let mut developers = active_record.assoc(Project::developers).collection();
    check("L409", &projects.size().on(&tx).await.unwrap());
    check("L410", &developers.size().on(&tx).await.unwrap());

    david
        .assoc(Developer::projects)
        .delete(&active_record)
        .on(&tx)
        .await
        .unwrap();

    projects.remove(&active_record);
    check("L414", &projects.size().on(&tx).await.unwrap());
    check("L415", &projects.reload().on(&tx).await.unwrap().len());
    check("L416", &developers.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_deleting_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let mut projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let all = Project::query().all().on(&tx).await.unwrap();
    david
        .assoc(Developer::projects)
        .delete_all_of(&all)
        .on(&tx)
        .await
        .unwrap();
    for project in &all {
        projects.remove(project);
    }
    check("L423", &projects.size().on(&tx).await.unwrap());
    check("L424", &projects.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_deleting_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let mut projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    david
        .assoc(Developer::projects)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    // A loaded `Collection` is not told of a `clear`, so the size is a count of the rows left.
    let left = david.assoc(Developer::projects).size().on(&tx).await;
    check("L431", &left.unwrap());
    check("L432", &projects.reload().on(&tx).await.unwrap().len());
}

/// `DeveloperWithBeforeDestroyRaise` (`developer.rb`): `before_destroy { raise if projects.empty? }`.
#[model(table_name = "developers", callbacks)]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id")]
pub struct DeveloperWithBeforeDestroyRaise {
    pub id: Id<DeveloperWithBeforeDestroyRaise>,
    pub name: Option<String>,
}

impl Callbacks for DeveloperWithBeforeDestroyRaise {
    async fn before_destroy_in<E: Primary>(&self, db: &E) -> Result<()> {
        let projects = self
            .related(DeveloperWithBeforeDestroyRaise::projects)
            .count()
            .on(db)
            .await?;
        if projects == 0 {
            return Err(Error::Configuration(
                "no projects before the destroy".to_owned(),
            ));
        }
        Ok(())
    }
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_removing_associations_on_destroy()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = DeveloperWithBeforeDestroyRaise::find(1)
        .on(&tx)
        .await
        .unwrap();
    let projects = david
        .assoc(DeveloperWithBeforeDestroyRaise::projects)
        .collection();
    check_held(
        "L437",
        &["refute_empty"],
        !projects.empty().on(&tx).await.unwrap(),
    );
    david.destroy().on(&tx).await.unwrap();
    check_held(
        "L439",
        &["assert_empty"],
        projects.empty().on(&tx).await.unwrap(),
    );
    check("L440", &join_rows(&tx, 1, None).await);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroying() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let project = Project::find(1).on(&tx).await.unwrap();
    let projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L447", &projects.size().on(&tx).await.unwrap());
    let developers = project.assoc(Project::developers).collection();
    check("L448", &developers.size().on(&tx).await.unwrap());

    let before = Project::query().count().on(&tx).await.unwrap();
    david
        .assoc(Developer::projects)
        .delete(&project)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L450",
        &(Project::query().count().on(&tx).await.unwrap() - before),
    );

    check("L455", &join_rows(&tx, 1, Some(1)).await);
    let david = david.reload().on(&tx).await.unwrap();
    let mut projects = david.assoc(Developer::projects).collection();
    check("L457", &projects.size().on(&tx).await.unwrap());
    check("L458", &projects.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroying_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let projects = Project::query().all().on(&tx).await.unwrap();

    let before = Project::query().count().on(&tx).await.unwrap();
    david
        .assoc(Developer::projects)
        .delete_all_of(&projects)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L466",
        &(Project::query().count().on(&tx).await.unwrap() - before),
    );

    check("L471", &join_rows(&tx, 1, None).await);
    let david = david.reload().on(&tx).await.unwrap();
    let mut projects = david.assoc(Developer::projects).collection();
    check("L473", &projects.size().on(&tx).await.unwrap());
    check("L474", &projects.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destroy_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let mut projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L480",
        &["refute_empty"],
        !projects.empty().on(&tx).await.unwrap(),
    );

    let before = Project::query().count().on(&tx).await.unwrap();
    david
        .assoc(Developer::projects)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L482",
        &(Project::query().count().on(&tx).await.unwrap() - before),
    );

    check("L487", &join_rows(&tx, 1, None).await);
    // A loaded `Collection` is not told of a `clear`, so the rows left are read.
    check(
        "L489",
        &relation(
            "Project",
            &david.related(Developer::projects).all().on(&tx).await,
        ),
    );
    projects.reload().on(&tx).await.unwrap();
    check(
        "L490",
        &relation("Project", &Ok(projects.as_slice().to_vec())),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_associations_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let named_david = || active_record.related(Project::developers_named_david);
    let by_hash = || active_record.related(Project::developers_named_david_with_hash_conditions);
    check(
        "L514",
        &active_record
            .related(Project::developers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L515", &named_david().count().on(&tx).await.unwrap());
    check("L516", &by_hash().count().on(&tx).await.unwrap());

    let david = Developer::find(1).on(&tx).await.unwrap();
    check("L518", &named_david().find(david.id).on(&tx).await.unwrap());
    check("L519", &by_hash().find(david.id).on(&tx).await.unwrap());
    check(
        "L520",
        &active_record
            .related(Project::salaried_developers)
            .find(david.id)
            .on(&tx)
            .await
            .unwrap(),
    );
    // `clear` through the scoped collection takes the join rows of every developer, not of David alone.
    active_record
        .assoc(Project::developers_named_david)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L523",
        &active_record
            .related(Project::developers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_in_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let found = active_record
        .related(Project::developers)
        .find(david.id)
        .on(&tx)
        .await
        .unwrap();
    check("L528", &found);
    // "Ruby find": the rows in memory answer.
    let developers = active_record
        .assoc(Project::developers)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L533",
        &developers.iter().find(|developer| developer.id == david.id),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_include_returns_false_for_non_matching_record_to_verify_scoping(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    let developer = Developer::new()
        .set(Developer::name, "Bryan")
        .set(Developer::salary, 50_000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developers = project.assoc(Project::developers);
    check("L564", &!developers.collection().loaded());
    check(
        "L565",
        &developers.contains(&developer).on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_with_merged_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let limited = || active_record.related(Project::limited_developers);
    check("L569", &limited().count().on(&tx).await.unwrap());
    check("L570", &limited().all().on(&tx).await.unwrap().len());
    // `.limit(nil)` takes the scope's limit away.
    check(
        "L571",
        &limited()
            .unscope(loco_orm::Clause::Limit)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_in_association_with_options()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let active_record = Project::find(1).on(&tx).await.unwrap();
    check(
        "L606",
        &active_record
            .related(Project::developers)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    let poor = active_record
        .related(Project::developers)
        .filter(Developer::salary.lt(10000))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L608", &poor);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_update_columns_after_push_without_duplicate_join_table_rows(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::new()
        .set(Project::name, "Special Project")
        .set(Project::type_, "SpecialProject")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = Developer::new()
        .set(Developer::name, "Kano")
        .create()
        .on(&tx)
        .await;
    check("L661", &developer.is_ok());
    let developer = developer.unwrap();
    developer
        .assoc(Developer::projects)
        .push(&project)
        .on(&tx)
        .await
        .unwrap();
    let id = developer.id;
    developer
        .change()
        .set(Developer::name, "Bruza")
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let n = raw::query::<(i64,)>(&format!(
        "SELECT count(*) FROM developers_projects WHERE project_id = {} AND developer_id = {}",
        project.id.get(),
        id.get()
    ))
    .one()
    .on(&tx)
    .await
    .unwrap();
    check("L664", &n.0);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_selects_all_columns_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let project = david
        .related(Developer::projects)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `attributes.keys.sort`.
    let record = loco_orm_conformance::ser::record(&project);
    let mut keys: Vec<String> = record["attributes"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    check("L685", &keys);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_respects_select_query_method(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = MsDeveloper::find(1).on(&tx).await.unwrap();
    // `developers(:david).projects.select(:id).first.attributes.keys`
    let first = david
        .related(MsDeveloper::projects)
        .order(MsProject::id.asc())
        .select_partial(MsProject::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L689", &first.attribute_names());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_get_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let jamis = Developer::find(11).on(&tx).await.unwrap();
    check(
        "L737",
        &david
            .related(Developer::projects)
            .order(Project::id)
            .ids()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L738",
        &jamis
            .related(Developer::projects)
            .order(Project::id)
            .ids()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_singular_ids_are_reloaded_after_collection_concat(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let student = Student::new()
        .set(Student::name, "Alberto Almagro")
        .create()
        .on(&tx)
        .await
        .unwrap();
    student
        .related(Student::lessons)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    let lesson = Lesson::new()
        .set(Lesson::name, "DSI")
        .create()
        .on(&tx)
        .await
        .unwrap();
    student
        .assoc(Student::lessons)
        .push(&lesson)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L782",
        &student
            .related(Student::lessons)
            .ids()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    check(
        "L817",
        &david
            .related(Developer::projects)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_destruction_does_not_error_without_primary_key(
) {
    // `parrots_pirates` has no key: the join table is never a model here.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let redbeard = Pirate::find(812_997_556).on(&tx).await.unwrap();
    let george = Parrot::find(380_982_691).on(&tx).await.unwrap();
    redbeard
        .assoc(Pirate::parrots)
        .push(&george)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L849",
        &george
            .related(Parrot::pirates)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    // `where(parrot: redbeard.parrot)`: redbeard has no parrot of its own, so the key is NULL.
    let (found, sql) = capture(
        Pirate::query()
            .includes(Pirate::parrots)
            .filter(Pirate::parrot_id.is_not_distinct_from(redbeard.parrot_id))
            .find(redbeard.id)
            .on(&tx),
    )
    .await;
    let found = found.unwrap();
    // The parrots are preloaded: the pirate, the join rows, the parrots.
    if sql.statements.len() < 2 {
        panic!(
            "`includes(:parrots)` did not load them: {:?}",
            sql.statements
        );
    }
    (*found).clone().destroy().on(&tx).await.unwrap();
    check(
        "L851",
        &george
            .related(Parrot::pirates)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let gone = Pirate::query()
        .filter(Pirate::id.eq(redbeard.id))
        .all()
        .on(&tx)
        .await;
    check("L852", &relation("Pirate", &gone));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_dynamic_find_should_respect_association_order(
) {
    // `Project#developers` is `-> { distinct.order "developers.name desc, developers.id desc" }`;
    // `find_by_name` is a filter and `first`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    project
        .assoc(Project::developers)
        .create(Developer::new().set(Developer::name, "Jamis"))
        .on(&tx)
        .await
        .unwrap();
    let merged = project
        .related(Project::developers)
        .merge(Developer::query().filter(Developer::name.eq("Jamis")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L578", &merged);
    let by_name = project
        .related(Project::developers)
        .filter(Developer::name.eq("Jamis"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L579", &by_name);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_dynamic_find_should_respect_association_include(
) {
    // `-> { includes(:author).order("authors.id") }` is a join and an order on the joined table.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let category = loco_orm_conformance::ar::assoc::k1::Category::find(1)
        .on(&tx)
        .await
        .unwrap();
    let found = category
        .related(
            loco_orm_conformance::ar::assoc::k1::Category::posts_with_authors_sorted_by_author_id,
        )
        .filter(loco_orm_conformance::ar::assoc::k1::Post::title.eq("Welcome to the weblog"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L812", &found);
}

// ---- unit C2 (D128): the habtm collection proxy ----------------------------------------------

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let devel = Developer::find(1).on(&tx).await.unwrap();
    let mut projects = devel.assoc(Developer::projects).collection();
    let proj = devel
        .assoc(Developer::projects)
        .create(Project::new().set(Project::name, "Projekt"))
        .on(&tx)
        .await
        .unwrap();
    projects.append(proj.clone());
    check("L350", &!projects.loaded());
    let last = projects.last_entry().on(&tx).await.unwrap().unwrap();
    check("L352", &last.stored());
    check("L353", &!projects.loaded());
    // `assert_predicate proj, :persisted?`: the row read back by its key is the created one
    // (the oracle's `true`).
    let read_back = Project::find(*proj.id.get()).on(&tx).await;
    check(
        "L355",
        &read_back.as_ref().is_ok_and(|found| *found == proj),
    );
    let found = Developer::find(1).on(&tx).await.unwrap();
    let mut all = found
        .related(Developer::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    all.sort_by_key(|p| p.id);
    check("L356", &all.last().cloned());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_get_ids_for_unloaded_associations_does_not_load_them(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::find(1).on(&tx).await.unwrap();
    let projects = developer.assoc(Developer::projects).collection();
    check("L752", &!projects.loaded());
    let mut ids: Vec<i64> = projects
        .ids_with_built()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|id| *id.unwrap().get())
        .collect();
    ids.sort_unstable();
    check("L753", &ids);
    check("L754", &!projects.loaded());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_include_checks_if_record_exists_if_target_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    let developer = project
        .related(Project::developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let project = project.reload().on(&tx).await.unwrap();
    let developers = project.assoc(Project::developers);
    let collection = developers.collection();
    check("L553", &!collection.loaded());
    let (included, sql) = capture(developers.contains(&developer).on(&tx)).await;
    check("L554", &sql.statements.len());
    check_held(
        "L554/0:assert_operator",
        &["assert_operator"],
        included.unwrap(),
    );
    check("L557", &!collection.loaded());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_include_uses_array_include_after_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(1).on(&tx).await.unwrap();
    let mut developers = project.assoc(Project::developers).collection();
    developers.load().on(&tx).await.unwrap();
    let developer = developers.first().cloned().unwrap();
    let ((loaded, included), sql) =
        capture(async { (developers.loaded(), developers.contains(&developer)) }).await;
    check("L542", &sql.statements.len());
    check("L542/0:assert", &loaded);
    check_held("L542/2:assert_operator", &["assert_operator"], included);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_preloaded_associations_size() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Project::query()
        .order(Project::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let size = first
        .assoc(Project::salaried_developers)
        .collection()
        .size()
        .on(&tx)
        .await
        .unwrap();
    let preloaded = Project::query()
        .preload(Project::salaried_developers)
        .order(Project::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_pair_equal("L955", &size, &preloaded.salaried_developers().len());
    // `includes(..).references(..)` is the one-statement form.
    let joined = Project::query()
        .eager_load(Project::salaried_developers)
        .order(Project::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_pair_equal(
        "L958",
        &joined.salaried_developers().len(),
        &preloaded.salaried_developers().len(),
    );
    let david = Developer::query()
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let nested = Developer::query()
        .preload(Developer::projects.includes(Project::salaried_developers))
        .order(Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first_project = david
        .related(Developer::projects)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let nested_project = nested
        .projects()
        .iter()
        .find(|p| p.id == first_project.id)
        .unwrap();
    // `loaded?`: the rows are held, reading them sends nothing.
    let (held, sql) = capture(async { nested_project.salaried_developers().len() }).await;
    check("L969", &sql.statements.is_empty());
    let size = first_project
        .assoc(Project::salaried_developers)
        .collection()
        .size()
        .on(&tx)
        .await
        .unwrap();
    check_pair_equal("L970", &size, &held);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_attributes_are_being_set_when_initialized_from_habtm_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(2).on(&tx).await.unwrap();
    let new_developer = project
        .related(Project::developers)
        .filter(Developer::name.eq("Marcelo"))
        .build(Developer::new());
    check("L830", &new_developer.get(Developer::name));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_attributes_are_being_set_when_initialized_from_habtm_association_with_multiple_where_clauses(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::find(2).on(&tx).await.unwrap();
    let new_developer = project
        .related(Project::developers)
        .filter(Developer::name.eq("Marcelo"))
        .filter(Developer::salary.eq(90_000))
        .build(Developer::new());
    check("L835", &new_developer.get(Developer::name));
    check("L836", &new_developer.get(Developer::salary));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_creation_respects_hash_condition()
{
    use loco_orm_conformance::ar::assoc::c2::{CCategory, CHPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = CCategory::query()
        .filter(CCategory::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let posts = general.assoc(CCategory::post_with_conditions);
    // `build(body: " ")` then `save`: the title comes from the relation's `where(title: ..)`.
    let post = posts
        .build_added(CHPost::new().set(CHPost::body, " "))
        .unwrap();
    let saved = post.clone().create().on(&tx).await;
    check("L363", &saved.is_ok());
    check("L364", &saved.unwrap().title);
    let another = posts
        .create(CHPost::new().set(CHPost::body, " "))
        .on(&tx)
        .await
        .unwrap();
    let read_back = CHPost::find(another.id).on(&tx).await;
    check("L369", &read_back.is_ok());
    check("L370", &another.title);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_get_ids_for_loaded_associations()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::find(1).on(&tx).await.unwrap();
    let loaded = developer
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `project_ids` on a loaded collection reads memory.
    let (_, sql) = capture(async {
        let _ = loaded.ids();
        loaded.ids()
    })
    .await;
    check("L744", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_is_usable_with_belongs_to_required_by_default(
) {
    // The join has no model, so there is no `belongs_to` of it to require.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let project = Project::query()
        .order(Project::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = project
        .related(Project::developers_required_by_default)
        .count()
        .on(&tx)
        .await
        .unwrap();
    project
        .assoc(Project::developers_required_by_default)
        .create(
            Developer::new()
                .set(Developer::name, "Sean")
                .set(Developer::salary, 50000),
        )
        .on(&tx)
        .await
        .unwrap();
    check(
        "L974",
        &(project
            .related(Project::developers_required_by_default)
            .count()
            .on(&tx)
            .await
            .unwrap()
            - before),
    );
}

/// `assert_includes developer.projects, special_project` and the same over `special_projects`: the recorded value is the unloaded relation's SQL.
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_consider_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = JsDeveloper::query()
        .order(JsDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let special = JsSpecialProject::new()
        .set(JsSpecialProject::name, "Special Project")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other = developer
        .related(JsDeveloper::projects)
        .order(JsProject::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    developer
        .assoc(JsDeveloper::special_projects)
        .push(&special)
        .on(&tx)
        .await
        .unwrap();
    let developer = developer.reload().on(&tx).await.unwrap();

    let (projects, sql) = capture(developer.related(JsDeveloper::projects).all().on(&tx)).await;
    check_relation_sql("L646", &sql);
    if !projects
        .unwrap()
        .iter()
        .any(|p| *p.id.get() == *special.id.get())
    {
        panic!("`developer.projects` lacks the special project");
    }
    let (specials, sql) = capture(
        developer
            .related(JsDeveloper::special_projects)
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L647", &sql);
    if !specials.unwrap().iter().any(|p| p.id == special.id) {
        panic!("`developer.special_projects` lacks the special project");
    }
    let (specials, sql) = capture(
        developer
            .related(JsDeveloper::special_projects)
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L648", &sql);
    if specials
        .unwrap()
        .iter()
        .any(|p| *p.id.get() == *other.id.get())
    {
        panic!("`developer.special_projects` holds the other project");
    }
}

// ---- singular/collection writers over a join table (W2, D122) ---------------------------------
// `david.projects = [..]` is `david.assoc(Developer::projects).replace(&[..], &db)`; `project_ids = [..]`
// is `reattach_ids`. A `Project.new` in the list is stored first (Rails saves it with the owner).

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_replace_with_less() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    // The assignment writes the join rows; `david.save` then has nothing of its own to write.
    david
        .assoc(Developer::projects)
        .replace(&[action_controller])
        .on(&tx)
        .await
        .unwrap();
    let saved = david.change().update().on(&tx).await;
    check_held("L619", &["assert"], saved.is_ok());
    let projects = saved
        .unwrap()
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L620", &projects.len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_replace_with_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Developer::find(1).on(&tx).await.unwrap();
    let active_record = Project::find(1).on(&tx).await.unwrap();
    let action_controller = Project::find(2).on(&tx).await.unwrap();
    // A list of stored rows: the new project is stored first (Rails saves it with the assignment).
    let web_search = Project::new()
        .set(Project::name, "ActionWebSearch")
        .create()
        .on(&tx)
        .await
        .unwrap();
    david
        .assoc(Developer::projects)
        .replace(&[action_controller, web_search])
        .on(&tx)
        .await
        .unwrap();
    let projects = david
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L627", &projects.len());
    check_held(
        "L628",
        &["refute_includes"],
        !projects.contains(&active_record),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_assign_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.new(..)`, then `project_ids = [..]`, then one `save`.
    let developer = loco_orm::Graph::create(Developer::new().set(Developer::name, "Joe"))
        .set_ids(Developer::projects, [Id::new(1), Id::new(2)])
        .save()
        .on(&tx)
        .await
        .unwrap();
    let developer = developer.reload().on(&tx).await.unwrap();
    let projects = developer
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L762", &projects.len());
    let mut ids = projects.ids();
    ids.sort_unstable();
    check("L763", &ids);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_assign_ids_ignoring_blanks() {
    // The list a form sends, `["1", nil, "2", ""]`. An id list is typed and has no place for a blank, so the
    // blanks go where the text is read into ids: here, not in the ORM (D6402). The port checks the assignment.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let form = [Some("1"), None, Some("2"), Some("")];
    let ids: Vec<Id<Project>> = form
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .map(|text| Id::new(text.parse::<i64>().unwrap()))
        .collect();
    let developer = loco_orm::Graph::create(Developer::new().set(Developer::name, "Joe"))
        .set_ids(Developer::projects, ids)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let developer = developer.reload().on(&tx).await.unwrap();
    let projects = developer
        .assoc(Developer::projects)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L771", &projects.len());
    let mut ids = projects.ids();
    ids.sort_unstable();
    check("L772", &ids);
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

/// The computed column of `select_testing_posts`, named as Rails names it.
#[model(table_name = "posts", primary_key = none)]
pub struct Marked {
    pub correctness_marker: i64,
}

/// `select_testing_posts` has a `select` scope adding `correctness_marker` (GAPS-PP `partial-select`).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_respects_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select_testing_posts`: `select("posts.*, 1 as correctness_marker")`; Rails asks whether
    // the loaded record responds to `correctness_marker`, here: the selected row carries it. A scope adds no
    // column, so the select is where the relation is read (D6402).
    let category = MsCategory::find(2).on(&tx).await.unwrap();
    let testing_posts = || {
        category
            .related(MsCategory::posts)
            .select((MsPost::id, val(1_i64).as_(Marked::correctness_marker)))
    };
    let rows = testing_posts().all().on(&tx).await.unwrap();
    check(
        "L679",
        &(!rows.is_empty() && rows.iter().all(|(_, marker)| *marker == 1)),
    );
    let first = testing_posts().limit(1).all().on(&tx).await.unwrap();
    check(
        "L681",
        &first.first().is_some_and(|(_, marker)| *marker == 1),
    );
}

/// `posts_grouped_by_title`: `group("title").select("title")`.
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_scoped_grouped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The scope groups; the columns are named where the relation is read (D6402).
    let titles = |category: MsCategory| {
        category
            .related(MsCategory::posts_grouped_by_title)
            .select(MsPost::title)
    };
    let general = MsCategory::find(1).on(&tx).await.unwrap();
    check("L727", &titles(general).all().on(&tx).await.unwrap().len());
    let technology = MsCategory::find(2).on(&tx).await.unwrap();
    check(
        "L728",
        &titles(technology).all().on(&tx).await.unwrap().len(),
    );
}

/// `well_paid_salary_groups`: `group("developers.salary").having(..).select("SUM(salary) as salary")`.
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_scoped_grouped_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The scope groups and has the condition; the sum is named where the relation is read (D6402).
    let active_record = MsProject::find(1).on(&tx).await.unwrap();
    let groups = active_record
        .related(MsProject::well_paid_salary_groups)
        .select(sum(MsDeveloper::salary))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L732", &groups.len());
    check(
        "L733",
        &groups
            .iter()
            .all(|salary| salary.is_some_and(|total| total > 10000)),
    );
}

/// `Professor`/`Course` are the second test database's tables, in the harness schema (D208).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_alternate_database() {
    // `professors`, `courses` and their join table live in the second database only: the first one's tables
    // stay empty.
    let cx = Cx::isolated_with_second(&[]).await;
    let arunit2 = cx.db2();
    let professor = AuProfessor::new()
        .set(AuProfessor::name, "Plum".to_owned())
        .create()
        .on(arunit2)
        .await
        .unwrap();
    let course = AuCourse::new()
        .set(AuCourse::name, "Forensics".to_owned())
        .create()
        .on(arunit2)
        .await
        .unwrap();
    check(
        "L935",
        &professor
            .related(AuProfessor::courses)
            .count()
            .on(arunit2)
            .await
            .unwrap(),
    );
    let pushed = professor
        .assoc(AuProfessor::courses)
        .push(&course)
        .on(arunit2)
        .await;
    check_holds("L936", pushed.is_ok());
    check(
        "L939",
        &professor
            .related(AuProfessor::courses)
            .count()
            .on(arunit2)
            .await
            .unwrap(),
    );
    if AuProfessor::query().count().on(cx.db()).await.unwrap() != 0 {
        panic!("the professor was written to the first database");
    }
}

/// `assert_includes developer.sym_special_projects, sp` records the relation SQL text (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_symbol_join_table() {
    // Rails L651: `developer.sym_special_projects.create("name" => "omg")`, reload, then
    // `assert_includes developer.sym_special_projects, sp` (the relation's own SQL is recorded).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = NqDeveloper::query()
        .order(NqDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    developer
        .assoc(NqDeveloper::sym_special_projects)
        .create(JsSpecialProject::new().set(JsSpecialProject::name, "omg"))
        .on(&tx)
        .await
        .unwrap();
    let developer = developer.reload().on(&tx).await.unwrap();
    let (projects, sql) = capture(
        developer
            .related(NqDeveloper::sym_special_projects)
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L655", &sql);
    check_member(
        "L655#0",
        &projects.unwrap().iter().map(Ser::ser).collect::<Vec<_>>(),
    );
}

/// `assert_includes magazine.articles, article` records the relation SQL text (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_in_a_namespaced_model_pointing_to_a_namespaced_model(
) {
    // Rails L893: `magazine.articles << article`, `magazine.save`, `assert_includes magazine.articles, article`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let magazine = NqMagazine::new().create().on(&tx).await.unwrap();
    let article = NqArticle::new().create().on(&tx).await.unwrap();
    magazine
        .assoc(NqMagazine::articles)
        .push(&article)
        .on(&tx)
        .await
        .unwrap();
    let (articles, sql) = capture(magazine.related(NqMagazine::articles).all().on(&tx)).await;
    check_relation_sql("L899", &sql);
    check_member(
        "L899#0",
        &articles.unwrap().iter().map(Ser::ser).collect::<Vec<_>>(),
    );
}

/// `assert_includes article.tags, tag` records the relation SQL text (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_in_a_namespaced_model_pointing_to_a_non_namespaced_model(
) {
    // Rails L902: `article.tags << tag`, `article.save`, `assert_includes article.tags, tag`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let article = NqArticle::new().create().on(&tx).await.unwrap();
    let tag = Tag::new().create().on(&tx).await.unwrap();
    article
        .assoc(NqArticle::tags)
        .push(&tag)
        .on(&tx)
        .await
        .unwrap();
    let (tags, sql) = capture(article.related(NqArticle::tags).all().on(&tx)).await;
    check_relation_sql("L908", &sql);
    check_member(
        "L908#0",
        &tags.unwrap().iter().map(Ser::ser).collect::<Vec<_>>(),
    );
}

/// `developers(:david).shared_computers.first`: Rails fills `computers_developers` from the
/// `shared_computers: laptop` label in `developers.yml`; the recorded fixtures hold no join rows,
/// so the port loads that entry.
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_with_reflection_using_class_name_and_fixtures(
) {
    use loco_orm_conformance::ar::assoc::bm_a::{BmComputer, BmDeveloper};
    let cx = Cx::new(&["computers"]).await;
    let tx = cx.tx().await;
    unchecked(
        "L918",
        &["refute_nil"],
        "a relation is a constant of the model: one that is not declared does not compile",
    );
    unchecked(
        "L921",
        &["refute_nil"],
        "Rails looks for the word in its own fixture file",
    );
    // `developers.yml`: the label of the target under the name of the relation is a join row.
    loco_orm::fixtures::Fixtures::new()
        .table::<BmDeveloper>(
            "david:\n  id: 1\n  name: David\n  salary: 80000\n  shared_computers: laptop\n",
        )
        .unwrap()
        .habtm(BmDeveloper::shared_computers)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let david = BmDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    // `assert_equal computers(:laptop), developers(:david).shared_computers.first`: the join read,
    // then the fixture accessor's own load.
    let (rows, sql) = Box::pin(capture(async {
        let first = david
            .related(BmDeveloper::shared_computers)
            .first()
            .on(&tx)
            .await?;
        let laptop = BmComputer::find(Id::new(536_958_526)).on(&tx).await?;
        Ok::<_, loco_orm::Error>((first, laptop))
    }))
    .await;
    let (first, _laptop) = rows.unwrap();
    check("L922", &first);
    check_sql_tail("L922", &sql);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_custom_join_table() {
    #[allow(unused_variables)]
    let cx = Cx::new(&[]).await;
    // `Vertex.reflect_on_association(:sources).join_table`.
    let info = loco_orm::load::RelationInfo::describe(
        loco_orm_conformance::ar::dj::habtm::Vertex::sources,
    );
    check("L890", &info.join_table);
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_association_name_is_the_same_as_join_table_name(
) {
    use loco_orm_conformance::ar::dj::habtm::{Job, User};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = User::new().create().on(&tx).await.unwrap();
    // `user.jobs_pool.clear` raises nothing and leaves the (empty) relation.
    user.assoc(User::jobs_pool)
        .clear()
        .on(&tx)
        .await
        .expect("jobs_pool.clear");
    let rows = user.related(User::jobs_pool).all().on(&tx).await;
    check("L981", &crate::common::relation::<Job>("Job", &rows));
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_with_belongs_to(
) {
    use loco_orm_conformance::ar::assoc::hs::{HsKitchen, HsSink, HsSource};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Sink.create! kitchen: Kitchen.new, sources: [Source.new]`: the kitchen first (the sink's
    // `belongs_to`), then the sink, then the source and its `edges` row.
    let sink = Graph::create(HsSink::new())
        .belongs_to(HsSink::kitchen, Graph::create(HsKitchen::new()))
        .habtm(HsSink::sources, HsSource::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L997",
        &sink.related(HsSink::sources).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_find_grouped() {
    // `where: "category_id = 1", joins: :categories` filters the join table's column; the typed filter reads the
    // joined category's id, the same rows. `group: "author_id"` is `group(Post::author_id)`.
    use loco_orm_conformance::ar::assoc::hb::HabtmPost;
    use loco_orm_conformance::ar::assoc::n1::Category as N1Category;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = HabtmPost::query()
        .joins(HabtmPost::categories)
        .filter(N1Category::id.eq(Id::new(1)))
        .order(HabtmPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L722", &all.len());
    let grouped = HabtmPost::query()
        .joins(HabtmPost::categories)
        .filter(N1Category::id.eq(Id::new(1)))
        .group(HabtmPost::author_id)
        .select(count_of(HabtmPost::id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L723", &grouped.len());
}

/// `number_to_currency` of a whole-number price (`PriceEstimate#price`, a Rails helper).
fn as_currency(price: i32) -> String {
    format!("${price}.00")
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_many_through_polymorphic_has_manys_works(
) {
    use loco_orm_conformance::ar::assoc::hy::refl::Pirate as SpacePirate;
    let cx = Cx::new(&["pirates", "treasures", "price_estimates"]).await;
    let tx = cx.tx().await;
    // `pirates(:redbeard).treasure_estimates.map(&:price).to_set`.
    let redbeard = SpacePirate::find(812_997_556).on(&tx).await.unwrap();
    let mut prices: Vec<String> = redbeard
        .related(SpacePirate::treasure_estimates)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|estimate| as_currency(estimate.price.unwrap_or_default()))
        .collect();
    prices.sort();
    prices.dedup();
    check("L794", &serde_json::json!({ "__set": prices }));
}

/// `Developer.new(projects_attributes: {"0" => {}})` builds one blank project on the unsaved
/// developer (D128): `devel.projects.size` reads the pending target, nothing is stored.
#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_habtm_collection_size_from_params(
) {
    use loco_orm_conformance::ar::assoc::cw::{CwDeveloper, CwProjectParams};
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let params: std::collections::BTreeMap<String, CwProjectParams> =
        serde_json::from_str(r#"{"0": {}}"#).unwrap();
    let devel = loco_orm::Graph::create(CwDeveloper::new()).nested(
        CwDeveloper::projects,
        params.into_values().collect::<Vec<_>>(),
    );
    check("L299", &devel.targets(CwDeveloper::projects).len());
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_updating_attributes_on_non_rich_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `categories(:technology).posts.first`, then `title = ..; save!`.
    let category = MsCategory::find(2).on(&tx).await.unwrap();
    let welcome = category
        .related(MsCategory::posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let saved = welcome
        .change()
        .set(MsPost::title, "Something else")
        .update()
        .on(&tx)
        .await;
    check("L674", &saved.is_ok());
}
