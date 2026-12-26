// reflection_test.rb:646 `Hotel.reflect_on_association(:lost_items).check_validity!` raises `HasManyThroughSourceAssociationNotFoundError`. The `source` of a `through` relation is
// checked when the model compiles.

use loco_orm::prelude::*;

#[model(table_name = "departments")]
#[belongs_to(hotel: Hotel)]
#[has_many(chefs: Chef)]
pub struct Department {
    pub id: Id<Department>,
    pub hotel_id: Id<Hotel>,
}

#[model(table_name = "chefs")]
#[belongs_to(department: Department)]
pub struct Chef {
    pub id: Id<Chef>,
    pub department_id: Id<Department>,
}

#[model(table_name = "hotels")]
#[has_many(departments: Department)]
#[has_many(lost_items: Chef, through = departments, source = missing_source)]
pub struct Hotel {
    pub id: Id<Hotel>,
}

fn main() {}
// probe-expects: E0599
