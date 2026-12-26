//! Migrations and models. Two PostgreSQL schemas (`editorial`, `archive`) hold the qualified
//! tables; the generated columns and the tsvector are the database's.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateNewsdesk;

impl Change for CreateNewsdesk {
    fn change(&self, s: &mut Schema) {
        s.create_table("desks", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("name").limit(64);
            t.unique("slug");
        });
        s.create_table("stories", |t| {
            t.id();
            t.bigint("desk_id");
            t.string("slug").limit(64);
            t.string("title").limit(200);
            t.text("body");
            t.integer("priority").default(0);
            t.integer("title_len").generated("LENGTH(title)");
            t.string("headline").generated("UPPER(title)");
            t.unique("slug");
            t.foreign_key("desks").column("desk_id");
            t.check_constraint("chk_stories_priority", "priority BETWEEN 0 AND 9");
        });
        s.on(Dialect::Postgres, |s| {
            s.execute(
                "ALTER TABLE stories ADD COLUMN search_vector tsvector GENERATED ALWAYS AS (\
                 setweight(to_tsvector('english', coalesce(title, '')), 'A') || \
                 setweight(to_tsvector('english', coalesce(body, '')), 'B')) STORED",
            );
            s.add_index("stories", "search_vector").using("gin");
            s.execute("CREATE SCHEMA IF NOT EXISTS editorial");
            s.execute("CREATE SCHEMA IF NOT EXISTS archive");
            s.execute(
                "CREATE TABLE editorial.bylines (id bigserial PRIMARY KEY, \
                 story_id bigint NOT NULL, name varchar(64) NOT NULL)",
            );
            s.execute(
                "CREATE TABLE archive.stories (id bigint PRIMARY KEY, \
                 slug varchar(64) NOT NULL UNIQUE, title varchar(200) NOT NULL, \
                 archived_at timestamp(6) NOT NULL)",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_newsdesk", CreateNewsdesk),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Desk {
    pub id: i64,
    pub slug: String,
    pub name: String,
}

#[model]
pub struct Story {
    pub id: i64,
    pub desk_id: i64,
    pub slug: String,
    pub title: String,
    pub body: String,
    pub priority: i32,
    #[column(generated)]
    pub title_len: Option<i32>,
    #[column(generated)]
    pub headline: Option<String>,
}

#[model(table_name = "editorial.bylines")]
pub struct Byline {
    pub id: i64,
    pub story_id: i64,
    pub name: String,
}

#[model(table_name = "archive.stories")]
pub struct Archived {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub archived_at: chrono::NaiveDateTime,
}
