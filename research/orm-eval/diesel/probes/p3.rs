use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p3: filter posts by a users column without joining users
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _rows: Vec<Post> = posts::table
        .filter(users::email.eq("bob@x.test"))
        .select(Post::as_select())
        .load(&mut conn)?;
    Ok(())
}
