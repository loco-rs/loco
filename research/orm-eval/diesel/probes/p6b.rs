use diesel::prelude::*;
use diesel_migrations::MigrationHarness;
use diesel_scenario::models::*;
use diesel_scenario::scenario;
use diesel_scenario::schema::posts;

// p6b: clearing a nullable column through the derived AsChangeset + save_changes
fn main() -> scenario::Res<()> {
    let mut conn = SqliteConnection::establish(":memory:")?;
    conn.run_pending_migrations(scenario::MIGRATIONS)?;
    scenario::seed(&mut conn)?;
    let mut post: Post = posts::table.filter(posts::title.eq("A1")).select(Post::as_select()).first(&mut conn)?;
    println!("before: body = {:?}", post.body);
    post.body = None;
    let saved: Post = post.save_changes(&mut conn)?;
    println!("after save_changes(body = None): body = {:?}", saved.body);
    Ok(())
}
