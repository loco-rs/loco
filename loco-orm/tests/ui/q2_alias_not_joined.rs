include!("support/models.rs");

alias!(pub Earlier = Post as "earlier");

#[allow(dead_code)]
fn unjoined() {
    // The alias is a table of its own: it must be joined before it is read.
    let _ = Post::query().filter(Earlier::col(Post::title).eq("x"));
}

fn main() {}
