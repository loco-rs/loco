include!("support/models.rs");
use loco_orm::sql::avg;

#[allow(dead_code)]
fn assign_a_double() {
    // A double may be compared with an integer, never stored in one: `votes` is an `i32`.
    let mean = Post::query().select(avg(Post::votes)).scalar();
    let _ = Post::query().all_rows().change().set(Post::votes, mean);
}

fn main() {}
