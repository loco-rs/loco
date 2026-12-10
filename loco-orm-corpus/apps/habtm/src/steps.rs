//! Habtm steps HB01..HB16. Every step is portable; every list is ordered by id.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Course, Department, Link, School, Student, Tag, Tagging};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("HB01", |db| Box::pin(hb01(db))),
    ("HB02", |db| Box::pin(hb02(db))),
    ("HB03", |db| Box::pin(hb03(db))),
    ("HB04", |db| Box::pin(hb04(db))),
    ("HB05", |db| Box::pin(hb05(db))),
    ("HB06", |db| Box::pin(hb06(db))),
    ("HB07", |db| Box::pin(hb07(db))),
    ("HB08", |db| Box::pin(hb08(db))),
    ("HB09", |db| Box::pin(hb09(db))),
    ("HB10", |db| Box::pin(hb10(db))),
    ("HB11", |db| Box::pin(hb11(db))),
    ("HB12", |db| Box::pin(hb12(db))),
    ("HB13", |db| Box::pin(hb13(db))),
    ("HB14", |db| Box::pin(hb14(db))),
    ("HB15", |db| Box::pin(hb15(db))),
    ("HB16", |db| Box::pin(hb16(db))),
];

async fn course(db: &Db, id: i64) -> Course {
    Course::find(Id::<Course>::new(id), db).await.unwrap()
}
async fn student(db: &Db, id: i64) -> Student {
    Student::find(Id::<Student>::new(id), db).await.unwrap()
}
async fn school(db: &Db, id: i64) -> School {
    School::find(Id::<School>::new(id), db).await.unwrap()
}
async fn tag(db: &Db, id: i64) -> Tag {
    Tag::find(Id::<Tag>::new(id), db).await.unwrap()
}

/// The student names of a course, by student id.
async fn students_of(db: &Db, c: i64) -> Vec<String> {
    course(db, c)
        .await
        .related(Course::students)
        .order_by(Student::id)
        .select(Student::name)
        .all(db)
        .await
        .unwrap()
}

async fn courses_of(db: &Db, s: i64) -> Vec<String> {
    student(db, s)
        .await
        .related(Student::courses)
        .order_by(Course::id)
        .select(Course::title)
        .all(db)
        .await
        .unwrap()
}

async fn links(db: &Db) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = Link::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|l| (l.course_id, l.student_id))
        .collect();
    v.sort_unstable();
    v
}

/// HB01: the join table and the seeded links.
async fn hb01(db: &Db) -> Value {
    json!({"links": links(db).await, "algebra": students_of(db, 1).await, "ann": courses_of(db, 1).await})
}

/// HB02: `<<` and duplicates.
async fn hb02(db: &Db) -> Value {
    let (c, s) = (course(db, 4).await, student(db, 4).await);
    c.assoc(Course::students).push(&s, db).await.unwrap();
    c.assoc(Course::students).push(&s, db).await.unwrap();
    let after = (
        students_of(db, 4).await,
        courses_of(db, 4).await,
        links(db).await.iter().filter(|l| l.0 == 4).count(),
    );
    json!({"students_of_4": after.0, "courses_of_di": after.1, "join_rows": after.2})
}

/// HB03: `delete` removes every join row of the pair.
async fn hb03(db: &Db) -> Value {
    let (c, s) = (course(db, 4).await, student(db, 4).await);
    let removed = c.assoc(Course::students).delete(&s, db).await.unwrap();
    json!({"removed": removed, "students_of_4": students_of(db, 4).await, "join_rows": links(db).await.iter().filter(|l| l.0 == 4).count()})
}

