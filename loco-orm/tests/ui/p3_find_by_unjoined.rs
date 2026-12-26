include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::find_by(User::email.eq("a")).on(db).await;
}

fn main() {}
