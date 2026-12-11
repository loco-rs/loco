// type_map_test.rb:14 `mapping.register_type(/only key/i)` raises `ArgumentError`: a registration needs a value or a
// block. `register` takes the value and `register_with` the builder, so a key alone is a call with a missing argument.

use loco_orm::types::type_map::{Matcher, TypeMap};

fn register(map: &mut TypeMap<String>) {
    map.register(Matcher::Contains("only key".to_owned()));
}

fn main() {}
