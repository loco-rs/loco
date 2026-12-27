//! Rails: dumping a non-Message raises ForbiddenClass. Here `dump` takes `&Message`.
use loco_orm::msgpack::MessagePackSerializer;

fn main() {
    let _ = MessagePackSerializer::dump(&"not a message");
}
