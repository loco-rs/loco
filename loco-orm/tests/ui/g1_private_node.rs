include!("support/models.rs");

#[allow(dead_code)]
fn case() -> loco_orm::__private::Node {
    loco_orm::__private::Node::column("users", "name")
}

fn main() {}
// probe-expects: E0433