/// HB04: clear, ids=, replace.
async fn hb04(db: &Db) -> Value {
    let c = course(db, 1).await;
    c.assoc(Course::students)
        .set_ids([Id::<Student>::new(3), Id::<Student>::new(4)], db)
        .await
        .unwrap();
    let ids = students_of(db, 1).await;
    let (b, d) = (student(db, 2).await, student(db, 4).await);
    c.assoc(Course::students)
        .replace(&[b, d], db)
        .await
        .unwrap();
    let replaced = students_of(db, 1).await;
    c.assoc(Course::students).clear(db).await.unwrap();
    json!({"ids_set": ids, "replaced": replaced, "cleared": students_of(db, 1).await, "links": links(db).await})
}

/// HB05: destroying either side cleans the join rows.
async fn hb05(db: &Db) -> Value {
    let before = links(db).await.len();
    student(db, 4).await.delete(db).await.unwrap();
    let after_student = links(db).await.len();
    // Course 2 (Geometry) has no taggings, so it can go; its department keeps standing.
    course(db, 2).await.delete(db).await.unwrap();
    json!({"before": before, "after_student": after_student, "after_course": links(db).await.len(), "links": links(db).await})
}

/// HB06: through reads.
async fn hb06(db: &Db) -> Value {
    // A new, inactive course in Maths with Ann in it as well as in Algebra: she is reached twice.
    let calculus = Course::new()
        .department_id(Id::<Department>::new(1))
        .title("Calculus")
        .active(false)
        .create(db)
        .await
        .unwrap();
    for c in [course(db, 1).await, calculus] {
        c.assoc(Course::students)
            .push(&student(db, 1).await, db)
            .await
            .unwrap();
    }
    let north = school(db, 1).await;
    let courses: Vec<String> = north
        .related(School::courses)
        .order_by(Course::id)
        .select(Course::title)
        .all(db)
        .await
        .unwrap();
    let maths = Department::find(Id::<Department>::new(1), db)
        .await
        .unwrap();
    let students: Vec<String> = maths
        .related(Department::students)
        .order_by(Student::id)
        .select(Student::name)
        .all(db)
        .await
        .unwrap();
    json!({"school_courses": courses, "dept_students": students})
}

/// HB07: through of through, distinct.
async fn hb07(db: &Db) -> Value {
    let north = school(db, 1).await;
    let all: Vec<String> = north
        .related(School::students)
        .order_by(Student::id)
        .select(Student::name)
        .all(db)
        .await
        .unwrap();
    let distinct: Vec<String> = north
        .related(School::students)
        .distinct()
        .order_by(Student::name)
        .select(Student::name)
        .all(db)
        .await
        .unwrap();
    json!({"students": all, "distinct": distinct, "count": north.related(School::students).count(db).await.unwrap()})
}

/// HB08: source and source_type.
async fn hb08(db: &Db) -> Value {
    let hard = tag(db, 1).await;
    let fun = tag(db, 2).await;
    let titles = |t: &Tag| {
        t.related(Tag::courses)
            .order_by(Course::id)
            .select(Course::title)
    };
    json!({"hard_courses": titles(&hard).all(db).await.unwrap(), "fun_courses": titles(&fun).all(db).await.unwrap(),
           "hard_students": hard.related(Tag::students).order_by(Student::id).select(Student::name).all(db).await.unwrap(),
           "fun_students": fun.related(Tag::students).order_by(Student::id).select(Student::name).all(db).await.unwrap(),
           "course_tags": course(db, 1).await.related(Course::tags).order_by(Tag::id).select(Tag::name).all(db).await.unwrap()})
}

/// HB09: the writes Rails refuses (`HasManyThroughNestedAssociationsAreReadonly` for `school.students << s`, whose through is itself a
/// through, and `HasManyThroughCantAssociateThroughHasOneOrManyReflection` for `department.students << s`, whose `source` is a
/// has_many / habtm). Loco does not define the writers for such a source (D220: the call does not compile, see tests/ui/au_through_*),
/// so the refusal is a compile error here and prints the same `true` the Ruby `rescue` does.
async fn hb09(_db: &Db) -> Value {
    json!({"nested_through_readonly": true, "through_has_many_source": true})
}

