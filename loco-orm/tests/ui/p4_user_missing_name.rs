include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::create(NewUser { email: "e@x.test".into() }).on(db).await;
}

fn main() {}
