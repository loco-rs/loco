// coders/yaml_column_test.rb:53 `YAMLColumn.new("attr_name").load([])` raises `TypeError` (no implicit conversion of Array
// into String). `Codec::load` takes the column text, an `Option<&str>`: an array is not text.

use loco_orm::{Codec, Yaml};

fn main() {
    let _ = <Yaml<String> as Codec>::load(Some(&[0_u8]));
}
// probe-expects: E0308
