//! A `#[column(readonly)]` column (Rails `attr_readonly`) keeps the value it was inserted with, also
//! where a write reaches it without naming it: an association writer, nested attributes, a touch.
//! Each expectation is what `ActiveRecord` 8.1 does, the writes it lets through included.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::{raw, Graph};

use crate::common;

#[model(table_name = "ro_authors", params)]
#[has_many(posts: Post, foreign_key = author_id, nested(allow_destroy))]
#[has_one(post: Post, foreign_key = author_id, nested(allow_destroy))]
#[has_many(notes: Note, as = owner)]
#[has_one(note: Note, as = owner)]
#[has_many(taggings: Tagging, foreign_key = author_id, dependent = nullify)]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<String>,
    #[column(readonly, default)]
    pub kept: i64,
}

#[model(table_name = "ro_posts", params)]
#[belongs_to(author: Author, foreign_key = author_id, nested(allow_destroy))]
pub struct Post {
    pub id: Id<Post>,
    #[column(readonly)]
    pub author_id: Option<Id<Author>>,
    pub title: Option<String>,
}

#[model(table_name = "ro_taggings")]
#[belongs_to(author: Author, foreign_key = author_id)]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub author_id: Option<Id<Author>>,
    #[column(readonly)]
    pub post_id: Option<Id<Post>>,
}

#[model(table_name = "ro_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Author, Keeper)]
    #[column(readonly)]
    pub owner: Option<NoteOwner>,
    pub title: Option<String>,
}

/// `has_many :posts, dependent: :nullify`.
#[model(table_name = "ro_authors")]
#[has_many(posts: Post, foreign_key = author_id, dependent = nullify)]
pub struct Keeper {
    pub id: Id<Keeper>,
    pub name: Option<String>,
}

/// `has_one :post, dependent: :nullify`.
#[model(table_name = "ro_authors")]
#[has_one(post: Post, foreign_key = author_id, dependent = nullify)]
pub struct Holder {
    pub id: Id<Holder>,
    pub name: Option<String>,
}

/// `attr_readonly :updated_at`.
#[model(table_name = "ro_stamped")]
#[has_one(line: Line, foreign_key = stamped_id, touch)]
pub struct Stamped {
    pub id: Id<Stamped>,
    pub name: Option<String>,
    #[timestamp(updated)]
    #[column(readonly)]
    pub updated_at: Option<Timestamp>,
}

#[model(table_name = "ro_lines")]
#[belongs_to(stamped: Stamped, foreign_key = stamped_id, touch)]
pub struct Line {
    pub id: Id<Line>,
    pub stamped_id: Option<Id<Stamped>>,
    pub title: Option<String>,
    #[timestamp(updated)]
    #[column(readonly)]
    pub updated_at: Option<Timestamp>,
}

