// reflection_test.rb:634 `Hotel.reflect_on_association("departments")` accepts a string name. A
// relation is a constant of the model (`Hotel::departments`), described by `RelationInfo::describe`:
// a string is not one.

use loco_orm::RelationInfo;

fn main() {
    let _ = RelationInfo::describe("departments");
}
