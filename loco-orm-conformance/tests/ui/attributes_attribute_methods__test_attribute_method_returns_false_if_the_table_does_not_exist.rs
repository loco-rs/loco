// attribute_methods_test.rb:1335 `@target.table_name = "wibble"; assert_not @target.attribute_method?(:title)`
// points one class at another table at run time. A model's table is a constant of its type
// (`Model::TABLE`), so it cannot be reassigned; a model over a table that does not exist is a
// model whose table is declared so, and `has_attribute` reads that model's attributes.

use loco_orm::Model;
use loco_orm_conformance::models::Keyboard;

fn main() {
    <Keyboard as Model>::TABLE = "wibble";
}
