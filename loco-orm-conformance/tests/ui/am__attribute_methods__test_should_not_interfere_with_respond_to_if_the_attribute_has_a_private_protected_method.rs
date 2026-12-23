// attribute_methods_test.rb:327 `respond_to?` is false for an attribute whose name is a private method.
// A private name is refused by the compiler, also in a function that only names it.

mod models {
    use loco_orm::prelude::*;

    #[model(primary_key = none)]
    pub struct Model {
        pub foo: Option<String>,
        private_method: Option<String>,
    }
}

fn probe() -> fn(&models::Model) -> &Option<String> {
    |model| &model.private_method
}

fn main() {}
// probe-expects: E0616
