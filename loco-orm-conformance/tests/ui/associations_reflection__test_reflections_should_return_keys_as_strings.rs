// reflection_test.rb:349 `Category.reflections.keys.all?(String)`: Rails keys its reflections by
// string, not symbol. A relation's name is a `&'static str`: it is no other kind of key.

use loco_orm::RelationInfo;

fn main() {
    let info: RelationInfo = todo!();
    let _: u8 = info.name;
}
