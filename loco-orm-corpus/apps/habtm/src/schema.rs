//! Habtm (XF, D1869): schools, departments, courses, students (habtm), tags (polymorphic through).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateHabtm;

impl Change for CreateHabtm {
    fn change(&self, s: &mut Schema) {
        s.create_table("schools", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("departments", |t| {
            t.id();
            t.big_integer("school_id");
            t.string("name").limit(20);
            t.foreign_key("school_id", "schools", "id");
        });
        s.create_table("courses", |t| {
            t.id();
            t.big_integer("department_id");
            t.string("title").limit(20);
            t.boolean("active");
            t.foreign_key("department_id", "departments", "id");
        });
        s.create_table("students", |t| {
            t.id();
            t.string("name").limit(20);
        });
        // The Rails habtm join table: no primary key, no id column.
        s.create_table("courses_students", |t| {
            t.big_integer("course_id");
            t.big_integer("student_id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.big_integer("tag_id");
            t.morph("taggable");
            t.foreign_key("tag_id", "tags", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000009, "create_habtm", CreateHabtm),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(departments: Department)]
#[has_many(courses: Course, through = departments, source = courses)]
#[has_many(active_courses: Course, through = departments, source = courses, scope = Course::only_active)]
#[has_many(students: Student, through = courses, source = students)]
pub struct School {
    pub id: Id<School>,
    pub name: String,
}

#[model]
#[belongs_to(school: School)]
#[has_many(courses: Course)]
#[has_many(students: Student, through = courses, source = students)]
pub struct Department {
    pub id: Id<Department>,
    pub school_id: Id<School>,
    pub name: String,
}

#[model]
#[belongs_to(department: Department)]
#[has_and_belongs_to_many(students: Student)]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings)]
pub struct Course {
    pub id: Id<Course>,
    pub department_id: Id<Department>,
    pub title: String,
    pub active: bool,
}

impl Course {
    pub fn only_active(q: Query<Self>) -> Query<Self> {
        q.filter(Course::active.eq(true))
    }
}

#[model]
#[has_and_belongs_to_many(courses: Course)]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings)]
pub struct Student {
    pub id: Id<Student>,
    pub name: String,
}

#[model]
#[has_many(taggings: Tagging)]
#[has_many(courses: Course, through = taggings, source = taggable, source_type = Course)]
#[has_many(students: Student, through = taggings, source = taggable, source_type = Student)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Course, Student)]
    pub taggable: Taggable,
}

/// The habtm join table read as plain rows (the table has no key; the pair serves as one for reading).
#[model(table_name = "courses_students", primary_key = (course_id, student_id))]
pub struct Link {
    pub course_id: i64,
    pub student_id: i64,
}
