include!("support/models.rs");
use loco_orm::sql::count;

// D71.7: a common table's select must return the shape model's fields in order.
#[model(table_name = "tally")]
pub struct Tally {
    #[primary_key]
    pub user_id: Id<User>,
    pub posts: i64,
}

#[allow(dead_code)]
fn case() {
    let _ = Query::<Tally>::cte(Post::query().select((Post::title, count())));
}

fn main() {}
