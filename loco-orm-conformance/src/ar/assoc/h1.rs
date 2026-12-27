//! Unit H1 models (D108): the Rails models of `has_and_belongs_to_many_associations_test.rb` and
//! `join_model_test.rb`, over the tables of the generated skeleton.
//!
//! `has_and_belongs_to_many` names its join table by a string and has no join model (D101). A
//! relation's scope lambda is a typed closure over the target's query. Where Rails writes a SQL
//! string in the lambda (`where("name = 'David'")`) the typed equivalent is declared.
use loco_orm::prelude::*;

/// `Developer` (`developer.rb`): `has_and_belongs_to_many :projects` and `:special_projects`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects")]
#[has_and_belongs_to_many(
    special_projects: SpecialProject,
    join_table = "developers_projects",
    association_foreign_key = "project_id"
)]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
/// The Rails `Developer` record also carries a `last_name` attribute that no stored column
/// backs (it is `nil` on every row), so it is added to the serialized record.
impl crate::ser::Ser for Developer {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["last_name"] = serde_json::Value::Null;
        v
    }
}

/// `Project` (`project.rb`): the habtm relations to `Developer`, each with the scope Rails gives it.
#[model(table_name = "projects")]
// `-> { distinct.order "developers.name desc, developers.id desc" }`
#[has_and_belongs_to_many(
    developers: Developer,
    join_table = "developers_projects",
    scope = |q| q.distinct().order(Developer::name.desc()).order(Developer::id.desc())
)]
// `-> { order "developers.name desc, developers.id desc" }`
#[has_and_belongs_to_many(
    non_unique_developers: Developer,
    join_table = "developers_projects",
    scope = |q| q.order(Developer::name.desc()).order(Developer::id.desc())
)]
// `-> { where("name = 'David'").distinct }`
#[has_and_belongs_to_many(
    developers_named_david: Developer,
    join_table = "developers_projects",
    scope = |q| q.filter(loco_orm::raw::condition("name = 'David'")).distinct()
)]
// `-> { where(name: "David").distinct }`
#[has_and_belongs_to_many(
    developers_named_david_with_hash_conditions: Developer,
    join_table = "developers_projects",
    scope = |q| q.filter(Developer::name.eq("David")).distinct()
)]
#[has_and_belongs_to_many(
    developers_required_by_default: Developer,
    join_table = "developers_projects"
)]
// `-> { limit 1 }`
#[has_and_belongs_to_many(
    limited_developers: Developer,
    join_table = "developers_projects",
    scope = |q| q.limit(1)
)]
// `-> { where "salary > 0" }`
#[has_and_belongs_to_many(
    salaried_developers: Developer,
    join_table = "developers_projects",
    scope = |q| q.filter(Developer::salary.gt(0))
)]
pub struct Project {
    pub id: Id<Project>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(Project);

/// `SpecialProject < Project` (STI): the same table. STI is excluded by decision, so the class is
/// a model over the `projects` rows whose `type` is `SpecialProject`.
#[model(table_name = "projects")]
pub struct SpecialProject {
    pub id: Id<SpecialProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(SpecialProject);

/// `Country` (`country.rb`): `self.primary_key = :country_id`,
/// `has_and_belongs_to_many :treaties`.
#[model(table_name = "countries")]
#[has_and_belongs_to_many(treaties: Treaty, join_table = "countries_treaties")]
pub struct Country {
    #[primary_key]
    pub country_id: String,
    pub name: Option<String>,
}
crate::ser_model!(Country);

/// `Treaty` (`treaty.rb`): `self.primary_key = :treaty_id`,
/// `has_and_belongs_to_many :countries`.
#[model(table_name = "treaties")]
#[has_and_belongs_to_many(countries: Country, join_table = "countries_treaties")]
pub struct Treaty {
    #[primary_key]
    pub treaty_id: String,
    pub name: Option<String>,
}
crate::ser_model!(Treaty);

/// The result of `connection.select_all("SELECT * FROM <join table> ...")` as the oracle
/// records it: the column names and the rows. Only an empty result is asserted by the ports;
/// a row is written as its cells in text so a non-empty result never matches.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[must_use]
pub fn select_all(columns: &[&str], rows: &[Vec<String>]) -> serde_json::Value {
    serde_json::json!({ "__result": { "columns": columns, "rows": rows } })
}

/// `Student` (`student.rb`): `has_and_belongs_to_many :lessons`.
#[model(table_name = "students")]
#[has_and_belongs_to_many(lessons: Lesson, join_table = "lessons_students")]
pub struct Student {
    pub id: Id<Student>,
    pub name: Option<String>,
}
crate::ser_model!(Student);

/// `Lesson` (`lesson.rb`): `has_and_belongs_to_many :students`.
#[model(table_name = "lessons")]
#[has_and_belongs_to_many(students: Student, join_table = "lessons_students")]
pub struct Lesson {
    pub id: Id<Lesson>,
    pub name: Option<String>,
}
crate::ser_model!(Lesson);

/// `Pirate` (`pirate.rb`): `has_and_belongs_to_many :parrots` over `parrots_pirates` (no key).
#[model(table_name = "pirates")]
#[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
}
crate::ser_model!(Pirate);

/// `Parrot` (`parrot.rb`): `has_and_belongs_to_many :pirates`. Only the columns a port reads.
#[model(table_name = "parrots")]
#[has_and_belongs_to_many(pirates: Pirate, join_table = "parrots_pirates")]
pub struct Parrot {
    pub id: Id<Parrot>,
    pub name: Option<String>,
}
crate::ser_model!(Parrot);
