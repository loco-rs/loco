include!("support/models.rs");
use loco_orm::Connection;

#[allow(dead_code)]
async fn case(db: &Connection) {
    let rows = [User::new().set(User::email, "a@x.test").set(User::name, "a")];
    let _ = User::insert_all(rows).run().on(db).await;
}

fn main() {}
