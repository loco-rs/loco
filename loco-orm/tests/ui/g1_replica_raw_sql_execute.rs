include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = loco_orm::raw::sql("DELETE FROM posts").execute(&db.replica()).await;
}

fn main() {}
