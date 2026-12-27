include!("support/models.rs");

// Rails `find_by_title("x")`: there are no dynamic finders.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::find_by_title("x", db).await;
}

fn main() {}