const TABLES: [(&str, &str); 6] = [
    ("ro_authors", "name TEXT, kept BIGINT NOT NULL DEFAULT 0"),
    ("ro_posts", "author_id BIGINT, title TEXT"),
    ("ro_taggings", "author_id BIGINT, post_id BIGINT"),
    ("ro_notes", "owner_type TEXT, owner_id BIGINT, title TEXT"),
    ("ro_stamped", "name TEXT, updated_at TIMESTAMP"),
    (
        "ro_lines",
        "stamped_id BIGINT, title TEXT, updated_at TIMESTAMP",
    ),
];

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in TABLES {
            raw::execute(&format!("CREATE TABLE {table} (id {id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    out
}

async fn author(db: &Db, name: &str) -> Author {
    Author::new()
        .set(Author::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

/// A stored post of `of`.
async fn post(db: &Db, of: &Author) -> Post {
    Post::new()
        .set(Post::author_id, of.id)
        .set(Post::title, "x")
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn stored(db: &Db, post: &Post) -> Option<Id<Author>> {
    Post::find(post.id).on(db).await.unwrap().author_id
}

#[track_caller]
fn refused<T>(result: Result<T>, column: &str) {
    match result {
        Ok(_) => panic!("{column} was written"),
        Err(e) => assert_eq!(e.to_string(), format!("{column} is marked as readonly")),
    }
}

/// `test_readonly_attributes_on_belongs_to_association` and its neighbours: the same author again
/// raises as well.
#[tokio::test]
async fn a_belongs_to_writer_does_not_change_a_readonly_foreign_key() {
    for db in &dbs("ro_belongs_to").await {
        let (a, b) = (author(db, "a").await, author(db, "b").await);
        let p = post(db, &a).await;
        refused(p.assoc(Post::author).set(&b).on(db).await, "author_id");
        refused(p.assoc(Post::author).set(&a).on(db).await, "author_id");
        refused(p.assoc(Post::author).clear().on(db).await, "author_id");
        let new = Author::new().set(Author::name, "z");
        refused(p.assoc(Post::author).create(new).on(db).await, "author_id");
        assert_eq!(Author::count().on(db).await.unwrap(), 2);
        refused(
            Graph::of(&p)
                .belongs_to(Post::author, Graph::of(&b))
                .save()
                .on(db)
                .await,
            "author_id",
        );
        refused(
            Graph::of(&p)
                .belongs_to(Post::author, Author::new().set(Author::name, "z"))
                .save()
                .on(db)
                .await,
            "author_id",
        );
        assert_eq!(Author::count().on(db).await.unwrap(), 2);
        assert_eq!(stored(db, &p).await, Some(a.id));

        // The other columns are still written.
        let p = p
            .change()
            .set(Post::title, "y")
            .update()
            .on(db)
            .await
            .unwrap();
        assert_eq!(p.title.as_deref(), Some("y"));
    }
}

#[tokio::test]
async fn a_has_many_writer_takes_no_row_over_and_lets_one_go() {
    for db in &dbs("ro_has_many").await {
        let (a, b) = (author(db, "a").await, author(db, "b").await);
        let p = post(db, &a).await;
        let (of_a, of_b) = (a.assoc(Author::posts), b.assoc(Author::posts));
        refused(of_b.push(&p).on(db).await, "author_id");
        refused(of_a.push(&p).on(db).await, "author_id");
        refused(
            of_b.replace(std::slice::from_ref(&p)).on(db).await,
            "author_id",
        );
        refused(of_b.set_ids([p.id]).on(db).await, "author_id");
        refused(
            Graph::of(&b)
                .has_many(Author::posts, Graph::of(&p))
                .save()
                .on(db)
                .await,
            "author_id",
        );
        assert_eq!(stored(db, &p).await, Some(a.id));

        // A new row takes its author, and what leaves is nullified as `update_all` does it.
        let new = of_b.create(Post::new()).on(db).await.unwrap();
        assert_eq!(stored(db, &new).await, Some(b.id));
        of_b.delete(&new).on(db).await.unwrap();
        assert_eq!(stored(db, &new).await, None);
        of_a.replace(&[]).on(db).await.unwrap();
        assert_eq!(stored(db, &p).await, None);
        let p = post(db, &a).await;
        of_a.clear().on(db).await.unwrap();
        assert_eq!(stored(db, &p).await, None);
    }
}

#[tokio::test]
async fn a_has_one_writer_does_not_change_a_readonly_foreign_key() {
    for db in &dbs("ro_has_one").await {
        let (a, b) = (author(db, "a").await, author(db, "b").await);
        let p = post(db, &a).await;
        let (of_a, of_b) = (a.assoc(Author::post), b.assoc(Author::post));
        refused(of_b.set(&p).on(db).await, "author_id");
        refused(of_b.set_over(None, &p).on(db).await, "author_id");
        refused(of_a.clear().on(db).await, "author_id");
        refused(of_a.clear_over(Some(&p)).on(db).await, "author_id");
        refused(of_a.create(Post::new()).on(db).await, "author_id");
        refused(of_a.set_new(Post::new()).on(db).await, "author_id");
        refused(
            Graph::of(&b)
                .has_one(Author::post, Graph::of(&p))
                .save()
                .on(db)
                .await,
            "author_id",
        );
        assert_eq!(stored(db, &p).await, Some(a.id));
        assert_eq!(Post::count().on(db).await.unwrap(), 1);

        // The target it has already.
        assert_eq!(of_a.set(&p).on(db).await.unwrap().id, p.id);
    }
}

#[tokio::test]
async fn a_readonly_polymorphic_link_keeps_its_type_and_id() {
    for db in &dbs("ro_polymorphic").await {
        let (a, b) = (author(db, "a").await, author(db, "b").await);
        let note = Note::new()
            .set(Note::owner, a.id)
            .create()
            .on(db)
            .await
            .unwrap();
        for refusal in [
            a.assoc(Author::note).clear().on(db).await.map(|_| ()),
            b.assoc(Author::note).set(&note).on(db).await.map(|_| ()),
            b.assoc(Author::notes).push(&note).on(db).await.map(|_| ()),
            note.change()
                .set(Note::owner, b.id)
                .update()
                .on(db)
                .await
                .map(|_| ()),
        ] {
            let message = refusal.unwrap_err().to_string();
            assert!(message.starts_with("owner_") && message.ends_with(" is marked as readonly"));
        }
        let kept: (String, i64) = raw::query("SELECT owner_type, owner_id FROM ro_notes")
            .one()
            .on(db)
            .await
            .unwrap();
        assert_eq!(kept, ("Author".to_owned(), *a.id.get()));
    }
}

#[tokio::test]
async fn nested_attributes_do_not_change_a_readonly_foreign_key() {
    for db in &dbs("ro_nested").await {
        let (a, b) = (author(db, "a").await, author(db, "b").await);
        let p = post(db, &a).await;

        // Existing records keep their link and take the other values.
        let entry = PostParams::new().id(p.id).title("many");
        Graph::of(&a)
            .nested(Author::posts, entry)
            .save()
            .on(db)
            .await
            .unwrap();
        let entry = PostParams::new().id(p.id).title("one");
        Graph::of(&a)
            .nested(Author::post, entry)
            .save()
            .on(db)
            .await
            .unwrap();
        let entry = AuthorParams::new().id(a.id).name("parent");
        Graph::of(&p)
            .nested(Post::author, entry)
            .save()
            .on(db)
            .await
            .unwrap();
        let read = Post::find(p.id).on(db).await.unwrap();
        assert_eq!(
            (read.author_id, read.title.as_deref()),
            (Some(a.id), Some("one"))
        );
        let read = Author::find(a.id).on(db).await.unwrap();
        assert_eq!(read.name.as_deref(), Some("parent"));

        // An entry that names the column, a new target for a stored owner, and a destroyed parent.
        let entry = PostParams::new().id(p.id).author_id(b.id);
        refused(
            Graph::of(&a)
                .nested(Author::posts, entry)
                .save()
                .on(db)
                .await,
            "author_id",
        );
        let entry = PostParams::new().title("new");
        refused(
            Graph::of(&a)
                .nested(Author::post, entry)
                .save()
                .on(db)
                .await,
            "author_id",
        );
        let entry = AuthorParams::new().name("new");
        refused(
            Graph::of(&p)
                .nested(Post::author, entry)
                .save()
                .on(db)
                .await,
            "author_id",
        );
        let entry = AuthorParams::new().id(a.id).destroy();
        refused(
            Graph::of(&p)
                .nested(Post::author, entry)
                .save()
                .on(db)
                .await,
            "author_id",
        );
        assert_eq!(stored(db, &p).await, Some(a.id));
        assert_eq!(Post::count().on(db).await.unwrap(), 1);
        assert_eq!(Author::count().on(db).await.unwrap(), 2);

        // A new entry of a `has_many` is inserted with it.
        let entry = PostParams::new().title("new");
        Graph::of(&b)
            .nested(Author::posts, entry)
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(b.related(Author::posts).count().on(db).await.unwrap(), 1);
    }
}

/// `dependent: :nullify` is `update_all` for a `has_many` and `update_columns` for a `has_one`.
#[tokio::test]
async fn a_dependent_nullify_clears_the_key_of_a_has_many_only() {
    for db in &dbs("ro_dependent").await {
        let a = author(db, "a").await;
        let p = post(db, &a).await;
        let keeper = Keeper::find(Id::new(*a.id.get())).on(db).await.unwrap();
        keeper.destroy().on(db).await.unwrap();
        assert_eq!(stored(db, &p).await, None);

        let a = author(db, "a").await;
        let p = post(db, &a).await;
        let holder = Holder::find(Id::new(*a.id.get())).on(db).await.unwrap();
        refused(holder.destroy().on(db).await, "author_id");
        assert_eq!(stored(db, &p).await, Some(a.id));

        // Nothing to nullify.
        let a = author(db, "alone").await;
        let holder = Holder::find(Id::new(*a.id.get())).on(db).await.unwrap();
        holder.destroy().on(db).await.unwrap();
    }
}

#[tokio::test]
async fn a_readonly_counter_moves_with_update_counters_only() {
    for db in &dbs("ro_counters").await {
        let a = author(db, "a").await;
        refused(a.increment_now(Author::kept, 1).on(db).await, "kept");
        refused(a.decrement_now(Author::kept, 1).on(db).await, "kept");
        refused(
            a.increment(Author::kept, 1).unwrap().update().on(db).await,
            "kept",
        );
        let read = Author::find(a.id).on(db).await.unwrap();
        assert_eq!(read.kept, 0);
        Author::counters([a.id])
            .add(Author::kept, 3)
            .update()
            .on(db)
            .await
            .unwrap();
        let read = Author::find(a.id).on(db).await.unwrap();
        assert_eq!(read.kept, 3);
    }
}

#[tokio::test]
async fn a_readonly_updated_at_is_not_stamped() {
    for db in &dbs("ro_stamped").await {
        let s = Stamped::new()
            .set(Stamped::name, "s")
            .create()
            .on(db)
            .await
            .unwrap();
        refused(s.touch().on(db).await, "updated_at");
        refused(
            s.change().set(Stamped::name, "t").update().on(db).await,
            "updated_at",
        );
        // Through `touch` of a `belongs_to` and of a `has_one`.
        refused(
            Line::new()
                .set(Line::stamped_id, s.id)
                .create()
                .on(db)
                .await,
            "updated_at",
        );
        let columns = s.change().set(Stamped::name, "u").update_columns().on(db);
        assert_eq!(columns.await.unwrap().name.as_deref(), Some("u"));
        // `touch_all` is `update_all`.
        Stamped::filter(Stamped::id.eq(s.id))
            .change()
            .touch_all(None)
            .on(db)
            .await
            .unwrap();
    }
}
