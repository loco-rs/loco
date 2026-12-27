//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models, SPEC section 2.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateMessaging;

impl Change for CreateMessaging {
    fn change(&self, s: &mut Schema) {
        s.create_table("workspaces", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("name").limit(100);
            t.datetime("created_at");
            t.unique("slug");
        });
        s.create_table("users", |t| {
            t.uuid_id();
            t.bigint("workspace_id");
            t.string("handle").limit(32);
            t.string("display_name").limit(100);
            t.string("email").limit(254).null();
            t.boolean("is_bot").default(false);
            t.datetime("deactivated_at").null();
            t.datetime("created_at");
            t.datetime("updated_at");
            t.unique(&["workspace_id", "handle"][..]);
            t.foreign_key("workspaces").column("workspace_id");
        });
        s.create_table("devices", |t| {
            t.id();
            t.uuid("user_id");
            t.string("token").limit(200);
            t.string("platform").limit(8);
            t.datetime("last_seen_at");
            t.datetime("created_at");
            t.datetime("updated_at");
            t.unique("token");
            t.foreign_key("users")
                .column("user_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint(
                "chk_devices_platform",
                "platform IN ('ios','android','web')",
            );
        });
        s.create_table("conversations", |t| {
            t.uuid_id();
            t.bigint("workspace_id");
            t.string("kind").limit(8);
            t.string("title").limit(100).null();
            t.string("dm_key").limit(73).null();
            t.bigint("last_message_seq").default(0);
            t.datetime("last_message_at").null();
            t.integer("message_count").default(0);
            t.boolean("archived").default(false);
            t.datetime("created_at");
            t.datetime("updated_at");
            t.unique("dm_key");
            t.foreign_key("workspaces").column("workspace_id");
            t.check_constraint("chk_conversations_kind", "kind IN ('dm','group','channel')");
        });
        s.create_table("memberships", |t| {
            t.uuid("conversation_id");
            t.uuid("user_id");
            t.string("role").limit(8).default("member");
            t.bigint("last_read_seq").default(0);
            t.boolean("muted").default(false);
            t.datetime("joined_at");
            t.primary_key(&["conversation_id", "user_id"][..]);
            t.index("user_id").name("ix_memberships_user");
            t.foreign_key("conversations")
                .column("conversation_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users").column("user_id");
            t.check_constraint("chk_memberships_role", "role IN ('owner','member')");
        });
        s.create_table("messages", |t| {
            t.uuid_id();
            t.uuid("conversation_id");
            t.bigint("seq");
            t.uuid("sender_id");
            t.uuid("parent_id").null();
            t.text("body").null();
            t.string("client_msg_id").limit(64).null();
            t.integer("reply_count").default(0);
            t.datetime("edited_at").null();
            t.datetime("deleted_at").null();
            t.datetime("created_at");
            t.unique(&["conversation_id", "seq"][..]);
            t.unique(&["sender_id", "client_msg_id"][..]);
            t.index(&["conversation_id", "created_at", "seq"][..])
                .name("ix_messages_conv_created");
            t.index("parent_id").name("ix_messages_parent");
            t.foreign_key("conversations").column("conversation_id");
            t.foreign_key("users").column("sender_id");
            t.foreign_key("messages")
                .column("parent_id")
                .on_delete(OnDelete::SetNull);
        });
        s.create_table("reactions", |t| {
            t.id();
            t.uuid("message_id");
            t.uuid("user_id");
            t.string("emoji").limit(32);
            t.datetime("created_at");
            t.unique(&["message_id", "user_id", "emoji"][..]);
            t.foreign_key("messages")
                .column("message_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users").column("user_id");
        });
        s.create_table("mentions", |t| {
            t.uuid("message_id");
            t.uuid("user_id");
            t.primary_key(&["message_id", "user_id"][..]);
            t.foreign_key("messages")
                .column("message_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users").column("user_id");
        });
        s.create_table("attachments", |t| {
            t.uuid_id();
            t.uuid("message_id");
            t.string("filename").limit(255);
            t.string("content_type").limit(100);
            t.bigint("byte_size");
            t.char("sha256", 64);
            t.jsonb("metadata").null();
            t.binary("thumbnail").null();
            t.datetime("created_at");
            t.unique(&["message_id", "sha256"][..]);
            t.foreign_key("messages")
                .column("message_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint("chk_attachments_size", "byte_size >= 0");
        });
        s.create_table("message_edits", |t| {
            t.id();
            t.uuid("message_id");
            t.integer("edit_no");
            t.text("previous_body");
            t.datetime("edited_at");
            t.unique(&["message_id", "edit_no"][..]);
            t.foreign_key("messages")
                .column("message_id")
                .on_delete(OnDelete::Cascade);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_messaging", CreateMessaging),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Workspace {
    pub id: Id<Workspace>,
    pub slug: String,
    pub name: String,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
}

#[model]
pub struct User {
    #[primary_key]
    pub id: Uuid,
    pub workspace_id: i64,
    pub handle: String,
    pub display_name: String,
    pub email: Option<String>,
    pub is_bot: bool,
    pub deactivated_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}

#[model]
pub struct Device {
    pub id: Id<Device>,
    pub user_id: Uuid,
    pub token: String,
    pub platform: String,
    pub last_seen_at: NaiveDateTime,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}

#[model]
pub struct Conversation {
    #[primary_key]
    pub id: Uuid,
    pub workspace_id: i64,
    pub kind: String,
    pub title: Option<String>,
    pub dm_key: Option<String>,
    pub last_message_seq: i64,
    pub last_message_at: Option<NaiveDateTime>,
    pub message_count: i32,
    pub archived: bool,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}

#[model(primary_key = (conversation_id, user_id))]
pub struct Membership {
    pub conversation_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub last_read_seq: i64,
    pub muted: bool,
    pub joined_at: NaiveDateTime,
}

#[model]
pub struct Message {
    #[primary_key]
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub seq: i64,
    pub sender_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub body: Option<String>,
    pub client_msg_id: Option<String>,
    pub reply_count: i32,
    pub edited_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
}

#[model]
pub struct Reaction {
    pub id: Id<Reaction>,
    pub message_id: Uuid,
    pub user_id: Uuid,
    pub emoji: String,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
}

#[model(primary_key = (message_id, user_id))]
pub struct Mention {
    pub message_id: Uuid,
    pub user_id: Uuid,
}

#[model]
pub struct Attachment {
    #[primary_key]
    pub id: Uuid,
    pub message_id: Uuid,
    pub filename: String,
    pub content_type: String,
    pub byte_size: i64,
    pub sha256: String,
    pub metadata: Option<Json<serde_json::Value>>,
    pub thumbnail: Option<Vec<u8>>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
}

#[model(table_name = "message_edits")]
pub struct MessageEdit {
    pub id: Id<MessageEdit>,
    pub message_id: Uuid,
    pub edit_no: i32,
    pub previous_body: String,
    pub edited_at: NaiveDateTime,
}
