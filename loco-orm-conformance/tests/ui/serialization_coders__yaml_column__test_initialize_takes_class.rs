// coders/yaml_column_test.rb `YAMLColumn.new("attr_name", Object).object_class`: a coder is built at run time with the class it expects.
// The class is the type parameter of `Yaml<T>`, fixed at compile time; a coder has no `object_class` to read back.

use loco_orm::Yaml;

fn probe() {
    let _ = Yaml::<Vec<String>>::object_class();
}

fn main() {}
// probe-expects: E0599
