// has_many_through_associations_test.rb:1656 `test_circular_autosave_association_correctly_saves_multiple_records`: two new sections are
// built on one new seminar and one new session, each section pointing at BOTH. Rails holds one object per parent and shares it between
// the sections. A graph owns its nodes: an unsaved seminar can be the parent of one section node only, so reusing it for the second
// section is a use of a moved value and does not compile (D2808).

use loco_orm::prelude::*;

#[model(table_name = "seminars")]
pub struct Seminar {
    pub id: Id<Seminar>,
    pub name: Option<String>,
}

#[model(table_name = "sections")]
#[belongs_to(seminar: Seminar)]
pub struct Section {
    pub id: Id<Section>,
    pub short_name: Option<String>,
    pub seminar_id: Option<Id<Seminar>>,
}

fn shared() {
    let seminar = Graph::create(Seminar::new().set(Seminar::name, "CS180"));
    let _a = Graph::create(Section::new().set(Section::short_name, "A")).belongs_to(Section::seminar, seminar);
    let _b = Graph::create(Section::new().set(Section::short_name, "B")).belongs_to(Section::seminar, seminar);
}

fn main() {}
