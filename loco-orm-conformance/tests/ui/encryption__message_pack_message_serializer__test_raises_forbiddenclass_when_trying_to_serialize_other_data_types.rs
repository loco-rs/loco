// message_pack_message_serializer_test.rb:44 `serializer.dump("it can only serialize messages!")` raises
// ForbiddenClass: `dump` takes a `Message`.

use loco_orm::msgpack::MessagePackSerializer;

fn main() {
    let _ = MessagePackSerializer::dump("it can only serialize messages!");
}
