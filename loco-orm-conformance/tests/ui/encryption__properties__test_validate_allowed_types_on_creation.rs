// properties_test.rb:41 `Properties.new(my_class: MyClass.new)` raises ForbiddenClass: only strings, messages,
// numbers, booleans and nil are header values. A header is the closed `Header` type.

use loco_orm::crypto::Properties;

struct MyClass;

fn main() {
    let mut properties = Properties::new();
    let _ = properties.add("my_class", MyClass);
}
