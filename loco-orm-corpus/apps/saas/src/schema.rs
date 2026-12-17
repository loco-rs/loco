//! Migrations (CONVENTIONS section 7) and models for the saas app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSaas;

impl Change for CreateSaas {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(255);
            t.string("subdomain").limit(63);
            t.enum_text("plan", ["free", "team", "business", "enterprise"])
                .default("free");
            t.enum_int("status", [0, 1, 2]).default(0);
            t.integer("seats_limit").null();
            t.timestamp("trial_ends_at").null();
            t.string("billing_email").limit(255).null();
            t.jsonb("settings").default("{}");
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.unique("subdomain");
            t.check_constraint("subdomain_lower", "subdomain = lower(subdomain)");
        });
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(255);
            t.string("name").limit(255);
            t.string("password_digest").limit(60).null();
            t.string("locale").limit(10).null();
            t.string("time_zone").limit(64).default("Etc/UTC");
            t.timestamp("last_sign_in_at").null();
            t.integer("sign_in_count").default(0);
            t.timestamps();
            t.unique("email")
                .expression("lower(email)")
                .name("index_users_on_lower_email");
        });
        s.create_table("memberships", |t| {
            t.id();
            t.bigint("account_id");
            t.bigint("user_id");
            t.enum_text("role", ["owner", "admin", "member", "guest"])
                .default("member");
            t.bigint("invited_by_id").null();
            t.timestamp("accepted_at").null();
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("user_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("invited_by_id")
                .on_delete(OnDelete::SetNull);
            t.index("user_id");
            t.unique(["account_id", "user_id"])
                .where_("deleted_at IS NULL")
                .name("index_memberships_on_account_id_and_user_id");
        });
        s.create_table("projects", |t| {
            t.id();
            t.bigint("account_id");
            t.string("key").limit(10);
            t.string("name").limit(255);
            t.text("description").null();
            t.bigint("lead_id").null();
            t.integer("position").default(0);
            t.integer("issues_count").default(0);
            t.integer("next_issue_number").default(1);
            t.timestamp("archived_at").null();
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("lead_id")
                .on_delete(OnDelete::SetNull);
            t.index(["account_id", "position"]);
            t.unique(["account_id", "key"])
                .where_("deleted_at IS NULL")
                .name("index_projects_on_account_id_and_key");
            t.check_constraint("key_upper", "key = upper(key)");
        });
        s.create_table("issues", |t| {
            t.id();
            t.bigint("account_id");
            t.bigint("project_id");
            t.integer("number");
            t.string("title").limit(500);
            t.text("body").null();
            t.enum_text(
                "status",
                ["open", "in_progress", "blocked", "done", "wontfix"],
            )
            .default("open");
            t.small_integer("priority").default(2);
            t.bigint("assignee_id").null();
            t.bigint("reporter_id");
            t.date("due_on").null();
            t.decimal("estimate_points", 5, 1).null();
            t.timestamp("closed_at").null();
            t.integer("lock_version").default(0);
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("projects")
                .column("project_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("assignee_id")
                .on_delete(OnDelete::SetNull);
            t.foreign_key("users")
                .column("reporter_id")
                .on_delete(OnDelete::Restrict);
            t.index(["account_id", "status"]);
            t.index(["project_id", "created_at"]);
            t.index("assignee_id");
            t.unique(["project_id", "number"]);
            t.check_constraint("priority_range", "priority BETWEEN 0 AND 4");
            t.check_constraint("estimate_nonneg", "estimate_points >= 0");
        });
        s.create_table("labels", |t| {
            t.id();
            t.bigint("account_id");
            t.string("name").limit(50);
            t.string("color").limit(7).default("#cccccc");
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.unique("account_id")
                .expression("account_id, lower(name)")
                .name("index_labels_on_account_id_and_lower_name");
        });
        s.create_table("issue_labels", |t| {
            t.bigint("issue_id");
            t.bigint("label_id");
            t.timestamp("created_at");
            t.primary_key(["issue_id", "label_id"]);
            t.foreign_key("issues")
                .column("issue_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("labels")
                .column("label_id")
                .on_delete(OnDelete::Cascade);
            t.index("label_id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.bigint("account_id");
            t.bigint("issue_id");
            t.bigint("author_id").null();
            t.text("body");
            t.timestamp("edited_at").null();
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("issues")
                .column("issue_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("author_id")
                .on_delete(OnDelete::SetNull);
            t.index(["issue_id", "created_at"]);
        });
        s.create_table("api_keys", |t| {
            t.id();
            t.bigint("account_id");
            t.string("name").limit(100);
            t.string("token_digest").limit(64);
            t.string("prefix").limit(8);
            t.string("scopes").limit(255).default("read");
            t.bigint("created_by_id").null();
            t.timestamp("last_used_at").null();
            t.timestamp("expires_at").null();
            t.timestamp("revoked_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("created_by_id")
                .on_delete(OnDelete::SetNull);
            t.index("account_id");
            t.unique("token_digest");
        });
        s.create_table("audit_events", |t| {
            t.id();
            t.bigint("account_id").null();
            t.enum_text("actor_type", ["User", "ApiKey", "System"]);
            t.bigint("actor_id").null();
            t.string("action").limit(100);
            t.string("auditable_type").limit(50).null();
            t.bigint("auditable_id").null();
            t.jsonb("audited_changes").null();
            t.string("ip_address").limit(45).null();
            t.char("request_id", 36).null();
            t.timestamp("created_at");
            t.index(["account_id", "created_at", "id"]);
            t.index(["auditable_type", "auditable_id"]);
        });
        s.create_table("invitations", |t| {
            t.id();
            t.bigint("account_id");
            t.string("email").limit(255);
            t.enum_text("role", ["admin", "member", "guest"]);
            t.string("token").limit(32);
            t.bigint("invited_by_id");
            t.timestamp("expires_at");
            t.timestamp("accepted_at").null();
            t.timestamps();
            t.foreign_key("accounts")
                .column("account_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("invited_by_id")
                .on_delete(OnDelete::Cascade);
            t.index(["account_id", "email"]);
            t.unique("token");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_saas", CreateSaas),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum Plan {
    Free,
    Team,
    Business,
    Enterprise,
}

#[db_enum(int)]
pub enum AccountStatus {
    Active = 0,
    Suspended = 1,
    Cancelled = 2,
}

#[db_enum(text)]
pub enum Role {
    Owner,
    Admin,
    Member,
    Guest,
}

#[db_enum(text)]
pub enum IssueStatus {
    Open,
    InProgress,
    Blocked,
    Done,
    Wontfix,
}

#[model]
#[has_many(projects: Project)]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub subdomain: String,
    pub plan: Plan,
    pub status: AccountStatus,
    pub seats_limit: Option<i32>,
    pub trial_ends_at: Option<Timestamp>,
    pub billing_email: Option<String>,
    pub settings: Json<serde_json::Value>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub password_digest: Option<String>,
    pub locale: Option<String>,
    pub time_zone: String,
    pub last_sign_in_at: Option<Timestamp>,
    pub sign_in_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(account: Account)]
#[belongs_to(user: User)]
pub struct Membership {
    pub id: Id<Membership>,
    pub account_id: Id<Account>,
    pub user_id: Id<User>,
    pub role: Role,
    pub invited_by_id: Option<Id<User>>,
    pub accepted_at: Option<Timestamp>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(lead: User)]
#[has_many(issues: Issue)]
pub struct Project {
    pub id: Id<Project>,
    pub account_id: Id<Account>,
    #[column(name = "key")]
    pub pkey: String,
    pub name: String,
    pub description: Option<String>,
    pub lead_id: Option<Id<User>>,
    pub position: i32,
    pub issues_count: i32,
    pub next_issue_number: i32,
    pub archived_at: Option<Timestamp>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(project: Project)]
#[belongs_to(reporter: User)]
#[belongs_to(assignee: User)]
#[has_many(issue_labels: IssueLabel)]
#[has_many(labels: Label, through = issue_labels)]
#[has_many(comments: Comment)]
pub struct Issue {
    pub id: Id<Issue>,
    pub account_id: Id<Account>,
    pub project_id: Id<Project>,
    pub number: i32,
    pub title: String,
    pub body: Option<String>,
    pub status: IssueStatus,
    pub priority: i16,
    pub assignee_id: Option<Id<User>>,
    pub reporter_id: Id<User>,
    pub due_on: Option<Date>,
    pub estimate_points: Option<Decimal>,
    pub closed_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Label {
    pub id: Id<Label>,
    pub account_id: Id<Account>,
    pub name: String,
    pub color: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "issue_labels", primary_key = (issue_id, label_id))]
#[belongs_to(issue: Issue)]
#[belongs_to(label: Label)]
pub struct IssueLabel {
    pub issue_id: Id<Issue>,
    pub label_id: Id<Label>,
    #[timestamp(created)]
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(author: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub account_id: Id<Account>,
    pub issue_id: Id<Issue>,
    pub author_id: Option<Id<User>>,
    pub body: String,
    pub edited_at: Option<Timestamp>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ApiKey {
    pub id: Id<ApiKey>,
    pub account_id: Id<Account>,
    pub name: String,
    pub token_digest: String,
    pub prefix: String,
    pub scopes: String,
    pub created_by_id: Option<Id<User>>,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "audit_events")]
pub struct AuditEvent {
    pub id: Id<AuditEvent>,
    pub account_id: Option<i64>,
    pub actor_type: String,
    pub actor_id: Option<i64>,
    pub action: String,
    pub auditable_type: Option<String>,
    pub auditable_id: Option<i64>,
    pub audited_changes: Option<Json<serde_json::Value>>,
    pub ip_address: Option<String>,
    pub request_id: Option<String>,
    pub created_at: Timestamp,
}

#[model]
pub struct Invitation {
    pub id: Id<Invitation>,
    pub account_id: Id<Account>,
    pub email: String,
    pub role: String,
    pub token: String,
    pub invited_by_id: Id<User>,
    pub expires_at: Timestamp,
    pub accepted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
