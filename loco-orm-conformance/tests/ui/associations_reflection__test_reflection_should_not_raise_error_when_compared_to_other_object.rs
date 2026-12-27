// reflection_test.rb:345 `assert_not_equal Object.new, Firm._reflections["clients"]`: a reflection is
// compared with an object of another class. `RelationInfo` is compared with a `RelationInfo` only:
// another type does not compile.

use loco_orm::RelationInfo;

fn main() {
    let info: RelationInfo = todo!();
    let _ = info == 5_u8;
}
