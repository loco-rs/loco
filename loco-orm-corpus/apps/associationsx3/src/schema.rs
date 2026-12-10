//! Migrations and models, written from the guide alone: associations over a key that is not `id`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("writers", |t| {
            t.id();
            t.string("uid").limit(10);
            t.string("name").limit(20);
            t.unique("uid");
        });
        s.create_table("articles", |t| {
            t.id();
            t.string("writer_uid").limit(10).null();
            t.string("title").limit(20);
            t.integer("position");
            t.boolean("published");
            t.index("writer_uid");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_associationsx3", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(articles: Article, foreign_key = writer_uid, primary_key = uid, inverse_of = writer)]
#[has_one(latest: Article, foreign_key = writer_uid, primary_key = uid,
    scope = |q: Query<Article>| q.order_by(Article::position.desc()))]
#[has_one(top_published: Article, foreign_key = writer_uid, primary_key = uid,
    scope = |q: Query<Article>| q.filter(Article::published.eq(true)).order_by(Article::position.asc()))]
pub struct Writer {
    pub id: Id<Writer>,
    pub uid: String,
    pub name: String,
}

#[model]
#[belongs_to(writer: Writer, foreign_key = writer_uid, primary_key = uid, inverse_of = articles)]
pub struct Article {
    pub id: Id<Article>,
    pub writer_uid: Option<String>,
    pub title: String,
    pub position: i32,
    pub published: bool,
}
