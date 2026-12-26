// associations_test.rb:1477 `Preloader.new(records: [post], associations: :author, available_records: [[some_other_record]])`
// hands a `Category` that has the author's id to an author preload and expects it not to become the post's author. The pool is
// typed by the relation: `Post::author.available(..)` takes `Author` rows, so a row of another model cannot be passed.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "categories")]
pub struct Category {
    pub id: Id<Category>,
}

#[model(table_name = "posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

/// `some_other_record.association(:author)` raises: a category has no author.
fn no_association(other: &Category) {
    let _ = other.assoc(Category::author);
}

async fn probe(db: &Db, post: Post, other: Category) -> Result<()> {
    Preloader::on(vec![post]).includes(Post::author.available([other])).run().on(db).await?;
    Ok(())
}

fn main() {}
