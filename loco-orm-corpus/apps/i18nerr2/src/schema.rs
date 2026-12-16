//! I18nerr (D2800): posts with validated columns, STI `FeaturedPost`, and comments, to read messages and names under translations.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateI18nerr;

impl Change for CreateI18nerr {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(40).null();
            t.integer("qty").null();
            t.string("status").limit(8).null();
            t.string("kind").limit(16).null();
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id").null();
            t.string("body").limit(40).null();
            t.index(&["post_id"][..]);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000060, "create_i18nerr2", CreateI18nerr),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum PostKind {
    #[stored("FeaturedPost")]
    Featured,
}

#[model(table_name = "posts", sti(column = kind))]
#[has_many(comments: Comment, autosave)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, length(minimum = 3, maximum = 10))]
    pub title: Option<String>,
    #[validate(numericality(greater_than = 0))]
    pub qty: Option<i32>,
    #[validate(inclusion = ["draft", "live"])]
    pub status: Option<String>,
    pub kind: Option<PostKind>,
}

#[model(table_name = "posts", sti(column = kind, kinds = [PostKind::Featured]))]
pub struct FeaturedPost {
    pub id: Id<FeaturedPost>,
    #[validate(presence, length(minimum = 3, maximum = 10))]
    pub title: Option<String>,
    #[validate(numericality(greater_than = 0))]
    pub qty: Option<i32>,
    #[validate(inclusion = ["draft", "live"])]
    pub status: Option<String>,
    pub kind: PostKind,
}

#[model]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    #[validate(presence)]
    pub body: Option<String>,
}

/// `Class.new(ActiveRecord::Base) { self.table_name = "posts" }` with messages of its own (I10).
#[model(table_name = "posts")]
pub struct Memo {
    pub id: Id<Memo>,
    #[validate(
        presence(message = "must be set"),
        length(minimum = 3, message = "%{attribute} is under %{count}")
    )]
    pub title: Option<String>,
    #[validate(numericality(greater_than = 0, message = "has to be above %{count}"))]
    pub qty: Option<i32>,
}
