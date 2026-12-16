//! School (LMS) migrations (Loco owns the schema, CONVENTIONS section 7) and the models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSchool;

impl Change for CreateSchool {
    fn change(&self, s: &mut Schema) {
        s.create_table("students", |t| {
            t.id();
            t.string("email").limit(100);
            t.string("name").limit(100);
            t.string("standing").limit(12).default("good");
            t.timestamps();
            t.unique("email");
            t.check_constraint("chk_students_standing", "standing IN ('good','probation')");
        });
        s.create_table("courses", |t| {
            t.id();
            t.string("code").limit(16);
            t.string("title").limit(100);
            t.integer("credits");
            t.integer("capacity");
            t.timestamps();
            t.unique("code");
            t.check_constraint("chk_courses_credits", "credits > 0");
            t.check_constraint("chk_courses_capacity", "capacity >= 0");
        });
        s.create_table("prerequisites", |t| {
            t.id();
            t.bigint("course_id");
            t.bigint("required_id");
            t.decimal("min_grade", 3, 2);
            t.unique(&["course_id", "required_id"][..])
                .name("ux_prerequisites");
            t.foreign_key("courses")
                .column("course_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("courses").column("required_id");
            t.check_constraint("chk_prereq_self", "course_id <> required_id");
        });
        s.create_table("enrollments", |t| {
            t.id();
            t.bigint("student_id");
            t.bigint("course_id");
            t.string("term").limit(8);
            t.string("status").limit(12);
            t.decimal("grade", 3, 2).null();
            t.timestamps();
            t.unique(&["student_id", "course_id", "term"][..])
                .name("ux_enrollments");
            t.foreign_key("students")
                .column("student_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("courses").column("course_id");
            t.check_constraint(
                "chk_enroll_status",
                "status IN ('enrolled','waitlisted','dropped','completed')",
            );
            t.check_constraint(
                "chk_enroll_grade",
                "grade IS NULL OR (grade >= 0 AND grade <= 4)",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000003, "create_school", CreateSchool),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Student {
    pub id: Id<Student>,
    pub email: String,
    pub name: String,
    pub standing: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Course {
    pub id: Id<Course>,
    pub code: String,
    pub title: String,
    pub credits: i32,
    pub capacity: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Prerequisite {
    pub id: Id<Prerequisite>,
    pub course_id: i64,
    pub required_id: i64,
    #[column(decimal(3, 2))]
    pub min_grade: Decimal,
}

#[model]
pub struct Enrollment {
    pub id: Id<Enrollment>,
    pub student_id: i64,
    pub course_id: i64,
    pub term: String,
    pub status: String,
    #[column(decimal(3, 2))]
    pub grade: Option<Decimal>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
