include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Comment::create(NewComment { body: "x".into(), author_id: Id::<User>::new(1) }).on(db).await;
}

fn main() {}
