//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateArticles;

impl Change for CreateArticles {
    fn change(&self, s: &mut Schema) {
        s.create_table("articles", |t| {
            t.id();
            t.string("kind").limit(30).null();
            t.string("title").limit(30);
            t.string("slug").limit(30);
            t.text("body").null();
            t.integer("views").default(0);
            t.integer("lock_version").default(0);
            t.timestamp("created_at").null();
            t.timestamp("updated_at").null();
            t.index("slug").unique();
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("article_id");
            t.string("body").limit(30);
            t.index("article_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_articles", CreateArticles),
    )
    .up()
    .await
    .expect("migrate");
}

/// The class names Rails stores in `kind`.
#[db_enum]
pub enum Kind {
    #[stored("FeaturedArticle")]
    FeaturedArticle,
}

#[model(table_name = "articles", sti(column = kind))]
#[has_many(comments: Comment)]
pub struct Article {
    pub id: Id<Article>,
    pub kind: Option<Kind>,
    pub title: String,
    #[validate(uniqueness)]
    pub slug: String,
    pub body: Option<String>,
    pub views: i32,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: Option<Timestamp>,
    #[timestamp(updated)]
    pub updated_at: Option<Timestamp>,
}

#[model(table_name = "articles", sti(column = kind, kinds = [Kind::FeaturedArticle]))]
pub struct FeaturedArticle {
    pub id: Id<FeaturedArticle>,
    pub kind: Kind,
    pub title: String,
    #[validate(uniqueness)]
    pub slug: String,
    pub body: Option<String>,
    pub views: i32,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: Option<Timestamp>,
    #[timestamp(updated)]
    pub updated_at: Option<Timestamp>,
}

#[sti_enum(base = Article, kind = Kind, column = kind)]
#[allow(dead_code)] // the base row is matched by its variant only
pub enum AnyArticle {
    #[base]
    Article(Article),
    FeaturedArticle(FeaturedArticle),
}

#[model(table_name = "comments")]
#[belongs_to(article: Article)]
pub struct Comment {
    pub id: Id<Comment>,
    pub article_id: Id<Article>,
    pub body: String,
}
