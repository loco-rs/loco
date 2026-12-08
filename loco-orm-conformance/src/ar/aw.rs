//! Unit AW (D252): models of the association rows that need a hook which reads or writes
//! through the database.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Lesson`: `has_and_belongs_to_many :students`, `before_destroy :ensure_no_students`
/// (`raise LessonError unless students.empty?`).
#[model(table = "lessons", callbacks)]
#[has_and_belongs_to_many(students: AwStudent, join_table = "lessons_students", foreign_key = "lesson_id", association_foreign_key = "student_id")]
pub struct AwLesson {
    pub id: Id<AwLesson>,
    pub name: Option<String>,
}
crate::ser_model!(AwLesson);

impl Callbacks for AwLesson {
    async fn before_delete_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(AwLesson::students).exists(db).await? {
            return Err(Error::aborted::<AwLesson>(Op::Delete));
        }
        Ok(())
    }
}

/// `Student`: `has_and_belongs_to_many :lessons`.
#[model(table = "students")]
#[has_and_belongs_to_many(lessons: AwLesson, join_table = "lessons_students", foreign_key = "student_id", association_foreign_key = "lesson_id")]
pub struct AwStudent {
    pub id: Id<AwStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<i64>,
}
crate::ser_model!(AwStudent);

/// `Student` with `before_destroy { raise ActiveRecord::Rollback unless lessons.empty? }`.
#[model(table = "students", callbacks)]
#[has_and_belongs_to_many(lessons: AwLesson, join_table = "lessons_students", foreign_key = "student_id", association_foreign_key = "lesson_id")]
pub struct AwGuardedStudent {
    pub id: Id<AwGuardedStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<i64>,
}
crate::ser_model!(AwGuardedStudent);

impl Callbacks for AwGuardedStudent {
    async fn before_delete_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(AwGuardedStudent::lessons).exists(db).await? {
            return Err(Error::aborted::<AwGuardedStudent>(Op::Delete));
        }
        Ok(())
    }
}
