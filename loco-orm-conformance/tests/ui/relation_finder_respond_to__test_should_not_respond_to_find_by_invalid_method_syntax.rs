// finder_respond_to_test.rb:49 `assert_not_respond_to Topic, :fail_to_find_by_title`, and so for `find_by_title?`,
// `fail_to_find_or_create_by_title` and `find_or_create_by_title?`. There is no method-name parser: a name that is not a
// function of the model does not compile (`?` cannot be part of a Rust name, `_q` stands for it).

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn probe(db: &Db) {
    let _ = Topic::fail_to_find_by_title("The First Topic", db).await;
    let _ = Topic::find_by_title_q("The First Topic", db).await;
    let _ = Topic::fail_to_find_or_create_by_title("Nonexistent Title", db).await;
    let _ = Topic::find_or_create_by_title_q("Nonexistent Title", db).await;
}

fn main() {}
