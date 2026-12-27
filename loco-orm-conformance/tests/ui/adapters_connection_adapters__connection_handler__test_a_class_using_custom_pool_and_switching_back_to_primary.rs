// connection_handler_test.rb:282 `klass2.establish_connection(..)` gives a class a pool of its own, and `remove_connection` takes
// it back to its parent's. The database of a model is a constant of its type (`#[model(database = "..")]`).
use loco_orm::Model;
use loco_orm_conformance::models::Post;

fn main() {
    <Post as Model>::DATABASE = loco_orm::Base("klass2");
}
