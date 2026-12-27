use diesel::connection::SimpleConnection;
use diesel::prelude::*;
#[allow(unused_imports)]
use diesel_scenario::models::*;
use diesel_scenario::schema::{posts, users};

// p4b: create a post without title using the column-tuple insert form
fn main() -> QueryResult<()> {
    let mut conn = SqliteConnection::establish(":memory:").expect("conn");
    let _ = users::table.count();
    conn.batch_execute(include_str!("../migrations/2026-01-01-000000_create_users_posts/up.sql"))?;
    let t = chrono::NaiveDateTime::default();
    diesel::insert_into(users::table)
        .values((users::email.eq("a@x"), users::name.eq("a"), users::created_at.eq(t)))
        .execute(&mut conn)?;
    let r = diesel::insert_into(posts::table)
        .values((posts::user_id.eq(1_i64), posts::votes.eq(0_i64), posts::created_at.eq(t), posts::updated_at.eq(t)))
        .execute(&mut conn);
    println!("{r:?}");
    Ok(())
}
