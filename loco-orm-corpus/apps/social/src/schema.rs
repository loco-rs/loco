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
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(followers: Follow, foreign_key = followee_id)]
#[has_many(notifications: Notification, foreign_key = recipient_id)]
pub struct User {
    pub id: Id<User>,
    pub username: String,
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub private: bool,
    pub verified: bool,
    pub followers_count: i32,
    pub following_count: i32,
    pub posts_count: i32,
    pub suspended_at: Option<Timestamp>,
    pub last_seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(follower: User, foreign_key = follower_id)]
#[belongs_to(followee: User, foreign_key = followee_id)]
pub struct Follow {
    pub id: Id<Follow>,
    pub follower_id: Id<User>,
    pub followee_id: Id<User>,
    pub status: String,
    pub accepted_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

#[model(primary_key = (blocker_id, blocked_id))]
pub struct Block {
    pub blocker_id: Id<User>,
    pub blocked_id: Id<User>,
    pub created_at: Timestamp,
}

#[model]
pub struct Mute {
    pub id: Id<Mute>,
    pub user_id: Id<User>,
    pub muted_user_id: Id<User>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(author: User, foreign_key = author_id)]
#[belongs_to(repost_of: Post, foreign_key = repost_of_id)]
#[belongs_to(quote_of: Post, foreign_key = quote_of_id)]
#[has_many(likes: Like, foreign_key = post_id)]
#[has_many(post_hashtags: PostHashtag, foreign_key = post_id)]
#[has_many(hashtags: Hashtag, through = post_hashtags)]
#[has_many(mentions: Mention, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<User>,
    pub body: Option<String>,
    pub reply_to_id: Option<Id<Post>>,
    pub root_id: Option<Id<Post>>,
    pub repost_of_id: Option<Id<Post>>,
    pub quote_of_id: Option<Id<Post>>,
    pub visibility: i16,
    pub likes_count: i32,
    pub replies_count: i32,
    pub reposts_count: i32,
    pub deleted_at: Option<Timestamp>,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(user: User, foreign_key = user_id)]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Like {
    pub id: Id<Like>,
    pub user_id: Id<User>,
    pub post_id: Id<Post>,
    pub created_at: Timestamp,
}

#[model]
#[has_many(post_hashtags: PostHashtag, foreign_key = hashtag_id)]
pub struct Hashtag {
    pub id: Id<Hashtag>,
    pub name: String,
    pub posts_count: i32,
    pub created_at: Timestamp,
}

#[model(primary_key = (post_id, hashtag_id))]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(hashtag: Hashtag, foreign_key = hashtag_id)]
pub struct PostHashtag {
    pub post_id: Id<Post>,
    pub hashtag_id: Id<Hashtag>,
}

#[model]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(user: User, foreign_key = user_id)]
pub struct Mention {
    pub id: Id<Mention>,
    pub post_id: Id<Post>,
    pub user_id: Id<User>,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(recipient: User, foreign_key = recipient_id)]
#[belongs_to(actor: User, foreign_key = actor_id)]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Notification {
    pub id: Id<Notification>,
    pub recipient_id: Id<User>,
    pub actor_id: Id<User>,
    pub kind: String,
    pub post_id: Option<Id<Post>>,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

#[model(primary_key = (user_id, post_id))]
#[belongs_to(user: User, foreign_key = user_id)]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(author: User, foreign_key = author_id)]
pub struct TimelineEntry {
    pub user_id: Id<User>,
    pub post_id: Id<Post>,
    pub author_id: Id<User>,
    pub created_at: Timestamp,
}
