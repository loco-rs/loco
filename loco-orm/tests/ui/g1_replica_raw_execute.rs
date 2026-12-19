include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = loco_orm::raw::execute("DELETE FROM posts").run().on(&db.replica()).await;
}

fn main() {}
