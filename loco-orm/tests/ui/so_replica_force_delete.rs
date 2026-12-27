include!("support/models.rs");

#[model]
pub struct Trash {
    pub id: Id<Trash>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[allow(dead_code)]
async fn case(db: &Db, trash: Trash) {
    let _ = trash.force_destroy().on(&db.replica()).await;
}

fn main() {}
