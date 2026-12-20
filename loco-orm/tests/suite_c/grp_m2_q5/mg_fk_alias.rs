//! A `has_many` that names no `foreign_key` finds the child's one `belongs_to` to the owner,
//! whatever that relation is called (KPI 9 trial 11, class D).
use loco_orm::{prelude::*, RelationInfo};

#[model]
#[has_many(documents: Document)]
#[has_many(notes: Note, foreign_key = author_id)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

#[model]
#[belongs_to(owner: Person)]
pub struct Document {
    pub id: Id<Document>,
    pub owner_id: Id<Person>,
    pub title: String,
}

// Two `belongs_to` of one parent: no alias, the parent names its key.
#[model]
#[belongs_to(author: Person)]
#[belongs_to(editor: Person)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Person>,
    pub editor_id: Id<Person>,
}

#[test]
fn has_many_without_foreign_key_resolves_through_the_childs_belongs_to() {
    // `Document` keeps the key as `owner_id`; `person_id` is the conventional alias the plain
    // `has_many(documents: Document)` reads.
    let documents = RelationInfo::describe(Person::documents);
    assert_eq!(
        documents.foreign_key.map(loco_orm::RelColumn::name),
        Some("owner_id")
    );
    let notes = RelationInfo::describe(Person::notes);
    assert_eq!(
        notes.foreign_key.map(loco_orm::RelColumn::name),
        Some("author_id")
    );
}
