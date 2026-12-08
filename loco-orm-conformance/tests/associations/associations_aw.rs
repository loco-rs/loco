//! Rows of unit AW (D252): hooks that read the database before a delete
//! (`Callbacks::before_delete_in`).
#![allow(non_snake_case)]
use loco_orm_conformance::ar::aw::{AwGuardedStudent, AwLesson, AwStudent};
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[];

/// `sicp.students << ben; sicp.save!`.
async fn lesson_with_student(tx: &Transaction<'_>) -> (AwLesson, AwStudent) {
    let sicp = AwLesson::new().name("SICP").create(tx).await.unwrap();
    let ben = AwStudent::new()
        .name("Ben Bitdiddle")
        .create(tx)
        .await
        .unwrap();
    sicp.assoc(AwLesson::students).push(&ben, tx).await.unwrap();
    (sicp, ben)
}

#[tokio::test]
async fn habtm_destroy_order__test_may_not_delete_a_lesson_with_students() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (sicp, _ben) = lesson_with_student(&tx).await;
    let before = AwLesson::query().count(&tx).await.unwrap();
    // `assert_raises LessonError`: a user-defined exception has no entry in oracle/mappings.toml,
    // so the error is asserted without an oracle key (D180); the hook's `Err` is `Aborted`.
    match sicp.clone().delete(&tx).await {
        Err(Error::Aborted { .. }) => {}
        other => panic!("the lesson with students was deleted: {other:?}"),
    }
    // `assert_no_difference("Lesson.count")`, asserted without an oracle key (D180).
    let after = AwLesson::query().count(&tx).await.unwrap();
    if before != after {
        panic!("the lesson count moved: {before} -> {after}");
    }
    // `assert_not_predicate sicp, :destroyed?`: the row is still there.
    let there = AwLesson::query()
        .filter(AwLesson::id.eq(sicp.id))
        .exists(&tx)
        .await
        .unwrap();
    check("L18", &there);
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_student_with_lessons_leaves_student_lesson_association_intact(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sicp = AwLesson::new().name("SICP").create(&tx).await.unwrap();
    let ben = AwGuardedStudent::new()
        .name("Ben Bitdiddle")
        .create(&tx)
        .await
        .unwrap();
    ben.assoc(AwGuardedStudent::lessons)
        .push(&sicp, &tx)
        .await
        .unwrap();
    // `ben.destroy` with `raise ActiveRecord::Rollback unless lessons.empty?`: nothing is deleted.
    match ben.clone().delete(&tx).await {
        Err(Error::Aborted { .. }) => {}
        other => panic!("the guarded delete went through: {other:?}"),
    }
    let lessons = ben.related(AwGuardedStudent::lessons);
    check_relation_sql("L44", &Sql::of(&lessons, cx.db().dialect()));
    // `assert_not_empty ben.reload.lessons`, asserted without an oracle key (D180).
    if !lessons.exists(&tx).await.unwrap() {
        panic!("the student lost its lessons");
    }
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_lesson_with_students_leaves_student_lesson_association_intact(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (sicp, _ben) = lesson_with_student(&tx).await;
    // `assert_raises LessonError`, asserted without an oracle key (D180, see above).
    match sicp.clone().delete(&tx).await {
        Err(Error::Aborted { .. }) => {}
        other => panic!("the lesson with students was deleted: {other:?}"),
    }
    let students = sicp.related(AwLesson::students);
    check_relation_sql("L59", &Sql::of(&students, cx.db().dialect()));
    // `assert_not_empty sicp.reload.students`, asserted without an oracle key (D180).
    if !students.exists(&tx).await.unwrap() {
        panic!("the lesson lost its students");
    }
}
