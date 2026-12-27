// connection_handler_test.rb:303 `klassA.connection_specification_name = "readonly"` changes the name for its subclasses too. The
// name is the database of the model, a constant of its type.
use loco_orm::Model;
use loco_orm_conformance::models::Post;

fn main() {
    <Post as Model>::DATABASE = loco_orm::Base("readonly");
}