/// HB10: a scope on a through association.
async fn hb10(db: &Db) -> Value {
    let north = school(db, 1).await;
    let active: Vec<String> = north
        .related(School::active_courses)
        .order_by(Course::id)
        .select(Course::title)
        .all(db)
        .await
        .unwrap();
    let all: Vec<String> = north
        .related(School::courses)
        .order_by(Course::id)
        .select(Course::title)
        .all(db)
        .await
        .unwrap();
    json!({"active": active, "all": all})
}

/// HB11: counts, exists and joins over through.
async fn hb11(db: &Db) -> Value {
    let north = school(db, 1).await;
    let south = school(db, 2).await;
    let joined: Vec<(String, i64)> = School::query()
        .join(School::courses)
        .group_by(School::name)
        .select((School::name, count()))
        .order_by(School::name)
        .all(db)
        .await
        .unwrap();
    json!({"north_courses": north.related(School::courses).count(db).await.unwrap(),
           "south_courses": south.related(School::courses).count(db).await.unwrap(),
           "north_students_exist": north.related(School::students).exists(db).await.unwrap(),
           "joined": joined.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>()})
}

/// HB12: create through a join model.
async fn hb12(db: &Db) -> Value {
    let c = course(db, 3).await;
    let t = c
        .assoc(Course::tags)
        .create(Tag::new().name("new"), db)
        .await
        .unwrap();
    let taggings = Tagging::filter(Tagging::tag_id.eq(t.id))
        .count(db)
        .await
        .unwrap();
    json!({"tag": t.name, "taggings_for_tag": taggings, "course_tags": course(db, 3).await.related(Course::tags).order_by(Tag::id).select(Tag::name).all(db).await.unwrap()})
}

/// HB13: write through a source_type association.
async fn hb13(db: &Db) -> Value {
    let fun = tag(db, 2).await;
    let c5 = course(db, 5).await;
    fun.assoc(Tag::courses).push(&c5, db).await.unwrap();
    let courses: Vec<String> = fun
        .related(Tag::courses)
        .order_by(Course::id)
        .select(Course::title)
        .all(db)
        .await
        .unwrap();
    let rows = Tagging::filter(Tagging::tag_id.eq(fun.id))
        .count(db)
        .await
        .unwrap();
    json!({"fun_courses": courses, "taggings": rows})
}

/// HB14: ids readers.
async fn hb14(db: &Db) -> Value {
    let ids: Vec<Id<Course>> = student(db, 1)
        .await
        .related(Student::courses)
        .order_by(Course::id)
        .select(Course::id)
        .all(db)
        .await
        .unwrap();
    let sids: Vec<Id<Student>> = course(db, 3)
        .await
        .related(Course::students)
        .order_by(Student::id)
        .select(Student::id)
        .all(db)
        .await
        .unwrap();
    json!({"ann_course_ids": ids.iter().map(|i| i.into_inner()).collect::<Vec<_>>(), "painting_student_ids": sids.iter().map(|i| i.into_inner()).collect::<Vec<_>>()})
}

/// HB15: joins and grouping over habtm.
async fn hb15(db: &Db) -> Value {
    let per: Vec<(String, i64)> = Student::query()
        .join(Student::courses)
        .group_by(Student::name)
        .select((Student::name, count()))
        .order_by(Student::name)
        .all(db)
        .await
        .unwrap();
    let busy: Vec<String> = Student::query()
        .join(Student::courses)
        .group_by(Student::name)
        .having(count().gt(1))
        .select(Student::name)
        .order_by(Student::name)
        .all(db)
        .await
        .unwrap();
    json!({"per_student": per.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(), "busy": busy})
}

/// HB16: tallies.
async fn hb16(db: &Db) -> Value {
    json!({"courses": Course::query().count(db).await.unwrap(), "students": Student::query().count(db).await.unwrap(),
           "links": links(db).await.len(), "taggings": Tagging::query().count(db).await.unwrap(), "tags": Tag::query().count(db).await.unwrap()})
}
