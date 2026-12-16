//! Preload (D1860): includes vs preload vs eager_load, strict_loading at three levels, polymorphic and
//! has_many through preloads with nested hashes. Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePreload;

impl Change for CreatePreload {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.boolean("active").default(true);
        });
        s.create_table("categories", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.big_integer("category_id").null();
            t.string("title").limit(20);
            t.boolean("published").default(false);
            t.index(&["author_id"][..]);
            t.foreign_key("author_id", "authors", "id");
            t.foreign_key("category_id", "categories", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("author_id").null();
            t.string("body").limit(20);
            t.integer("score");
            t.index(&["post_id"][..]);
            t.foreign_key("post_id", "posts", "id");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("tag_id");
            t.index(&["post_id"][..]);
            t.foreign_key("post_id", "posts", "id");
            t.foreign_key("tag_id", "tags", "id");
        });
        s.create_table("pictures", |t| {
            t.id();
            t.morph("imageable");
            t.string("url").limit(30);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000044, "create_preload", CreatePreload),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
#[has_many(comments: Comment, foreign_key = author_id)]
#[has_many(pictures: Picture, as = imageable)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
}

#[model]
#[has_many(posts: Post)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
#[belongs_to(category: Category)]
#[has_many(comments: Comment)]
#[has_many(good_comments: Comment, foreign_key = post_id,
    scope = |q| q.filter(Comment::score.ge(4)).order(Comment::id))]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(pictures: Picture, as = imageable)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub category_id: Option<Id<Category>>,
    pub title: String,
    pub published: bool,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(author: Author)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub body: String,
    pub score: i32,
}

#[model]
#[has_many(taggings: Tagging)]
#[has_many(posts: Post, through = taggings, source = post)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model]
pub struct Picture {
    pub id: Id<Picture>,
    #[polymorphic(Author, Post)]
    pub imageable: PictureImageable,
    pub url: String,
}

/// Model-level strict loading (Rails `self.strict_loading_by_default = true`): the same tables read through
/// a model that refuses every lazy association read.
#[model(table_name = "posts", strict_loading_by_default)]
#[belongs_to(author: Author, foreign_key = author_id)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct StrictPost {
    pub id: Id<StrictPost>,
    pub author_id: Id<Author>,
    pub category_id: Option<Id<Category>>,
    pub title: String,
    pub published: bool,
}

/// `has_many :posts, strict_loading: true` on one association.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id, strict_loading)]
pub struct StrictAuthor {
    pub id: Id<StrictAuthor>,
    pub name: String,
    pub active: bool,
}
