//! Rails: a forbidden value type raises ForbiddenClass when setting headers.
use loco_orm::crypto::Message;

fn main() {
    let mut m = Message::new(None);
    let _ = m.add_header("name", ());
}
