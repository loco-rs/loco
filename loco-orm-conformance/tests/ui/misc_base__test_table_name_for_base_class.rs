// base_test.rb:522 `assert_nil ActiveRecord::Base.table_name`. There is no `ActiveRecord::Base` to ask: `Model::TABLE` belongs to a
// model type, so asking the trait itself does not compile (D3116).
use loco_orm::Model;

fn main() {
    let _ = <dyn Model>::TABLE;
}
