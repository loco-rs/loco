//! `path(..)` takes a route handler. A function that is not one (it is not
//! `async`, so axum's `Handler` is not implemented for it) is refused.
use loco_rs::prelude::*;

fn not_a_handler(id: i64) -> String {
    id.to_string()
}

fn main() {
    let _ = path(not_a_handler, 1);
}
