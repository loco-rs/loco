//! Unit SD (D208): the models over Rails' second test database (`arunit2`, appended to the
//! oracle schema by `oracle/bin/dump.rb`): `College` (`college.rb`) with the
//! `has_many :students, -> { where(active: true) }, dependent: :destroy` of its
//! `with_options dependent: :destroy`. The `students` table is the main database's.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `College`: `has_many :students, -> { where(active: true) }, dependent: :destroy`
/// (`dependent: :destroy` is `delete` here: through the target's own delete).
#[model(table_name = "colleges")]
#[has_many(students: SdStudent, foreign_key = college_id, dependent = delete, scope = |q| q.filter(SdStudent::active.eq(true)))]
pub struct SdCollege {
    pub id: Id<SdCollege>,
    pub name: String,
}
crate::ser_model!(SdCollege);

/// `Student` (`student.rb`) as the `students` table: `belongs_to :college`.
#[model(table_name = "students")]
#[belongs_to(college: SdCollege, foreign_key = college_id)]
pub struct SdStudent {
    pub id: Id<SdStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<Id<SdCollege>>,
}
crate::ser_model!(SdStudent);
