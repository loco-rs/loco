use loco_rs::controller::extractor::auth::JWTWithUser;

struct NotAUser;

async fn handler(_auth: JWTWithUser<NotAUser>) {}

fn main() {}
