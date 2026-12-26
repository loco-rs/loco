//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models of the ten cms tables
//! (SPEC section 2). Enum columns are plain `String` / `i16` here: the labels are printed as stored.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCms;

impl Change for CreateCms {
    fn change(&self, s: &mut Schema) {
        s.create_table("sites", |t| {
            t.id();
            t.string("host").limit(255);
            t.string("name").limit(100);
            t.string("default_locale").limit(10).default("en");
            t.string("time_zone").limit(64).default("UTC");
            t.jsonb("settings");
            t.timestamps();
            t.unique("host");
        });
        s.create_table("authors", |t| {
            t.id();
            t.bigint("site_id");
            t.string("email").limit(255);
            t.string("display_name").limit(100);
            t.enum_int("role", [0, 1, 2]).default(0);
            t.text("bio").null();
            t.timestamps();
            t.unique(&["site_id", "email"][..]);
            t.foreign_key("sites")
                .column("site_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("pages", |t| {
            t.id();
            t.bigint("site_id");
            t.bigint("parent_id").null();
            t.string("slug").limit(200);
            t.string("path").limit(2000);
            t.string("path_digest").limit(64);
            t.integer("depth").default(0);
            t.integer("position").default(0);
            t.string("title").limit(255);
            t.enum_text("status", ["draft", "scheduled", "published", "archived"])
                .default("draft");
            t.timestamp("publish_at").null();
            t.timestamp("published_at").null();
            t.bigint("author_id").null();
            t.bigint("current_version_id").null();
            t.string("template").limit(50).default("default");
            t.jsonb("metadata");
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique(&["site_id", "parent_id", "slug"][..]);
            t.unique(&["site_id", "path_digest"][..]);
            t.index(&["site_id", "status", "publish_at"][..]);
            t.index(&["parent_id", "position", "id"][..]);
            t.foreign_key("sites")
                .column("site_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("pages")
                .column("parent_id")
                .on_delete(OnDelete::Restrict);
            t.foreign_key("authors")
                .column("author_id")
                .on_delete(OnDelete::SetNull);
        });
        s.create_table("page_versions", |t| {
            t.id();
            t.bigint("page_id");
            t.integer("version_number");
            t.string("title").limit(255);
            t.text("body");
            t.enum_text("body_format", ["markdown", "html"])
                .default("markdown");
            t.bigint("author_id").null();
            t.string("change_note").limit(500).null();
            t.timestamp("created_at");
            t.unique(&["page_id", "version_number"][..]);
            t.foreign_key("pages")
                .column("page_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("authors")
                .column("author_id")
                .on_delete(OnDelete::SetNull);
        });
        // The circular foreign key, once both tables exist.
        s.add_foreign_key("pages", "page_versions")
            .column("current_version_id")
            .on_delete(OnDelete::SetNull);
        s.create_table("posts", |t| {
            t.id();
            t.bigint("site_id");
            t.bigint("author_id").null();
            t.string("slug").limit(200);
            t.string("title").limit(255);
            t.string("excerpt").limit(500).null();
            t.text("body");
            t.enum_text("status", ["draft", "scheduled", "published", "archived"])
                .default("draft");
            t.timestamp("publish_at").null();
            t.timestamp("published_at").null();
            t.integer("comments_count").default(0);
            t.bigint("view_count").default(0);
            t.jsonb("metadata").null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique(&["site_id", "slug"][..]);
            t.index(&["site_id", "status", "published_at"][..]);
            t.foreign_key("sites")
                .column("site_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("authors")
                .column("author_id")
                .on_delete(OnDelete::SetNull);
        });
        s.create_table("comments", |t| {
            t.id();
            t.enum_text("commentable_type", ["Post", "Page"]);
            t.bigint("commentable_id");
            t.bigint("parent_id").null();
            t.string("author_name").limit(100);
            t.string("author_email").limit(255).null();
            t.text("body");
            t.enum_int("status", [0, 1, 2, 3]).default(0);
            t.string("ip_address").limit(45).null();
            t.timestamps();
            t.index(&["commentable_type", "commentable_id", "created_at", "id"][..]);
            t.foreign_key("comments")
                .column("parent_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("tags", |t| {
            t.id();
            t.bigint("site_id");
            t.string("name").limit(100);
            t.string("slug").limit(100);
            t.integer("taggings_count").default(0);
            t.timestamps();
            t.unique(&["site_id", "slug"][..]);
            t.foreign_key("sites")
                .column("site_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.bigint("tag_id");
            t.enum_text("taggable_type", ["Post", "Page", "Attachment"]);
            t.bigint("taggable_id");
            t.string("context").limit(32).default("tags");
            t.timestamp("created_at");
            t.unique(&["tag_id", "taggable_type", "taggable_id", "context"][..]);
            t.index(&["taggable_type", "taggable_id"][..]);
            t.foreign_key("tags")
                .column("tag_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("attachments", |t| {
            t.id();
            t.bigint("site_id");
            t.enum_text("attachable_type", ["Post", "Page"]).null();
            t.bigint("attachable_id").null();
            t.string("filename").limit(255);
            t.string("content_type").limit(100);
            t.bigint("byte_size");
            t.string("checksum").limit(64);
            t.binary("thumbnail").null();
            t.string("alt_text").limit(500).null();
            t.timestamps();
            t.foreign_key("sites").column("site_id").on_delete(OnDelete::Cascade);
            t.check_constraint("chk_attachments_size", "byte_size >= 0");
            t.check_constraint(
                "chk_attachments_owner",
                "(attachable_type IS NULL AND attachable_id IS NULL) OR (attachable_type IS NOT NULL AND attachable_id IS NOT NULL)",
            );
        });
        s.create_table("redirects", |t| {
            t.id();
            t.bigint("site_id");
            t.string("from_path").limit(2000);
            t.string("from_path_digest").limit(64);
            t.string("to_path").limit(2000);
            t.small_integer("status_code").default(301);
            t.bigint("hits").default(0);
            t.timestamp("last_hit_at").null();
            t.timestamps();
            t.unique(&["site_id", "from_path_digest"][..]);
            t.foreign_key("sites")
                .column("site_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint(
                "chk_redirects_status",
                "status_code IN (301, 302, 307, 308)",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_cms", CreateCms),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Site {
    pub id: Id<Site>,
    pub host: String,
    pub name: String,
    pub time_zone: String,
}

#[model]
pub struct Author {
    pub id: Id<Author>,
    pub site_id: i64,
    pub email: String,
    pub display_name: String,
}

#[model]
pub struct Page {
    pub id: Id<Page>,
    pub site_id: i64,
    pub parent_id: Option<Id<Page>>,
    pub slug: String,
    pub path: String,
    pub path_digest: String,
    pub depth: i32,
    pub position: i32,
    pub title: String,
    pub status: String,
    pub metadata: loco_orm::Json<serde_json::Value>,
    pub publish_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub author_id: Option<i64>,
    pub current_version_id: Option<i64>,
    pub template: String,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub site_id: i64,
    pub author_id: Option<i64>,
    pub slug: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub publish_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub comments_count: i32,
    pub view_count: i64,
    pub metadata: Option<loco_orm::Json<serde_json::Value>>,
    pub updated_at: Timestamp,
}

#[model]
pub struct Comment {
    pub id: Id<Comment>,
    pub commentable_type: String,
    pub commentable_id: i64,
    pub parent_id: Option<Id<Comment>>,
    pub author_name: String,
    pub status: i16,
    pub ip_address: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Tag {
    pub id: Id<Tag>,
    pub site_id: i64,
    pub name: String,
    pub slug: String,
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: i64,
    pub taggable_type: String,
    pub taggable_id: i64,
    pub context: String,
    pub created_at: Timestamp,
}

#[model]
pub struct Attachment {
    pub id: Id<Attachment>,
    pub site_id: i64,
    pub filename: String,
    pub content_type: String,
    pub byte_size: i64,
    pub checksum: String,
    pub attachable_type: Option<String>,
    pub attachable_id: Option<i64>,
    pub thumbnail: Option<Vec<u8>>,
    pub alt_text: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PageVersion {
    pub id: Id<PageVersion>,
    pub page_id: i64,
    pub version_number: i32,
    pub title: String,
    pub body: String,
    pub body_format: String,
    pub author_id: Option<i64>,
    pub change_note: Option<String>,
    pub created_at: Timestamp,
}

#[model]
pub struct Redirect {
    pub id: Id<Redirect>,
    pub site_id: i64,
    pub from_path: String,
    pub from_path_digest: String,
    pub to_path: String,
    pub status_code: i16,
    pub hits: i64,
    pub last_hit_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The ancestors walk of cms.02: a page and every page above it (a recursive CTE, not a table).
#[model(table_name = "page_lineage")]
pub struct PageLineage {
    #[primary_key]
    pub id: Id<Page>,
    pub parent_id: Option<Id<Page>>,
    pub path: String,
    pub title: String,
    pub depth: i32,
}

/// The ranked posts of cms.18 (a CTE over `ROW_NUMBER()`, not a table).
#[model(table_name = "ranked_posts")]
pub struct RankedPost {
    #[primary_key]
    pub id: Id<Post>,
    pub author_id: Option<i64>,
    pub slug: String,
    pub view_count: i64,
    pub rn: i64,
}

/// The subtree walk of cms.26/43: a page and every page below it (a recursive CTE).
#[model(table_name = "page_subtree")]
pub struct PageSubtree {
    #[primary_key]
    pub id: Id<Page>,
    pub path: String,
    pub depth: i32,
}

/// The reply walk of cms.35: a comment and every reply below it (a recursive CTE).
#[model(table_name = "comment_thread")]
pub struct CommentThread {
    #[primary_key]
    pub id: Id<Comment>,
}
