// attribute_methods_test.rb:308 calling an attribute whose name is a private method raises NoMethodError.
// A private name is refused by the compiler.

mod models {
    use loco_orm::prelude::*;

    #[model(primary_key = none)]
    pub struct Model {
        pub foo: Option<String>,
        private_method: Option<String>,
    }
}

fn probe(model: &models::Model) {
    let _ = model.private_method;
}

fn main() {}
// probe-expects: E0616
