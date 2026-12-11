// enum_test.rb:698 `Book.statuses["bad_enum"] = 40` and `Book.statuses.delete("published")` raise
// `can't modify frozen Hash`: the mapping is fixed. A `#[db_enum]`'s labels and stored values are
// constants of the type (`EnumLabels::LABELS`, `DbIntEnum::VALUES`), so writing one does not compile.

use loco_orm::prelude::*;
use loco_orm::__private::{DbIntEnum, EnumLabels};

#[db_enum(int)]
pub enum Status {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {
    <Status as EnumLabels>::LABELS[0] = "bad_enum";
    <Status as DbIntEnum>::VALUES[0] = 40;
}
