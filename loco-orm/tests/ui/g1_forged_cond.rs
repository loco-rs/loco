include!("support/models.rs");

use loco_orm::expr::IntoExpr;

#[allow(dead_code)]
fn case() -> Query<Post> {
    Post::query().filter(Cond::<Post>::from_node(User::name.into_node()))
}

fn main() {}
