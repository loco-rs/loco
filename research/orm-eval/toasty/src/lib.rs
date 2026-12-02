pub mod models;
pub mod scenario;
pub mod sqllog;

/// Helper for the probes: in-memory SQLite with schema and one user + post.
pub async fn probe_db() -> toasty::Result<(toasty::Db, models::Post)> {
    use models::User;
    let mut db = toasty::Db::builder()
        .models(toasty::models!(crate::*))
        .connect("sqlite::memory:")
        .await?;
    db.push_schema().await?;
    let u = toasty::create!(User { email: "a@x.test", name: "A" }).exec(&mut db).await?;
    let p = toasty::create!(in u.posts() { title: "T", votes: 11_i64 }).exec(&mut db).await?;
    Ok((db, p))
}
