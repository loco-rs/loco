include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let users = User::query().includes(User::posts.includes(Post::user)).all().on(db).await.unwrap();
    for user in &users {
        for post in user.posts() {
            let _ = post.comments();
        }
    }
}

fn main() {}
