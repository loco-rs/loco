include!("support/models.rs");

// A forgotten `.await` on a finder.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let post = Post::find(1).on(db);
    let _ = post.title;
}

fn main() {}
