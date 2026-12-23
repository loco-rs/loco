// attribute_assignment_test.rb:102 assigning an attribute with a private writer raises UnknownAttributeError.
// A private field is not assigned outside its module, here in `Model { metadata: .. }`.

use loco_orm::prelude::*;

mod models {
    use loco_orm::prelude::*;

    #[model(primary_key = none)]
    pub struct Model {
        pub name: Option<String>,
        metadata: Option<String>,
    }
}

use models::Model;

fn probe() {
    let _ = Model {
        name: None,
        metadata: Some("a".to_owned()),
    };
}

fn main() {}
// probe-expects: E0451
