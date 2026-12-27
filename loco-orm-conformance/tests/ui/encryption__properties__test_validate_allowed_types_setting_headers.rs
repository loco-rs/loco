// properties_test.rb:51 `properties["some_value"] = MyClass.new` raises ForbiddenClass.

use loco_orm::crypto::Message;

struct MyClass;

fn main() {
    let mut message = Message::new(None);
    let _ = message.add_header("some_value", MyClass);
}
