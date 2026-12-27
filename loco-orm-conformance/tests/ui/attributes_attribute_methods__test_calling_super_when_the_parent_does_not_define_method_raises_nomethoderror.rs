// attribute_methods_test.rb:1317 `def some_method_that_is_not_on_super; super; end` raises `NoMethodError`: the parent has no such
// method. What a trait hands to its model is what it declares, so the call does not compile.
use loco_orm_conformance::models::Topic;

trait Parent {
    fn some_other_method(&self) {}
}
impl Parent for Topic {}

trait Child {
    fn some_method_that_is_not_on_super(&self);
}
impl Child for Topic {
    fn some_method_that_is_not_on_super(&self) {
        <Self as Parent>::some_other_method(self);
        <Self as Parent>::some_method_that_is_not_on_super(self);
    }
}

fn main() {}
