include!("support/models.rs");

#[allow(dead_code)]
fn case(post: Post) {
    let _ = post.change().set(Post::title, None::<String>);
}

fn main() {}
