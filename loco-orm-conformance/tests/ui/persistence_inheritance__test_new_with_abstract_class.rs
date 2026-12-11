// inheritance_test.rb:310 `new_with_abstract_class`: Rails raises NotImplementedError,
// "AbstractCompany is an abstract class and cannot be instantiated.". An abstract model has no create shape, so
// building one is a compile error that carries the same message.

use loco_orm::prelude::*;

#[model(table = "companies", abstract_class)]
pub struct AbstractCompany {
    pub id: Id<AbstractCompany>,
}

fn main() {
    let _ = AbstractCompany::new();
}
