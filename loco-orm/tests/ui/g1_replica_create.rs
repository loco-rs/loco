include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = User::new().set(User::email, "a@x.test").set(User::name, "a").create().on(&db.replica()).await;
}

fn main() {}
