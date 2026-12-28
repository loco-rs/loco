//! Models with a polymorphic reference, optional and not.
use super::*;

#[model(table_name = "loose_notes")]
pub struct Loose {
    pub id: Id<Loose>,
    #[polymorphic(Shop, Item)]
    pub subject: Option<Subject>,
}

#[model(table_name = "bound_notes")]
pub struct Bound {
    pub id: Id<Bound>,
    #[polymorphic(Shop, Item)]
    pub about: About,
}

/// Rails `note.subject = shop; note.subject_id`, read before a save: the key of a stored shop, none for a new one.
#[test]
fn an_attached_record_names_the_columns_it_sets() {
    let stored = Shop {
        id: Id::new(7),
        name: "North".into(),
        rank: 1,
    };
    let note = Graph::create(Loose::new());
    assert_eq!(note.assigned_morph(Loose::subject), []);
    let kind = || Some(loco_orm::__private::Bind::Text("Shop".into()));
    let held = note
        .clone()
        .belongs_to_morph(Loose::subject, Graph::of(&stored));
    assert_eq!(
        held.assigned_morph(Loose::subject),
        [
            ("subject_type", kind()),
            ("subject_id", Some(loco_orm::__private::Bind::I64(7)))
        ]
    );
    let new = note.belongs_to_morph(Loose::subject, Shop::new());
    assert_eq!(
        new.assigned_morph(Loose::subject),
        [("subject_type", kind()), ("subject_id", None)]
    );
}
