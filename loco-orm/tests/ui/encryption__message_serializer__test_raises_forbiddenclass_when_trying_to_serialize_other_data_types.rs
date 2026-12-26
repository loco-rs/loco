//! Rails: dumping a non-Message raises ForbiddenClass. Here `dump` takes `&Message`.
use loco_orm::crypto::JsonSerializer;

fn main() {
    let _ = JsonSerializer::dump(&"not a message");
}
