include!("support/models.rs");

alias!(pub Earlier = Post as "earlier");

#[allow(dead_code)]
async fn source_not_read(db: &Db) {
    // `User::posts` starts from users, which this query does not read.
    let _ = Comment::query().eager_load_as::<Earlier, _, _>(User::posts).all().on(db).await;
}

fn main() {}
