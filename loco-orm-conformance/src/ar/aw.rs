//! Unit AW (D252): models of the association rows that need a hook which reads or writes
//! through the database.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Lesson`: `has_and_belongs_to_many :students`, `before_destroy :ensure_no_students`
/// (`raise LessonError unless students.empty?`).
#[model(table_name = "lessons", callbacks)]
#[has_and_belongs_to_many(students: AwStudent, join_table = "lessons_students", foreign_key = "lesson_id", association_foreign_key = "student_id")]
pub struct AwLesson {
    pub id: Id<AwLesson>,
    pub name: Option<String>,
}
crate::ser_model!(AwLesson);

impl Callbacks for AwLesson {
    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(AwLesson::students).exists().on(db).await? {
            return Err(Error::aborted::<AwLesson>(Op::Delete));
        }
        Ok(())
    }
}

/// `Student`: `has_and_belongs_to_many :lessons`.
#[model(table_name = "students")]
#[has_and_belongs_to_many(lessons: AwLesson, join_table = "lessons_students", foreign_key = "student_id", association_foreign_key = "lesson_id")]
pub struct AwStudent {
    pub id: Id<AwStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<i64>,
}
crate::ser_model!(AwStudent);

/// `Student` with `before_destroy { raise ActiveRecord::Rollback unless lessons.empty? }`.
#[model(table_name = "students", callbacks)]
#[has_and_belongs_to_many(lessons: AwLesson, join_table = "lessons_students", foreign_key = "student_id", association_foreign_key = "lesson_id")]
pub struct AwGuardedStudent {
    pub id: Id<AwGuardedStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<i64>,
}
crate::ser_model!(AwGuardedStudent);

impl Callbacks for AwGuardedStudent {
    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self
            .related(AwGuardedStudent::lessons)
            .exists()
            .on(db)
            .await?
        {
            return Err(Error::aborted::<AwGuardedStudent>(Op::Delete));
        }
        Ok(())
    }
}

/// `Firm`: `has_one :account, dependent: :destroy` (`has_one_associations_test`, `test_has_one_transaction`).
#[model(table_name = "companies")]
#[has_one(account: AwAccount, foreign_key = firm_id, dependent = delete)]
pub struct AwFirm {
    pub id: Id<AwFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(AwFirm);

/// `Account`: `belongs_to :firm`, `before_destroy { account.firm ... }` reads the firm.
#[model(table_name = "accounts", callbacks)]
#[belongs_to(firm: AwFirm)]
pub struct AwAccount {
    pub id: Id<AwAccount>,
    pub firm_id: Option<Id<AwFirm>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(AwAccount);

impl Callbacks for AwAccount {
    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        self.related(AwAccount::firm).take().on(db).await?;
        Ok(())
    }
}
