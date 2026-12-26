//! Migrations and models for the aliases app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateArticles;
impl Change for CreateArticles {
    fn change(&self, s: &mut Schema) {
        s.create_table("articles", |t| {
            t.id();
            t.string("title").limit(64);
            t.text("summary").null();
            t.integer("hits").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_articles", CreateArticles);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[derive(serde::Serialize)]
#[model(alias_attribute(heading = "title", blurb = "summary", reads = "hits"))]
pub struct Article {
    pub id: Id<Article>,
    #[validate(length(minimum = 1, maximum = 10))]
    pub title: String,
    pub summary: Option<String>,
    #[column(default)]
    pub hits: i32,
}
