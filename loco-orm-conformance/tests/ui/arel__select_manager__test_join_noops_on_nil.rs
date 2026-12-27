// select_manager_test.rb:594 `manager.join(nil)` changes nothing. A join takes a relation of the model, and `None` is not one.
use loco_orm::prelude::*;

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
}

fn main() {
    let _ = User::query().joins(None);
}
