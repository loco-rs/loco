include!("support/models.rs");

// Rails `where("title = 'x'")`: a string is not a condition.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::filter("title = 'x'");
}

fn main() {}
