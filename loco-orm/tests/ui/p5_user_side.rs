include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let users = User::query().with(User::posts.with(Post::user)).all(db).await.unwrap();
    for user in &users {
        for post in user.posts() {
            let _ = post.comments();
        }
    }
}

fn main() {}
