use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p7: compare the timestamp published_at with an integer
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    let _rows: Vec<Post> = posts::table
        .filter(posts::published_at.gt(1_700_000_000_i64))
        .select(Post::as_select())
        .load(&mut conn)?;
    Ok(())
}
