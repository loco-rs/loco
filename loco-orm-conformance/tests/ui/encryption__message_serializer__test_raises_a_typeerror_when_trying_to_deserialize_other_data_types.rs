// message_serializer_test.rb:55 `serializer.load(:it_can_only_deserialize_strings)` raises TypeError:
// `load` takes `&str`.

use loco_orm::crypto::JsonSerializer;

fn main() {
    let _ = JsonSerializer::load(5_u32);
}
