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
