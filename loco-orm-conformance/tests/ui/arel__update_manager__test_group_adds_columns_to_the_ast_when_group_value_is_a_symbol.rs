// update_manager_test.rb:58 `update_manager.group([:"posts.id"])`: Arel takes the group expression as text. A GROUP BY key is a
// typed column; text is not one.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().group_by("posts.id");
}
