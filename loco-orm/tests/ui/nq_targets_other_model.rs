include!("support/models.rs");

// `Graph::targets` lists the drafts of a relation of the graph's own model: a relation of
// another model has no attached drafts here and does not compile.
#[allow(dead_code)]
fn case(post: &Post) {
    let _ = loco_orm::Graph::of(post).targets(Comment::post);
}

fn main() {}
