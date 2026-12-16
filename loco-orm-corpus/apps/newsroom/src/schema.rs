//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateNewsroom;

impl Change for CreateNewsroom {
    fn change(&self, s: &mut Schema) {
        s.create_table("sections", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("name").limit(64);
            t.unique("slug");
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(128);
            t.string("handle").limit(32);
            t.text("bio").null();
            t.unique("handle");
        });
        s.create_table("articles", |t| {
            t.id();
            t.big_integer("section_id");
            t.big_integer("author_id");
            t.string("slug").limit(64);
            t.string("title").limit(200);
            t.text("body");
            t.string("status").limit(12).default("draft");
            t.timestamp("publish_at").null();
            t.timestamp("published_at").null();
            t.integer("views").default(0);
            t.integer("revision_no").default(0);
            t.unique("slug");
            t.index(&["status", "publish_at"][..]);
            t.foreign_key("section_id", "sections", "id");
            t.foreign_key("author_id", "authors", "id");
            t.check(
                "chk_articles_status",
                "status IN ('draft','scheduled','published','archived')",
            );
        });
        s.create_table("revisions", |t| {
            t.id();
            t.big_integer("article_id");
            t.integer("number");
            t.jsonb("diff");
            t.timestamp("created_at");
            t.unique(&["article_id", "number"][..]).name("ux_revisions");
            t.foreign_key("article_id", "articles", "id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(48);
            t.unique("name");
        });
        s.create_table("taggings", |t| {
            t.big_integer("article_id");
            t.big_integer("tag_id");
            t.primary_key(&["article_id", "tag_id"][..]);
            t.foreign_key("article_id", "articles", "id");
            t.foreign_key("tag_id", "tags", "id");
        });
        // Full-text search is PostgreSQL's: a tsvector kept by the database from title (weight A)
        // and body (B), with a GIN index. SQLite has no such column; the search steps fall back
        // to LIKE there. The model does not map the column (the guide's `Tsvector` is a value
        // type; ranking has no typed form, see SPEC gap G1).
        s.on(Dialect::Postgres, |s| {
            s.execute(
                "ALTER TABLE articles ADD COLUMN search_vector tsvector GENERATED ALWAYS AS (\
                 setweight(to_tsvector('english', coalesce(title, '')), 'A') || \
                 setweight(to_tsvector('english', coalesce(body, '')), 'B')) STORED",
            );
            s.add_index("articles", "search_vector").using("gin");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_newsroom", CreateNewsroom),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(articles: Article)]
pub struct Section {
    pub id: Id<Section>,
    pub slug: String,
    pub name: String,
}

#[model]
#[has_many(articles: Article)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub handle: String,
    pub bio: Option<String>,
}

#[model]
#[belongs_to(section: Section)]
#[belongs_to(author: Author)]
#[has_many(revisions: Revision)]
pub struct Article {
    pub id: Id<Article>,
    pub section_id: Id<Section>,
    pub author_id: Id<Author>,
    pub slug: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub publish_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub views: i32,
    pub revision_no: i32,
}

#[model]
#[belongs_to(article: Article)]
pub struct Revision {
    pub id: Id<Revision>,
    pub article_id: Id<Article>,
    pub number: i32,
    pub diff: Json<serde_json::Value>,
    pub created_at: Timestamp,
}

#[model]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(primary_key = (article_id, tag_id))]
#[belongs_to(article: Article)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub article_id: Id<Article>,
    pub tag_id: Id<Tag>,
}
