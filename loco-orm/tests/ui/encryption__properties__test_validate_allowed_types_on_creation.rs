//! Rails: a forbidden value type raises ForbiddenClass on creation. `Header` is a closed enum.
use loco_orm::crypto::Properties;

struct Forbidden;

fn main() {
    let mut p = Properties::new();
    let _ = p.add("name", Forbidden);
}
