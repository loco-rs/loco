//! The type that says which table a condition is on is part of the public API
//! of every model, so its depth counts against the limits of the tools that
//! read one: the compiler's `recursion_limit`, and the 128 levels of JSON
//! (six to a nested type) `cargo semver-checks` reads.

use loco_orm::__private::ScopeKey;
use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}

fn depth(name: &str) -> usize {
    let mut open = 0;
    let mut deepest = 0;
    for c in name.chars() {
        match c {
            '<' => open += 1,
            '>' => open -= 1,
            _ => {}
        }
        deepest = deepest.max(open);
    }
    deepest
}

#[test]
fn the_key_of_a_table_is_shallow() {
    let key = std::any::type_name::<<Post as ScopeKey>::Key>();
    assert!(depth(key) <= 5, "{} levels: {key}", depth(key));
    assert_eq!(key.matches("::Q").count(), 32, "every digit is there");
}

#[test]
fn a_key_tells_tables_apart() {
    use loco_orm::Cond;
    let one: Cond<Post> = Post::title.eq("a") & Post::title.eq("b");
    let both: Cond<(Post, Comment)> = Post::title.eq("a") & Comment::body.eq("b");
    drop((one, both));
}
