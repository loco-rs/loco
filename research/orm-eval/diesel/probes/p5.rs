use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p5: read a post's user without loading it (there is no relation field)
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    let post: Post = posts::table.select(Post::as_select()).first(&mut conn)?;
    let _email = &post.user.email;
    Ok(())
}
