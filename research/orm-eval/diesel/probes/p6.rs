use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p6: set the NOT NULL title to NULL
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    diesel::update(posts::table.find(1_i64))
        .set(posts::title.eq(None::<String>))
        .execute(&mut conn)?;
    Ok(())
}
