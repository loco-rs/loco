//! Migrations and models, written from the guide alone (newcomer trial XJ).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub const V1: i64 = 20260101000001;
const V2: i64 = 20260102000001;

pub struct CreateTracker;

impl Change for CreateTracker {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("name").limit(64);
            t.string("email").limit(128);
            t.timestamps();
            t.unique("email");
        });
        s.create_table("projects", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(64);
            t.integer("issues_count").default(0);
            t.timestamps();
            t.unique("code");
        });
        s.create_table("issues", |t| {
            t.id();
            t.references("project_id", "projects");
            t.references("assignee_id", "users").null();
            t.string("title").limit(120);
            t.text("body").null();
            t.enum_text("state", ["open", "in_progress", "resolved", "closed"])
                .default("open");
            t.integer("priority").default(2);
            t.integer("comments_count").default(0);
            t.timestamp("deleted_at").null();
            t.timestamps();
        });
        s.create_table("comments", |t| {
            t.id();
            t.references("issue_id", "issues");
            t.references("author_id", "users");
            t.text("body");
            t.timestamps();
        });
        s.create_table("labels", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("color").limit(6);
            t.unique("name");
        });
        s.create_join_table("issues", "labels", |t| {
            t.index(["label_id", "issue_id"]).unique();
        });
    }
}

/// The later change: a rename, a wider column, a new column, a new default.
pub struct ReshapeIssues;

impl Change for ReshapeIssues {
    fn change(&self, s: &mut Schema) {
        s.rename_column("issues", "body", "description");
        s.change_table("issues", |t| {
            t.change("title", |c| {
                c.string().limit(200);
            })
            .from(|c| {
                c.string().limit(120);
            });
            t.change_default("priority", 2, 3);
            t.timestamp("closed_at").null();
        });
    }
}

pub async fn migrate(db: &Db, upto: Option<i64>) {
    let all = Migrations::new()
        .add(V1, "create_tracker", CreateTracker)
        .add(V2, "reshape_issues", ReshapeIssues);
    let m = Migrator::new(db, all);
    match upto {
        Some(v) => m.up_to(v).await.expect("migrate"),
        None => m.up().await.expect("migrate"),
    };
}

#[db_enum(text)]
pub enum IssueState {
    Open,
    InProgress,
    Resolved,
    Closed,
}

#[model]
#[has_many(assigned: Issue, foreign_key = assignee_id)]
#[has_many(comments: Comment, foreign_key = author_id)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    pub email: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(issues: Issue, counter_cache)]
pub struct Project {
    pub id: Id<Project>,
    pub code: String,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(project: Project, counter_cache = issues_count)]
#[belongs_to(assignee: User, optional)]
#[has_many(comments: Comment, counter_cache)]
#[has_and_belongs_to_many(labels: Label, join_table = "issues_labels")]
pub struct Issue {
    pub id: Id<Issue>,
    #[validate(length(minimum = 1, maximum = 200))]
    pub title: String,
    pub description: Option<String>,
    pub state: IssueState,
    #[column(default)]
    pub priority: i32,
    pub closed_at: Option<Timestamp>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(issue: Issue, counter_cache = comments_count)]
#[belongs_to(author: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_and_belongs_to_many(issues: Issue, join_table = "issues_labels")]
pub struct Label {
    pub id: Id<Label>,
    pub name: String,
    pub color: String,
}
