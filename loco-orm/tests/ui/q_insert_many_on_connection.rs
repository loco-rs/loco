include!("support/models.rs");
use loco_orm::Connection;

#[allow(dead_code)]
async fn case(db: &Connection) {
    let rows = [User::new().email("a@x.test").name("a")];
    let _ = User::insert_many(rows).run(db).await;
}

fn main() {}
