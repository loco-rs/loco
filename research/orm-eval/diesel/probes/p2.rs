use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p2: filter on a column that does not exist on posts
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    let _rows: Vec<Post> = posts::table
        .filter(posts::subject.eq("x"))
        .select(Post::as_select())
        .load(&mut conn)?;
    Ok(())
}
