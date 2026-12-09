//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSocial;

impl Change for CreateSocial {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("username").limit(30);
            t.string("display_name").limit(100).null();
            t.string("bio").limit(500).null();
            t.boolean("private").default(false);
            t.boolean("verified").default(false);
            t.integer("followers_count").default(0);
            t.integer("following_count").default(0);
            t.integer("posts_count").default(0);
            t.timestamp("suspended_at").null();
            t.timestamp("last_seen_at").null();
            t.timestamps();
            t.index("username");
        });
        s.create_table("follows", |t| {
            t.id();
            t.big_integer("follower_id");
            t.big_integer("followee_id");
            t.string("status").limit(16);
            t.timestamp("accepted_at").null();
            t.timestamp("created_at");
            t.unique(&["follower_id", "followee_id"][..]);
            t.index(&["followee_id", "status", "created_at", "id"][..]);
            t.foreign_key("follower_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("followee_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.check("status", "status IN ('pending','accepted')");
            t.check("not_self", "follower_id <> followee_id");
        });
        s.create_table("blocks", |t| {
            t.big_integer("blocker_id");
            t.big_integer("blocked_id");
            t.timestamp("created_at");
            t.primary_key(&["blocker_id", "blocked_id"][..]);
            t.index("blocked_id");
            t.foreign_key("blocker_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("blocked_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.check("not_self", "blocker_id <> blocked_id");
        });
        s.create_table("mutes", |t| {
            t.id();
            t.big_integer("user_id");
            t.big_integer("muted_user_id");
            t.timestamp("expires_at").null();
            t.timestamp("created_at");
            t.unique(&["user_id", "muted_user_id"][..]);
            t.foreign_key("user_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("muted_user_id", "users", "id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("body").limit(500).null();
            t.big_integer("reply_to_id").null();
            t.big_integer("root_id").null();
            t.big_integer("repost_of_id").null();
            t.big_integer("quote_of_id").null();
            t.small_integer("visibility").default(0);
            t.integer("likes_count").default(0);
            t.integer("replies_count").default(0);
            t.integer("reposts_count").default(0);
            t.timestamp("deleted_at").null();
            t.timestamp("edited_at").null();
            t.timestamps();
            t.index(&["author_id", "created_at", "id"][..]);
            t.index("reply_to_id");
            t.index(&["created_at", "id"][..]);
            t.unique(&["author_id", "repost_of_id"][..]);
            t.foreign_key("author_id", "users", "id").on_delete(OnDelete::Cascade);
            t.foreign_key("reply_to_id", "posts", "id").on_delete(OnDelete::SetNull);
            t.foreign_key("root_id", "posts", "id").on_delete(OnDelete::SetNull);
            t.foreign_key("repost_of_id", "posts", "id").on_delete(OnDelete::Cascade);
            t.foreign_key("quote_of_id", "posts", "id").on_delete(OnDelete::SetNull);
            t.check("visibility", "visibility IN (0,1,2)");
            t.check("tombstone", "deleted_at IS NULL OR body IS NULL");
            t.check(
                "repost_shape",
                "repost_of_id IS NULL OR (body IS NULL AND reply_to_id IS NULL AND quote_of_id IS NULL)",
            );
        });
        s.create_table("likes", |t| {
            t.id();
            t.big_integer("user_id");
            t.big_integer("post_id");
            t.timestamp("created_at");
            t.unique(&["user_id", "post_id"][..]);
            t.index(&["post_id", "created_at", "id"][..]);
            t.foreign_key("user_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("post_id", "posts", "id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("hashtags", |t| {
            t.id();
            t.string("name").limit(100);
            t.integer("posts_count").default(0);
            t.timestamp("created_at");
            t.unique("name");
        });
        s.create_table("post_hashtags", |t| {
            t.big_integer("post_id");
            t.big_integer("hashtag_id");
            t.primary_key(&["post_id", "hashtag_id"][..]);
            t.index(&["hashtag_id", "post_id"][..]);
            t.foreign_key("post_id", "posts", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("hashtag_id", "hashtags", "id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("mentions", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("user_id");
            t.timestamp("created_at");
            t.unique(&["post_id", "user_id"][..]);
            t.foreign_key("post_id", "posts", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("user_id", "users", "id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("notifications", |t| {
            t.id();
            t.big_integer("recipient_id");
            t.big_integer("actor_id");
            t.string("kind").limit(16);
            t.big_integer("post_id").null();
            t.timestamp("read_at").null();
            t.timestamp("created_at");
            t.index(&["recipient_id", "read_at", "created_at", "id"][..]);
            t.foreign_key("recipient_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("actor_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("post_id", "posts", "id")
                .on_delete(OnDelete::Cascade);
            t.check(
                "kind",
                "kind IN ('follow','follow_request','like','reply','repost','mention','quote')",
            );
            t.check("not_self", "actor_id <> recipient_id");
        });
        s.create_table("timeline_entries", |t| {
            t.big_integer("user_id");
            t.big_integer("post_id");
            t.big_integer("author_id");
            t.timestamp("created_at");
            t.primary_key(&["user_id", "post_id"][..]);
            t.index(&["user_id", "created_at", "post_id"][..]);
            t.foreign_key("user_id", "users", "id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("post_id", "posts", "id")
                .on_delete(OnDelete::Cascade);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_social", CreateSocial),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub username: String,
    pub display_name: Option<String>,
    pub followers_count: i32,
    pub following_count: i32,
    pub posts_count: i32,
}
