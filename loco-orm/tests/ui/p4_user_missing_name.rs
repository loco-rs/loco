include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::new().email("e@x.test").create(db).await;
}

fn main() {}
