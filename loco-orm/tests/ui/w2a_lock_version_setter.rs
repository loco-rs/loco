use loco_orm::prelude::*;

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

// The version is the database's to move; a changeset has no setter for it.
fn main() {
    let doc: Doc = todo!();
    let _ = doc.change().lock_version(5);
}
// probe-expects: E0599
