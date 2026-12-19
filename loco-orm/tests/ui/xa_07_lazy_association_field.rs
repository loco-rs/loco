include!("support/models.rs");

// Rails `post.comments`: associations are read through `related`, not a field.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let post = Post::find(1).on(db).await.unwrap();
    let _ = post.comments;
}

fn main() {}
