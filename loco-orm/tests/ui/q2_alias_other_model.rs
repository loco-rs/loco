include!("support/models.rs");

alias!(pub Earlier = Post as "earlier");

#[allow(dead_code)]
fn foreign_column() {
    // An alias of `posts` has the columns of `Post`, not those of another model.
    let _ = Earlier::col(User::name);
}

fn main() {}
