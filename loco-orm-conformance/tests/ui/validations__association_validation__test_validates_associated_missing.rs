// validations/association_validation_test.rb:71 `Reply.validates_presence_of(:topic)`: a reply
// created with no topic is not `valid?` (`errors[:topic]` is not empty). The required parent is
// the field's type, `Id<Topic>`: a reply created without its `topic_id` does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

#[model(table_name = "replies")]
#[belongs_to(topic: Topic)]
pub struct Reply {
    pub id: Id<Reply>,
    pub title: String,
    pub topic_id: Id<Topic>,
}

async fn create(db: &Db) -> Result<Reply> {
    Reply::create(NewReply { title: "A reply".into() }).on(db).await
}

fn main() {}
