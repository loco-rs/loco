// reflection_test.rb:640 `Hotel.reflect_on_association(:lost_items).source_reflection` is nil: a
// `has_many :through` whose source is not declared is a model that loads. `through` names the
// source relation as a constant of the through model, and the macro checks it: one that does not
// exist is not a model.

use loco_orm::prelude::*;

#[model(table_name = "hotels")]
#[has_many(departments: Department, foreign_key = hotel_id)]
#[has_many(lost_items: LostItem, through = departments, source = lost_items)]
pub struct Hotel {
    pub id: Id<Hotel>,
}

#[model(table_name = "departments")]
pub struct Department {
    pub id: Id<Department>,
    pub hotel_id: i64,
}

#[model(table_name = "lost_items")]
pub struct LostItem {
    pub id: Id<LostItem>,
}

fn main() {}
