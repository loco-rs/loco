include!("support/models.rs");

// Rails `where(..).update_all(..)` without naming the change.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::filter(Post::votes.gt(1)).update_all().on(db).await;
}

fn main() {}
