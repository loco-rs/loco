//! Workload steps. Each returns `{"sql": [..writes in order..], ..}` and what the step asks about.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{
    Avatar, Badge, Comment, CommentCommentable, Group, Guard, Lock, Membership, Note, Person,
    Photo, Post, Profile, Seal, Stamp, Tag,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOKED: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Z01" => z01, "Z02" => z02, "Z03" => z03, "Z04" => z04,
    "Z05" => z05, "Z06" => z06, "Z07" => z07, "Z08" => z08,
}

/// `DELETE table` / `UPDATE table`: the write statements, the order they are sent in.
fn normalize(sql: &str) -> Option<String> {
    let rest = sql
        .strip_prefix("DELETE FROM ")
        .map(|r| ("DELETE", r))
        .or_else(|| sql.strip_prefix("UPDATE ").map(|r| ("UPDATE", r)))?;
    let table = rest.1.split_whitespace().next()?.trim_matches('"');
    Some(format!("{} {table}", rest.0))
}

fn hook(db: &Db) {
    if HOOKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    db.on_statement(|e| {
        if let Some(line) = normalize(e.sql()) {
            SQL.lock().unwrap().push(line);
        }
    });
}

fn take() -> Vec<String> {
    std::mem::take(&mut *SQL.lock().unwrap())
}

async fn counts(db: &Db) -> Value {
    json!({
        "people": Person::query().count(db).await.unwrap(),
        "posts": Post::query().count(db).await.unwrap(),
        "photos": Photo::query().count(db).await.unwrap(),
        "comments": Comment::query().count(db).await.unwrap(),
        "notes": Note::query().count(db).await.unwrap(),
        "tags": Tag::query().count(db).await.unwrap(),
        "tags_owned": Tag::filter(Tag::person_id.is_not_null()).count(db).await.unwrap(),
        "locks": Lock::query().count(db).await.unwrap(),
        "guards": Guard::query().count(db).await.unwrap(),
        "profiles": Profile::query().count(db).await.unwrap(),
        "avatars": Avatar::query().count(db).await.unwrap(),
        "badges": Badge::query().count(db).await.unwrap(),
        "badges_owned": Badge::filter(Badge::person_id.is_not_null()).count(db).await.unwrap(),
        "seals": Seal::query().count(db).await.unwrap(),
        "stamps": Stamp::query().count(db).await.unwrap(),
        "groups": Group::query().count(db).await.unwrap(),
        "memberships": Membership::query().count(db).await.unwrap(),
    })
}

async fn person(db: &Db, name: &str) -> Person {
    Person::new()
        .set(Person::name, name)
        .create(db)
        .await
        .unwrap()
}

/// The text of the refusal, without the `Validation failed: ` Rails puts only on `errors.full_messages` of a raise.
fn message(e: &Error) -> String {
    e.to_string()
        .trim_start_matches("Validation failed: ")
        .to_owned()
}

/// Z01 destroy a person: the writes in order, the rows left.
async fn z01(db: &Db) -> Value {
    hook(db);
    let p = person(db, "ann").await;
    for n in ["p1", "p2"] {
        let post = Post::new()
            .set(Post::name, n)
            .set(Post::person_id, p.id)
            .create(db)
            .await
            .unwrap();
        Comment::new()
            .set(Comment::name, format!("c-{n}"))
            .set_morph(Comment::commentable, CommentCommentable::Post(post.id))
            .create(db)
            .await
            .unwrap();
    }
    Note::new()
        .set(Note::name, "n")
        .set(Note::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Tag::new()
        .set(Tag::name, "t")
        .set(Tag::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Profile::new()
        .set(Profile::name, "pr")
        .set(Profile::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Avatar::new()
        .set(Avatar::name, "av")
        .set(Avatar::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Badge::new()
        .set(Badge::name, "bd")
        .set(Badge::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"ok": r.is_ok(), "sql": take(), "counts": counts(db).await})
}

/// Z02 `restrict_with_exception` on a `has_many`: the text, nothing written.
async fn z02(db: &Db) -> Value {
    let p = person(db, "bob").await;
    Lock::new()
        .set(Lock::name, "l")
        .set(Lock::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"error": r.err().map(|e| message(&e)), "sql": take(), "counts": counts(db).await})
}

/// Z03 `restrict_with_error` on a `has_many`: false, a base error, nothing written.
async fn z03(db: &Db) -> Value {
    let p = person(db, "cy").await;
    Guard::new()
        .set(Guard::name, "g")
        .set(Guard::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"error": r.err().map(|e| message(&e)), "sql": take(), "counts": counts(db).await})
}

/// Z04 `restrict_with_exception` on a `has_one`.
async fn z04(db: &Db) -> Value {
    let p = person(db, "dee").await;
    Seal::new()
        .set(Seal::name, "s")
        .set(Seal::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"error": r.err().map(|e| message(&e)), "sql": take(), "counts": counts(db).await})
}

