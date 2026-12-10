include!("support/models.rs");

// Rails `Post.create(title: "x")` without the required `user_id`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::new().title("x").create(db).await;
}

fn main() {}
