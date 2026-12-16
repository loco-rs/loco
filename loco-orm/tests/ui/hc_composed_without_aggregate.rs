use loco_orm::prelude::*;
use loco_orm::Composed;

#[model(table_name = "places")]
pub struct Place {
    pub id: Id<Place>,
    pub street: Option<String>,
}

pub struct Address {
    pub street: String,
}

// A `composed_of` is reflected: `aggregate()` is not optional.
impl Composed<Place> for Address {
    fn matches(&self) -> Cond<Place> {
        Place::street.eq(self.street.clone())
    }
    fn blank() -> Cond<Place> {
        Place::street.is_null()
    }
    fn compose(row: &Place) -> Option<Self> {
        Some(Self { street: row.street.clone()? })
    }
}

fn main() {}
