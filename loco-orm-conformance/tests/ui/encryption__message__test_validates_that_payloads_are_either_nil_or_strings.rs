// message_test.rb:33 `Message.new(payload: Date.new)` raises ForbiddenClass: a payload is nil or a string.
// Here a payload is `Option<Vec<u8>>`, so a date does not compile.

use loco_orm::crypto::Message;

fn main() {
    let _ = Message::new(Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()));
}
