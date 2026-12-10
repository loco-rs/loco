include!("support/models.rs");

// A `#[projection]` field reads the column of its name at the column's own type.
#[projection(Post)]
pub struct PostLine {
    pub id: Id<Post>,
    pub title: i64,
}

#[allow(dead_code)]
fn select_as_checks_field_types() {
    let _ = Post::query().select_as::<PostLine>();
}

fn main() {}
