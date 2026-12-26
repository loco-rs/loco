//! `path(..)` names the handler itself, so a handler that was renamed (here
//! `show` became `show_post`) breaks every link to it at compile time (E0425)
//! instead of leaving a dead URL to be found in production.
use loco_rs::prelude::*;

mod posts {
    use loco_rs::prelude::*;

    pub async fn show_post(Path(id): Path<i64>) -> Result<Response> {
        format::text(&id.to_string())
    }
}

fn main() {
    let _ = path(posts::show, 1);
}
// probe-expects: E0425
