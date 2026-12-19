include!("support/models.rs");

#[model]
pub struct Trash {
    pub id: Id<Trash>,
    #[soft_delete]
    pub deleted_at: Timestamp,
}

fn main() {}
