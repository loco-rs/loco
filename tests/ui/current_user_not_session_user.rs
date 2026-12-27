use loco_rs::prelude::*;

struct NotAUser;

#[debug_handler(state = AppContext)]
async fn handler(_user: CurrentUser<NotAUser>) {}

fn main() {}
