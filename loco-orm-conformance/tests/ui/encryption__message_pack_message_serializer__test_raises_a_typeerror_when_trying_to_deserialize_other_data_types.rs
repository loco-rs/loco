// message_pack_message_serializer_test.rb:38 `serializer.load(:it_can_only_deserialize_strings)` raises TypeError:
// `load` takes bytes.

use loco_orm::msgpack::MessagePackSerializer;

fn main() {
    let _ = MessagePackSerializer::load(5_u32);
}
