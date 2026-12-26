use chrono::{NaiveDate, NaiveDateTime};
use diesel::prelude::*;
use diesel::sqlite::{Sqlite, SqliteConnection};
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use serde_json::{Value, json};

use crate::models::{NewPost, NewUser, Post, User};
use crate::schema::{posts, users};

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

pub fn ts(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("valid date")
}

/// 1. embedded diesel_migrations
pub fn migrate(conn: &mut SqliteConnection) -> Res<Value> {
    let applied = conn.run_pending_migrations(MIGRATIONS)?;
    Ok(json!(applied.iter().map(|v| v.to_string()).collect::<Vec<_>>()))
}

/// 2. Insertable structs; every column is set by us (diesel sets no timestamps itself)
pub fn seed(conn: &mut SqliteConnection) -> Res<Value> {
    let t0 = ts(2026, 1, 1);
    let alice: User = diesel::insert_into(users::table)
        .values(NewUser { email: "alice@x.test", name: "Alice", created_at: t0 })
        .returning(User::as_returning())
        .get_result(conn)?;
    let bob: User = diesel::insert_into(users::table)
        .values(NewUser { email: "bob@x.test", name: "Bob", created_at: t0 })
        .returning(User::as_returning())
        .get_result(conn)?;
    let p = |user_id, title, body, votes, published_at| NewPost {
        user_id,
        title,
        body,
        votes,
        published_at,
        created_at: t0,
        updated_at: t0,
    };
    let rows = vec![
        p(alice.id, "A1", Some("b"), 5, Some(ts(2026, 1, 1))),
        p(alice.id, "A2", None, 20, Some(ts(2026, 2, 1))),
        p(alice.id, "A3", Some("b"), 30, None),
        p(bob.id, "B1", None, 15, Some(ts(2026, 3, 1))),
    ];
    let n = diesel::insert_into(posts::table).values(&rows).execute(conn)?;
    Ok(json!({ "users": 2, "posts": n }))
}

/// 3.
pub fn find(conn: &mut SqliteConnection) -> Res<Value> {
    let u1: User = users::table.find(1_i64).select(User::as_select()).first(conn)?;
    let bob: User = users::table
        .filter(users::email.eq("bob@x.test"))
        .select(User::as_select())
        .first(conn)?;
    Ok(json!({ "by_pk": u1.email, "by_email": bob.email }))
}

/// 4.
pub fn filter(conn: &mut SqliteConnection) -> Res<Value> {
    let titles: Vec<String> = posts::table
        .filter(posts::votes.gt(10).and(posts::published_at.is_not_null()))
        .order(posts::published_at.desc())
        .limit(10)
        .select(posts::title)
        .load(conn)?;
    Ok(json!(titles))
}

/// 5. load, mutate, `save_changes` (AsChangeset of the whole struct)
pub fn update(conn: &mut SqliteConnection) -> Res<Value> {
    let mut post: Post = posts::table
        .filter(posts::title.eq("A1"))
        .select(Post::as_select())
        .first(conn)?;
    post.title = "A1-edited".to_owned();
    let saved: Post = post.save_changes(conn)?;
    Ok(json!(saved.title))
}

/// The alternative, column-targeted update; rendered with `debug_query` (not executed).
pub fn update_targeted_sql(post_id: i64) -> String {
    let q = diesel::update(posts::table.find(post_id)).set(posts::title.eq("A1-edited"));
    diesel::debug_query::<Sqlite, _>(&q).to_string()
}

/// 6. belonging_to + grouped_by (users -> posts); inner_join (posts -> user)
pub fn eager(conn: &mut SqliteConnection) -> Res<Value> {
    let all_users: Vec<User> = users::table.order(users::id).select(User::as_select()).load(conn)?;
    let all_posts: Vec<Post> = Post::belonging_to(&all_users)
        .order(posts::title)
        .select(Post::as_select())
        .load(conn)?;
    let users_with_posts: Vec<Value> = all_posts
        .grouped_by(&all_users)
        .into_iter()
        .zip(&all_users)
        .map(|(ps, u)| {
            json!({ "email": u.email, "posts": ps.into_iter().map(|p| p.title).collect::<Vec<_>>() })
        })
        .collect();

    let posts_with_user: Vec<(Post, User)> = posts::table
        .inner_join(users::table)
        .order(posts::id)
        .select((Post::as_select(), User::as_select()))
        .load(conn)?;
    let posts_with_email: Vec<Value> = posts_with_user
        .into_iter()
        .map(|(p, u)| json!({ "title": p.title, "email": u.email }))
        .collect();
    Ok(json!({ "users_with_posts": users_with_posts, "posts_with_user": posts_with_email }))
}

/// 7. GROUP BY in SQL
pub fn count(conn: &mut SqliteConnection) -> Res<Value> {
    let rows: Vec<(String, i64)> = users::table
        .left_join(posts::table)
        .group_by(users::id)
        .order(users::id)
        .select((users::email, diesel::dsl::count(posts::id.nullable())))
        .load(conn)?;
    Ok(json!(rows.into_iter().map(|(e, n)| (e, json!(n))).collect::<serde_json::Map<_, _>>()))
}

/// 8. LIMIT/OFFSET + COUNT(*) (diesel has no paginator; two queries)
pub fn paginate(conn: &mut SqliteConnection) -> Res<Value> {
    let (page, per_page) = (2_i64, 2_i64);
    let titles: Vec<String> = posts::table
        .order(posts::id)
        .limit(per_page)
        .offset((page - 1) * per_page)
        .select(posts::title)
        .load(conn)?;
    let total: i64 = posts::table.count().get_result(conn)?;
    Ok(json!({ "titles": titles, "total": total }))
}

/// 9. Connection::transaction rolls back when the closure returns Err
pub fn txn(conn: &mut SqliteConnection) -> Res<Value> {
    let t0 = ts(2026, 1, 1);
    let r: Res<()> = conn.transaction(|c| {
        let carol: User = diesel::insert_into(users::table)
            .values(NewUser { email: "carol@x.test", name: "Carol", created_at: t0 })
            .returning(User::as_returning())
            .get_result(c)?;
        diesel::insert_into(posts::table)
            .values(NewPost {
                user_id: carol.id,
                title: "C1",
                body: None,
                votes: 0,
                published_at: None,
                created_at: t0,
                updated_at: t0,
            })
            .execute(c)?;
        Err("boom".into())
    });
    let err = r.expect_err("closure returned Err").to_string();
    let carol: i64 = users::table.filter(users::email.eq("carol@x.test")).count().get_result(conn)?;
    let c1: i64 = posts::table.filter(posts::title.eq("C1")).count().get_result(conn)?;
    assert_eq!((carol, c1), (0, 0), "transaction must roll back");
    Ok(json!({ "error": err, "carol_rows": carol, "c1_rows": c1 }))
}

/// 10.
pub fn delete(conn: &mut SqliteConnection) -> Res<Value> {
    diesel::delete(posts::table.filter(posts::title.eq("B1"))).execute(conn)?;
    let remaining: i64 = posts::table.count().get_result(conn)?;
    Ok(json!(remaining))
}
