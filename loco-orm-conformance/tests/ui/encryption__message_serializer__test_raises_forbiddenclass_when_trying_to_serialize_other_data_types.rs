// message_serializer_test.rb:61 `serializer.dump("it can only serialize messages!")` raises ForbiddenClass:
// `dump` takes a `Message`.

use loco_orm::crypto::JsonSerializer;

fn main() {
    let _ = JsonSerializer::dump("it can only serialize messages!");
}
