//! Scopes (D1855): authors and articles. Articles have a default scope (`deleted = false`),
//! named scopes with arguments and an extension.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateScopes;

impl Change for CreateScopes {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("articles", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(30);
            t.string("status").limit(10);
            t.integer("views");
            t.boolean("deleted");
            t.timestamp("created_at");
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_scopes", CreateScopes),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(articles: Article)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// Rails `default_scope { where(deleted: false) }`.
fn live(q: Query<Article>) -> Query<Article> {
    q.filter(Article::deleted.eq(false))
}

#[model(default_scope = live)]
#[belongs_to(author: Author)]
pub struct Article {
    pub id: Id<Article>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
    pub views: i32,
    pub deleted: bool,
    pub created_at: Timestamp,
}

/// `scope :published`, `scope :popular, ->(n) {..}`, `scope :titled, ->(prefix) {..}` and the
/// `Pagination` extension.
pub trait ArticleScopes: Sized {
    fn published(self) -> Self;
    fn popular(self, at_least: i32) -> Self;
    fn titled(self, prefix: &str) -> Self;
    fn page(self, number: u64, per: u64) -> Self;
}

impl<L> ArticleScopes for Query<Article, Article, L> {
    fn published(self) -> Self {
        self.filter(Article::status.eq("published"))
    }
    fn popular(self, at_least: i32) -> Self {
        self.filter(Article::views.ge(at_least))
    }
    fn titled(self, prefix: &str) -> Self {
        self.filter(Article::title.starts_with(prefix))
    }
    fn page(self, number: u64, per: u64) -> Self {
        self.limit(per).offset((number - 1) * per)
    }
}
