//! Archive (D1841): strict_loading, preload / eager_load / includes with conditions, left joins, merged
//! association scopes, find_each with includes. Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateArchive;

impl Change for CreateArchive {
    fn change(&self, s: &mut Schema) {
        s.create_table("collections", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("tier");
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.boolean("active").default(true);
        });
        s.create_table("documents", |t| {
            t.id();
            t.bigint("collection_id");
            t.bigint("author_id").null();
            t.string("title").limit(30);
            t.integer("year");
            t.boolean("published").default(false);
            t.index(&["collection_id"][..]);
            t.index(&["author_id"][..]);
            t.foreign_key("collections").column("collection_id");
            t.foreign_key("authors").column("author_id");
        });
        s.create_table("reviews", |t| {
            t.id();
            t.bigint("document_id");
            t.integer("score");
            t.boolean("flagged").default(false);
            t.index(&["document_id"][..]);
            t.foreign_key("documents").column("document_id");
        });
        s.create_table("labels", |t| {
            t.id();
            t.bigint("document_id");
            t.string("name").limit(20);
            t.index(&["document_id"][..]);
            t.foreign_key("documents").column("document_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000043, "create_archive", CreateArchive),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(documents: Document)]
#[has_many(published_documents: Document, foreign_key = collection_id,
    scope = |q| q.filter(Document::published.eq(true)).order(Document::id))]
#[has_many(reviews: Review, through = documents, source = reviews)]
pub struct Collection {
    pub id: Id<Collection>,
    pub name: String,
    pub tier: i32,
}

#[model]
#[has_many(documents: Document, strict_loading)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
}

#[model]
#[belongs_to(collection: Collection)]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
#[has_many(labels: Label)]
#[has_many(good_reviews: Review, foreign_key = document_id,
    scope = |q| q.filter(Review::score.ge(4)).order(Review::id))]
pub struct Document {
    pub id: Id<Document>,
    pub collection_id: Id<Collection>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub year: i32,
    pub published: bool,
}

#[model]
#[belongs_to(document: Document)]
pub struct Review {
    pub id: Id<Review>,
    pub document_id: Id<Document>,
    pub score: i32,
    pub flagged: bool,
}

#[model]
#[belongs_to(document: Document)]
pub struct Label {
    pub id: Id<Label>,
    pub document_id: Id<Document>,
    pub name: String,
}
