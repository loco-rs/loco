//! Habtm seed over raw sqlx: two schools, three departments, five courses, four students.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "North"), (2, "South")] {
        sqlx::query("INSERT INTO schools (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, school, name) in [(1i64, 1i64, "Maths"), (2, 1, "Arts"), (3, 2, "Science")] {
        sqlx::query("INSERT INTO departments (id, school_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(school)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, dept, title, active) in [
        (1i64, 1i64, "Algebra", true),
        (2, 1, "Geometry", false),
        (3, 2, "Painting", true),
        (4, 2, "Sculpture", true),
        (5, 3, "Physics", true),
    ] {
        sqlx::query("INSERT INTO courses (id, department_id, title, active) VALUES (?,?,?,?)")
            .bind(id)
            .bind(dept)
            .bind(title)
            .bind(active)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in [(1i64, "Ann"), (2, "Bob"), (3, "Cy"), (4, "Di")] {
        sqlx::query("INSERT INTO students (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (course, student) in [(1i64, 1i64), (1, 2), (2, 1), (3, 2), (3, 3), (5, 1)] {
        sqlx::query("INSERT INTO courses_students (course_id, student_id) VALUES (?,?)")
            .bind(course)
            .bind(student)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in [(1i64, "hard"), (2, "fun")] {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, tag, ty, tid) in [
        (1i64, 1i64, "Course", 1i64),
        (2, 1, "Course", 5),
        (3, 2, "Course", 3),
        (4, 2, "Student", 1),
        (5, 1, "Student", 2),
    ] {
        sqlx::query(
            "INSERT INTO taggings (id, tag_id, taggable_type, taggable_id) VALUES (?,?,?,?)",
        )
        .bind(id)
        .bind(tag)
        .bind(ty)
        .bind(tid)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
