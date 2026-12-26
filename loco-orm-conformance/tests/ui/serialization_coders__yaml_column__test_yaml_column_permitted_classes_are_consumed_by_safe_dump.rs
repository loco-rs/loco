// coders/yaml_column_test.rb:102 `coder.dump([Time.new])` with only the default permitted classes raises `Psych::DisallowedClass`.
// The coder's type is the permitted class list: a list of strings cannot hold a time, so dumping one is a type error.

use loco_orm::{Codec, Yaml};

fn probe() {
    let times = vec![chrono::Utc::now()];
    let _ = <Yaml<Vec<String>> as Codec>::dump(&times);
}

fn main() {}
