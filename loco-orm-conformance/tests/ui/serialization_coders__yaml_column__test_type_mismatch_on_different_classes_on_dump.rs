// coders/yaml_column_test.rb:22 `YAMLColumn.new("tags", Array).dump("a")` raises `SerializationTypeMismatch` ("was supposed
// to be a Array, but was a String"). The column's value type is the coder's `Value`: a `String` is not a `Vec<String>`.

use loco_orm::{Coded, Yaml};

fn main() {
    let _ = Coded::<Yaml<Vec<String>>>("a".to_owned());
}
// probe-expects: E0308
