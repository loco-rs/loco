//! Storedproc (D2000): tables, then database views over them; on PostgreSQL a schema-qualified view and a
//! materialized view too. Models over views are read-only (`#[model(view)]`).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::Dialect;

pub struct CreateStoredproc;

impl Change for CreateStoredproc {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(10);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(10);
            t.string("status").limit(10);
            t.integer("views");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("categories", |t| {
            t.id();
            t.string("name").limit(10);
            t.big_integer("parent_id").null();
        });
        s.create_view(
            "published_posts",
            "SELECT id, author_id, title, views FROM posts WHERE status = 'published'",
        );
        s.create_view(
            "author_stats",
            "SELECT author_id, COUNT(*) AS posts_count, SUM(views) AS total_views FROM posts GROUP BY author_id",
        );
    }
}

/// PostgreSQL only: a schema-qualified view and a materialized view.
pub struct CreateReports;

impl Change for CreateReports {
    fn change(&self, s: &mut Schema) {
        s.execute("CREATE SCHEMA IF NOT EXISTS reports");
        s.execute(
            "CREATE VIEW reports.author_totals AS SELECT a.name AS name, COUNT(p.id) AS n \
             FROM authors a LEFT JOIN posts p ON p.author_id = a.id GROUP BY a.name",
        );
        s.execute(
            "CREATE MATERIALIZED VIEW reports.popular_posts AS SELECT id, title, views FROM posts WHERE views >= 100",
        );
    }
}

pub async fn migrate(db: &Db) {
    let mut migrations =
        Migrations::new().add(20260401000001, "create_storedproc", CreateStoredproc);
    if db.dialect() == Dialect::Postgres {
        migrations = migrations.add(20260401000002, "create_reports", CreateReports);
    }
    Migrator::new(db, migrations).up().await.expect("migrate");
}

#[model]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
    pub views: i32,
}

#[model]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    pub parent_id: Option<Id<Category>>,
}

/// `CREATE VIEW published_posts`: a view with a key.
#[model(view, table_name = "published_posts")]
pub struct PublishedPost {
    #[primary_key]
    pub id: Id<Post>,
    pub author_id: i64,
    pub title: String,
    pub views: i32,
}

/// `CREATE VIEW author_stats`: a view with no key.
#[model(view, table_name = "author_stats")]
pub struct AuthorStat {
    pub author_id: i64,
    pub posts_count: i64,
    pub total_views: i64,
}

/// PostgreSQL: `reports.author_totals`, a view in another schema.
#[model(view, table_name = "reports.author_totals")]
pub struct AuthorTotal {
    pub name: String,
    pub n: i64,
}

/// PostgreSQL: `reports.popular_posts`, a materialized view.
#[model(view, table_name = "reports.popular_posts")]
pub struct PopularPost {
    #[primary_key]
    pub id: Id<Post>,
    pub title: String,
    pub views: i32,
}

/// `with(hot: Post.where(views >= 100).select(:id))`.
#[model(table_name = "hot")]
pub struct Hot {
    #[primary_key]
    pub id: Id<Post>,
}

/// `with_recursive(tree: [anchor, step])`.
#[model(table_name = "tree")]
pub struct Tree {
    #[primary_key]
    pub id: Id<Category>,
    pub depth: i32,
}
