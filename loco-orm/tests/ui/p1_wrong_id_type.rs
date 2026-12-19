include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::user_id.eq(Id::<Post>::new(1));
}

fn main() {}
