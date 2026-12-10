//! Migrations and models. Every destroy callback appends its name to `LOG`; the steps print the log.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: impl Into<String>) {
    LOG.lock().unwrap().push(event.into());
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(30);
        });
        for table in ["profiles", "badges", "rings", "tasks"] {
            s.create_table(table, |t| {
                t.id();
                t.big_integer("owner_id").null();
                t.string("name").limit(30);
                t.index("owner_id");
            });
        }
        s.create_table("steps", |t| {
            t.id();
            t.big_integer("task_id").null();
            t.string("name").limit(30);
            t.index("task_id");
        });
        s.create_table("groups", |t| {
            t.id();
            t.string("name").limit(30);
        });
        s.create_table("memberships", |t| {
            t.id();
            t.big_integer("owner_id").null();
            t.big_integer("group_id").null();
        });
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(30);
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id").null();
            t.string("body").limit(30);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_tables", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table = "owners", callbacks)]
#[has_one(profile: Profile, foreign_key = owner_id, dependent = delete)]
#[has_one(badge: Badge, foreign_key = owner_id, dependent = delete_all)]
#[has_one(ring: Ring, foreign_key = owner_id, dependent = nullify)]
#[has_many(tasks: Task, foreign_key = owner_id, dependent = delete)]
#[has_many(memberships: Membership, foreign_key = owner_id, dependent = delete)]
#[has_many(groups: Group, through = memberships)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table = "profiles", callbacks)]
pub struct Profile {
    pub id: Id<Profile>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

#[model(table = "badges", callbacks)]
pub struct Badge {
    pub id: Id<Badge>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

#[model(table = "rings")]
pub struct Ring {
    pub id: Id<Ring>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

#[model(table = "tasks", callbacks)]
#[has_many(steps: Step, foreign_key = task_id, dependent = delete)]
pub struct Task {
    pub id: Id<Task>,
    pub owner_id: Option<Id<Owner>>,
    pub name: String,
}

#[model(table = "steps", callbacks)]
pub struct Step {
    pub id: Id<Step>,
    pub task_id: Option<Id<Task>>,
    pub name: String,
}

#[model(table = "groups")]
pub struct Group {
    pub id: Id<Group>,
    pub name: String,
}

#[model(table = "memberships", callbacks)]
#[belongs_to(group: Group, foreign_key = group_id)]
pub struct Membership {
    pub id: Id<Membership>,
    pub owner_id: Option<Id<Owner>>,
    pub group_id: Option<Id<Group>>,
}

#[model(table = "posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table = "comments", callbacks)]
#[belongs_to(post: Post, foreign_key = post_id, dependent = delete)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    pub body: String,
}

macro_rules! logged {
    ($ty:ident, $label:literal, $name:ident) => {
        impl Callbacks for $ty {
            fn callbacks(chain: &mut Chain<Self>) {
                chain
                    .before_destroy_by(|row, by| {
                        log(format!(
                            concat!($label, ":before_destroy {}{}"),
                            row.$name,
                            if by { " (by association)" } else { "" }
                        ));
                        Ok(())
                    })
                    .after_destroy(|row| {
                        log(format!(concat!($label, ":after_destroy {}"), row.$name));
                        Ok(())
                    });
            }
        }
    };
}

logged!(Profile, "Profile", name);
logged!(Badge, "Badge", name);
logged!(Step, "Step", name);
logged!(Post, "Post", title);
logged!(Comment, "Comment", body);

impl Callbacks for Membership {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|row, by| {
            log(format!(
                "Membership:before_destroy {}{}",
                row.group_id.map_or(0, |g| *g.get()),
                if by { " (by association)" } else { "" }
            ));
            Ok(())
        });
    }
}

impl Callbacks for Task {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy_by(|row, by| {
                log(format!(
                    "Task:before_destroy {}{}",
                    row.name,
                    if by { " (by association)" } else { "" }
                ));
                // `throw :abort` for the task named "halt"
                if row.name == "halt" {
                    return Err(Error::aborted::<Self>(Op::Delete));
                }
                Ok(())
            })
            .after_destroy(|row| {
                log(format!("Task:after_destroy {}", row.name));
                Ok(())
            });
    }
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        // `before_destroy :first` written above `has_many :tasks` runs first; `:last` written below it, after the tasks
        chain
            .before_destroy(|row| {
                log(format!("Owner:before_destroy_first {}", row.name));
                Ok(())
            })
            // `has_one` / `has_many` `dependent:` written between the two `before_destroy` lines
            .dependents_here()
            .before_destroy(|row| {
                log(format!("Owner:before_destroy_last {}", row.name));
                Ok(())
            })
            .after_destroy(|row| {
                log(format!("Owner:after_destroy {}", row.name));
                Ok(())
            });
    }
}
