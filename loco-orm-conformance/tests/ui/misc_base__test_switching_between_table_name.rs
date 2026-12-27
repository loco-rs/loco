// base_test.rb:1288 `k.table_name = "cold_jokes"; k.create; k.table_name = "funny_jokes"; k.create`
// moves one class between tables at run time. A model's table is a constant of its type
// (`Model::TABLE`), so it cannot be reassigned; a second table is a second model (`ColdJoke`,
// `FunnyJoke`).

use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::TABLE = "cold_jokes";
}
