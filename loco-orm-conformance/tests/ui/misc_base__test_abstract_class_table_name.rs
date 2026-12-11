// base_test.rb:1443 `assert_nil AbstractCompany.table_name`. An abstract class is a plain struct that is not a `Model`, so it has no
// `TABLE` to be nil (D3116).
use loco_orm::Model;

pub struct AbstractCompany;

fn main() {
    let _ = <AbstractCompany as Model>::TABLE;
}
