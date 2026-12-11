// base_test.rb:1300 `Joke.table_name = "cold_jokes"` and the columns and sequence read again for
// the new table. A model's table and columns are constants of its type (`Model::TABLE`,
// `Model::COLUMNS`), fixed when it compiles, so there is no table to switch and no cache to clear.

use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::TABLE = "cold_jokes";
    let _ = <FunnyJoke as Model>::COLUMNS;
}
