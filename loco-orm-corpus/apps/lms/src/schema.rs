//! Migrations (Loco owns the schema) and the models for the LMS corpus app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLms;

impl Change for CreateLms {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("name").limit(64);
            t.string("email").limit(128);
            t.unique("email");
        });
        s.create_table("courses", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("title").limit(128);
            t.string("level").limit(12);
            t.big_integer("prerequisite_id").null();
            t.unique("slug");
            t.foreign_key("prerequisite_id", "courses", "id");
            t.check("chk_courses_level", "level IN ('beginner','advanced')");
        });
        s.create_table("modules", |t| {
            t.id();
            t.big_integer("course_id");
            t.integer("position");
            t.string("title").limit(128);
            t.integer("max_points");
            t.unique(&["course_id", "position"][..])
                .name("ux_modules_pos");
            t.foreign_key("course_id", "courses", "id");
        });
        s.create_table("enrollments", |t| {
            t.id();
            t.big_integer("user_id");
            t.big_integer("course_id");
            t.string("status").limit(12);
            t.timestamp("enrolled_at");
            t.timestamp("completed_at").null();
            t.unique(&["user_id", "course_id"][..])
                .name("ux_enrollments");
            t.foreign_key("user_id", "users", "id");
            t.foreign_key("course_id", "courses", "id");
            t.check(
                "chk_enrollments_status",
                "status IN ('active','completed','dropped')",
            );
        });
        s.create_table("module_progress", |t| {
            t.big_integer("enrollment_id");
            t.big_integer("module_id");
            t.integer("points");
            t.integer("attempts");
            t.timestamp("touched_at");
            t.primary_key(["enrollment_id", "module_id"]);
            t.foreign_key("enrollment_id", "enrollments", "id");
            t.foreign_key("module_id", "modules", "id");
        });
        s.create_table("quiz_attempts", |t| {
            t.id();
            t.big_integer("enrollment_id");
            t.big_integer("module_id");
            t.jsonb("answers");
            t.integer("score");
            t.timestamp("submitted_at");
            t.foreign_key("enrollment_id", "enrollments", "id");
            t.foreign_key("module_id", "modules", "id");
        });
        s.create_table("certificates", |t| {
            t.id();
            t.big_integer("enrollment_id");
            t.string("code").limit(32);
            t.timestamp("issued_at");
            t.unique("enrollment_id");
            t.unique("code");
            t.foreign_key("enrollment_id", "enrollments", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_lms", CreateLms),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    pub email: String,
}

#[model]
pub struct Course {
    pub id: Id<Course>,
    pub slug: String,
    pub title: String,
    pub level: String,
    pub prerequisite_id: Option<Id<Course>>,
}

#[model]
pub struct Module {
    pub id: Id<Module>,
    pub course_id: Id<Course>,
    pub position: i32,
    pub title: String,
    pub max_points: i32,
}

#[model]
pub struct Enrollment {
    pub id: Id<Enrollment>,
    pub user_id: Id<User>,
    pub course_id: Id<Course>,
    pub status: String,
    pub enrolled_at: Timestamp,
    pub completed_at: Option<Timestamp>,
}

#[model(table_name = "module_progress", primary_key = (enrollment_id, module_id))]
pub struct Progress {
    pub enrollment_id: Id<Enrollment>,
    pub module_id: Id<Module>,
    pub points: i32,
    pub attempts: i32,
    pub touched_at: Timestamp,
}

#[model(table_name = "quiz_attempts")]
pub struct Attempt {
    pub id: Id<Attempt>,
    pub enrollment_id: Id<Enrollment>,
    pub module_id: Id<Module>,
    pub answers: Json<serde_json::Value>,
    pub score: i32,
    pub submitted_at: Timestamp,
}

#[model]
pub struct Certificate {
    pub id: Id<Certificate>,
    pub enrollment_id: Id<Enrollment>,
    pub code: String,
    pub issued_at: Timestamp,
}

/// CTE model for the prerequisite walks (L09-L11).
#[model(table_name = "lineage")]
pub struct Lineage {
    #[primary_key]
    pub id: Id<Course>,
    pub prerequisite_id: Option<Id<Course>>,
}
