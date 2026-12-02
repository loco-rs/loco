use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p1: filter integer column `votes` against a string
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    let _rows: Vec<Post> = posts::table
        .filter(posts::votes.gt("10"))
        .select(Post::as_select())
        .load(&mut conn)?;
    Ok(())
}
