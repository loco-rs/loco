// base_test.rb:1646 `assert_equal [], AbstractCompany.attribute_names`. An abstract class is a plain struct that is not a `Model`: it has
// no attributes to list (D3116).
use loco_orm::Model;

pub struct AbstractCompany;

fn main() {
    let _ = <AbstractCompany as Model>::ATTRIBUTES;
}