/// Z05 `restrict_with_error` on a `has_one`.
async fn z05(db: &Db) -> Value {
    let p = person(db, "eve").await;
    Stamp::new()
        .set(Stamp::name, "st")
        .set(Stamp::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"error": r.err().map(|e| message(&e)), "sql": take(), "counts": counts(db).await})
}

/// Z06 `has_many through, dependent: :delete_all`: the join rows go, the groups stay.
async fn z06(db: &Db) -> Value {
    let p = person(db, "fay").await;
    for n in ["g1", "g2"] {
        let g = Group::new().set(Group::name, n).create(db).await.unwrap();
        Membership::new()
            .set(Membership::person_id, p.id)
            .set(Membership::group_id, g.id)
            .create(db)
            .await
            .unwrap();
    }
    take();
    let r = p.destroy(db).await;
    json!({"ok": r.is_ok(), "sql": take(), "counts": counts(db).await})
}

/// Z07 a polymorphic `has_many`: `:destroy` for a post, `:delete_all` for a photo; only its own comments go.
async fn z07(db: &Db) -> Value {
    let post = Post::new().set(Post::name, "pp").create(db).await.unwrap();
    let photo = Photo::new()
        .set(Photo::name, "ph")
        .create(db)
        .await
        .unwrap();
    for (n, who) in [
        ("a", CommentCommentable::Post(post.id)),
        ("b", CommentCommentable::Post(post.id)),
        ("c", CommentCommentable::Photo(photo.id)),
        ("d", CommentCommentable::Photo(photo.id)),
    ] {
        Comment::new()
            .set(Comment::name, n)
            .set_morph(Comment::commentable, who)
            .create(db)
            .await
            .unwrap();
    }
    let other = Post::new()
        .set(Post::name, "keep")
        .create(db)
        .await
        .unwrap();
    Comment::new()
        .set(Comment::name, "k")
        .set_morph(Comment::commentable, CommentCommentable::Post(other.id))
        .create(db)
        .await
        .unwrap();
    take();
    post.destroy(db).await.unwrap();
    let after_post = take();
    photo.destroy(db).await.unwrap();
    let after_photo = take();
    let left = Comment::query().order(Comment::id).all(db).await.unwrap();
    json!({"post": after_post, "photo": after_photo,
           "left": left.iter().map(|c| c.name.clone()).collect::<Vec<_>>()})
}

/// Z08 a destroying relation declared before a restricting one runs first; the rollback takes it back.
async fn z08(db: &Db) -> Value {
    let p = person(db, "gus").await;
    Post::new()
        .set(Post::name, "px")
        .set(Post::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Note::new()
        .set(Note::name, "nx")
        .set(Note::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    Guard::new()
        .set(Guard::name, "gx")
        .set(Guard::person_id, p.id)
        .create(db)
        .await
        .unwrap();
    take();
    let r = p.destroy(db).await;
    json!({"error": r.err().map(|e| message(&e)), "sql": take(), "counts": counts(db).await})
}
