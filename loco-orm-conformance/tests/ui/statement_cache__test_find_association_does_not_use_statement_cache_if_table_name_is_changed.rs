// statement_cache_test.rb:164 `Liquid.table_name = :birds` after a cached association load: the next statement must read `birds`. A model's
// table is a constant of its type, so a cached statement cannot name an old one.
use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::TABLE = "birds";
}
