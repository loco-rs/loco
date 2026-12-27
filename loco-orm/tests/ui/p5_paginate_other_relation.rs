include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let page = Post::query().includes(Post::user).paginate(1, 10).on(db).await.unwrap();
    for post in &page.items {
        let _ = post.comments();
    }
}

fn main() {}
