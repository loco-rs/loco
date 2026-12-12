include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::new().email("a@x.test").name("a").create(&db.replica()).await;
}

fn main() {}
