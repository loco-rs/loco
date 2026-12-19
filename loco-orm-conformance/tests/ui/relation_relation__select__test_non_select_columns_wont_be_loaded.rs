// relation/select_test.rb:142 `Post.select("UPPER(title) AS title").first.body` raises `MissingAttributeError`. A partial select is typed: it
// yields the selected column only, so an unselected attribute is not a field of the result.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn partial(db: &Db) -> Result<Option<String>> {
    let titles: Vec<Option<String>> = Post::query().select(Post::title).all().on(db).await?;
    Ok(titles[0].body.clone())
}

fn main() {}
