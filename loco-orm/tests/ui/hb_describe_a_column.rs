include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    // Reflection is asked of a relation; a column is not one.
    let _ = loco_orm::RelationInfo::describe(Post::id);
}

fn main() {}
