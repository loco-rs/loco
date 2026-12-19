use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p4: create a post without the required title (idiomatic Insertable struct)
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    let t = chrono::NaiveDateTime::default();
    diesel::insert_into(posts::table)
        .values(NewPost {
            user_id: 1,
            body: None,
            votes: 0,
            published_at: None,
            created_at: t,
            updated_at: t,
        })
        .execute(&mut conn)?;
    Ok(())
}
