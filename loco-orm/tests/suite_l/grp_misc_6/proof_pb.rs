//! Proof PB (PLAN §3): what a query loaded is part of the result type, two levels
//! deep. Each `includes` adds an accessor; the accessor of a relation that was not asked
//! for does not type-check (reject half: `tests/ui/p5_*.rs`).
//!
//! Primary design: `Model::Loaded<L>` (a generic associated type) with one generated
//! accessor per relation, bounded by a per-relation trait over the load list. The
//! load list is a cons list `(Include<relation, nested>, rest)`, not a flat tuple.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Include;

#[model]
#[has_many(posts: Post)]
#[has_one(profile: Profile)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
}

#[model]
#[belongs_to(user: User)]
pub struct Profile {
    pub id: Id<Profile>,
    pub user_id: Id<User>,
    pub bio: String,
}

#[model]
#[belongs_to(user: User)]
#[belongs_to(editor: User, foreign_key = editor_id)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub editor_id: Option<Id<User>>,
    pub title: String,
}

#[model]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

// The result types, written out. Nothing below needs them spelled; they are here to
// show that the loaded state is an ordinary, nameable type.
type PostWithComments = post::With<(post::comments,)>;
type UserWithPostsAndComments = user::With<(Include<user::posts, (Include<post::comments>, ())>,)>;

async fn setup() -> Result<Db> {
    let db = Db::connect("sqlite::memory:").await?;
    // TODO(spec §10): replace with migrations once the schema builder exists.
    for ddl in [
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL)",
        "CREATE TABLE profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         user_id INTEGER NOT NULL REFERENCES users(id), bio TEXT NOT NULL)",
        "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         user_id INTEGER NOT NULL REFERENCES users(id), \
         editor_id INTEGER REFERENCES users(id), title TEXT NOT NULL)",
        "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await?;
    }
    let alice = User::new()
        .set(User::email, "alice@x.test")
        .create()
        .on(&db)
        .await?;
    let bob = User::new()
        .set(User::email, "bob@x.test")
        .create()
        .on(&db)
        .await?;
    Profile::new()
        .set(Profile::user_id, alice.id)
        .set(Profile::bio, "writes")
        .create()
        .on(&db)
        .await?;
    let a1 = Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A1")
        .set(Post::editor_id, bob.id)
        .create()
        .on(&db)
        .await?;
    let a2 = Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A2")
        .create()
        .on(&db)
        .await?;
    Post::new()
        .set(Post::user_id, bob.id)
        .set(Post::title, "B1")
        .create()
        .on(&db)
        .await?;
    Comment::new()
        .set(Comment::post_id, a1.id)
        .set(Comment::body, "c1")
        .create()
        .on(&db)
        .await?;
    Comment::new()
        .set(Comment::post_id, a1.id)
        .set(Comment::body, "c2")
        .create()
        .on(&db)
        .await?;
    Comment::new()
        .set(Comment::post_id, a2.id)
        .set(Comment::body, "c3")
        .create()
        .on(&db)
        .await?;
    Ok(db)
}

fn comment_bodies(post: &PostWithComments) -> Vec<&str> {
    post.comments().iter().map(|c| c.body.as_str()).collect()
}

#[tokio::test]
async fn has_many_two_levels() -> Result<()> {
    let db = setup().await?;

    let users: Vec<UserWithPostsAndComments> = User::query()
        .includes(
            User::posts
                .includes(Post::comments.order(Comment::id))
                .order(Post::id),
        )
        .order(User::id)
        .all()
        .on(&db)
        .await?;

    assert_eq!(users.len(), 2);
    // The wrapper dereferences to the record.
    assert_eq!(users[0].email, "alice@x.test");
    let posts: &[PostWithComments] = users[0].posts();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0].title, "A1");
    let comments: &[Comment] = posts[0].comments();
    assert_eq!(comments.len(), 2);
    assert_eq!(comment_bodies(&posts[0]), ["c1", "c2"]);
    assert_eq!(comment_bodies(&posts[1]), ["c3"]);

    assert_eq!(users[1].posts().len(), 1);
    assert!(users[1].posts()[0].comments().is_empty());
    Ok(())
}

#[tokio::test]
async fn belongs_to_two_levels() -> Result<()> {
    let db = setup().await?;

    let comments = Comment::query()
        .includes(Comment::post.includes(Post::user))
        .order(Comment::id)
        .all()
        .on(&db)
        .await?;

    // comment -> post -> user, each step a typed accessor returning a reference.
    let walked: Vec<(&str, &str, &str)> = comments
        .iter()
        .map(|c| {
            (
                c.body.as_str(),
                c.post().title.as_str(),
                c.post().user().email.as_str(),
            )
        })
        .collect();
    assert_eq!(
        walked,
        [
            ("c1", "A1", "alice@x.test"),
            ("c2", "A1", "alice@x.test"),
            ("c3", "A2", "alice@x.test"),
        ]
    );

    let user: &User = comments[0].post().user();
    assert_eq!(user.email, "alice@x.test");
    Ok(())
}

#[tokio::test]
async fn several_relations_on_one_query() -> Result<()> {
    let db = setup().await?;

    // Three relations of Post, one of them nested and one optional; the accessors
    // are found wherever the relation sits in the list.
    let posts = Post::query()
        .includes(Post::user.includes(User::profile))
        .includes(Post::editor)
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(&db)
        .await?;

    assert_eq!(posts.len(), 3);
    let a1 = &posts[0];
    assert_eq!(a1.user().email, "alice@x.test");
    let profile: Option<&Profile> = a1.user().profile();
    assert_eq!(profile.map(|p| p.bio.as_str()), Some("writes"));
    let editor: Option<&User> = a1.editor();
    assert_eq!(editor.map(|u| u.email.as_str()), Some("bob@x.test"));
    assert_eq!(a1.comments().len(), 2);

    let b1 = &posts[2];
    assert_eq!(b1.user().email, "bob@x.test");
    assert!(b1.user().profile().is_none());
    assert!(b1.editor().is_none());
    assert!(b1.comments().is_empty());

    // The loaded value can be turned back into the plain record.
    let plain: Post = posts[1].clone().into_model();
    assert_eq!(plain.title, "A2");
    Ok(())
}

#[tokio::test]
async fn loaded_state_survives_the_other_terminals() -> Result<()> {
    let db = setup().await?;

    let first = Post::query()
        .includes(Post::comments)
        .order(Post::id)
        .first()
        .on(&db)
        .await?;
    let first: PostWithComments = first.ok_or(Error::not_found("Post"))?;
    assert_eq!(first.comments().len(), 2);

    let page = Post::query()
        .includes(Post::comments)
        .order(Post::id)
        .paginate(2, 2)
        .on(&db)
        .await?;
    assert_eq!(page.total_items, 3);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].title, "B1");
    assert!(page.items[0].comments().is_empty());

    let found = Post::query()
        .includes(Post::user)
        .find(first.id)
        .on(&db)
        .await?;
    assert_eq!(found.user().email, "alice@x.test");
    Ok(())
}
