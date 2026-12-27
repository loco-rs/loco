// base_test.rb:1317 `k.sequence_name = "black_jokes_seq"`, and the name stays when `k.table_name` changes. A model's table is a
// constant of its type, so it cannot change while the program runs, and nothing can lose a name with it.
use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::TABLE = "cold_jokes";
}
