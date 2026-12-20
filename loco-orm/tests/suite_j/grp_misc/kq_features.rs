//! `query_constraints` (unit KQ, D251): `#[model(query_constraints = (a, b))]`, SPEC §2.2. A row is
//! addressed for `update`, `reload`, `delete` by those columns instead of its key; a constraint
//! field may be nullable (`IS NULL`), the key stays what `find` and relations use. SQLite always,
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §139 is `guide_query_constraints`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

/// Rails `ClothingItem` (`query_constraints :clothing_type, :color`): keyed by `id`, addressed by
/// the two columns.
#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "kq_clothing", query_constraints = (clothing_type, color))]
pub struct Clothing {
    pub id: i64,
    pub clothing_type: String,
    pub color: String,
    pub size: Option<String>,
    pub description: Option<String>,
}

/// Rails `Sharded::Comment` (`query_constraints :blog_id, :id`): `blog_id` is nullable, so a
/// comment taken off its blog is still addressed (`blog_id IS NULL AND id = ?`).
#[model(table_name = "kq_comments", query_constraints = (blog_id, id))]
pub struct Comment {
    pub id: i64,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
}

/// A composite key with a nullable component (`Sharded::Comment`: `blog_id` is NULL once the comment
/// is taken off its blog). The table's own key is `id`; the model is addressed by `(blog_id, id)`.
#[model(table_name = "kq_posts", primary_key = (blog_id, id))]
pub struct Post {
    pub blog_id: Option<i32>,
    #[column(default)]
    pub id: i64,
    pub body: Option<String>,
}

const SQLITE_DDL: [&str; 18] = [
    "CREATE TABLE kq_folders (folder_no INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL)",
    "CREATE TABLE kq_folder_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, folder_id INTEGER NOT NULL)",
    "CREATE TABLE kq_threads (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL)",
    "CREATE TABLE kq_replies (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL, thread_id INTEGER NOT NULL)",
    "CREATE TABLE kq_posts2 (blog_id INTEGER NOT NULL, id INTEGER NOT NULL, PRIMARY KEY (blog_id, id))",
    "CREATE TABLE kq_remarks2 (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, post_id INTEGER, body TEXT)",
    "CREATE TABLE kq_writers (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE kq_articles (id INTEGER PRIMARY KEY AUTOINCREMENT, writer_id INTEGER NOT NULL)",
    "CREATE TABLE kq_remarks (id INTEGER PRIMARY KEY AUTOINCREMENT, article_id INTEGER NOT NULL)",
    "CREATE TABLE kq_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE kq_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, body TEXT)",
    "CREATE TABLE kq_clothing (id INTEGER PRIMARY KEY AUTOINCREMENT, clothing_type TEXT NOT NULL, color TEXT NOT NULL, size TEXT, description TEXT)",
    "CREATE TABLE kq_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
    "CREATE TABLE kq_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
    "CREATE TABLE kq_bins (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT)",
    "CREATE TABLE kq_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, bin_code TEXT, kind TEXT NOT NULL)",
    "CREATE TABLE kq_pallets (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE kq_marks (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_type TEXT NOT NULL, owner_id INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 36] = [
    "DROP TABLE IF EXISTS kq_folders",
    "DROP TABLE IF EXISTS kq_folder_items",
    "CREATE TABLE kq_folders (folder_no bigserial PRIMARY KEY, shop_id integer NOT NULL)",
    "CREATE TABLE kq_folder_items (id bigserial PRIMARY KEY, shop_id integer NOT NULL, folder_id bigint NOT NULL)",
    "DROP TABLE IF EXISTS kq_threads",
    "DROP TABLE IF EXISTS kq_replies",
    "DROP TABLE IF EXISTS kq_posts2",
    "DROP TABLE IF EXISTS kq_remarks2",
    "CREATE TABLE kq_threads (id bigserial PRIMARY KEY, blog_id integer NOT NULL)",
    "CREATE TABLE kq_replies (id bigserial PRIMARY KEY, blog_id integer NOT NULL, thread_id bigint NOT NULL)",
    "CREATE TABLE kq_posts2 (blog_id integer NOT NULL, id bigint NOT NULL, PRIMARY KEY (blog_id, id))",
    "CREATE TABLE kq_remarks2 (id bigserial PRIMARY KEY, blog_id integer, post_id bigint, body text)",
    "DROP TABLE IF EXISTS kq_writers",
    "DROP TABLE IF EXISTS kq_articles",
    "DROP TABLE IF EXISTS kq_remarks",
    "CREATE TABLE kq_writers (id bigserial PRIMARY KEY)",
    "CREATE TABLE kq_articles (id bigserial PRIMARY KEY, writer_id bigint NOT NULL)",
    "CREATE TABLE kq_remarks (id bigserial PRIMARY KEY, article_id bigint NOT NULL)",
    "DROP TABLE IF EXISTS kq_authors",
    "DROP TABLE IF EXISTS kq_notes",
    "CREATE TABLE kq_authors (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE kq_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL, body text)",
    "DROP TABLE IF EXISTS kq_clothing",
    "DROP TABLE IF EXISTS kq_comments",
    "DROP TABLE IF EXISTS kq_posts",
    "CREATE TABLE kq_clothing (id bigserial PRIMARY KEY, clothing_type text NOT NULL, color text NOT NULL, size text, description text)",
    "CREATE TABLE kq_comments (id bigserial PRIMARY KEY, blog_id integer, body text)",
    "CREATE TABLE kq_posts (id bigserial PRIMARY KEY, blog_id integer, body text)",
    "DROP TABLE IF EXISTS kq_bins",
    "DROP TABLE IF EXISTS kq_parts",
    "DROP TABLE IF EXISTS kq_pallets",
    "DROP TABLE IF EXISTS kq_marks",
    "CREATE TABLE kq_bins (id bigserial PRIMARY KEY, code text)",
    "CREATE TABLE kq_parts (id bigserial PRIMARY KEY, bin_code text, kind text NOT NULL)",
    "CREATE TABLE kq_pallets (id bigserial PRIMARY KEY)",
    "CREATE TABLE kq_marks (id bigserial PRIMARY KEY, owner_type text NOT NULL, owner_id bigint NOT NULL)",
];

/// The statements the block sent, in order.
async fn sent<T>(
    log: &Arc<Mutex<Vec<String>>>,
    block: impl std::future::IntoFuture<Output = Result<T>>,
) -> Result<(T, Vec<String>)> {
    log.lock().unwrap().clear();
    let value = block.await?;
    Ok((value, log.lock().unwrap().clone()))
}

/// The row address is the declared columns, in the order declared, on `update`, `reload` and
/// `delete`; the key (`id`) is not in the `WHERE`.
async fn guide_query_constraints(db: &Db, dialect: Dialect) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let ph = |n: usize| {
        if dialect == Dialect::Sqlite {
            "?".to_owned()
        } else {
            format!("${n}")
        }
    };
    let both = |first: usize| {
        format!(
            r#""kq_clothing"."clothing_type" = {} AND "kq_clothing"."color" = {}"#,
            ph(first),
            ph(first + 1)
        )
    };
    let shirt = Clothing::new()
        .set(Clothing::clothing_type, "shirt")
        .set(Clothing::color, "green")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Clothing::query_constraints_list(),
        Some(&["clothing_type", "color"][..])
    );

    let select = r#"SELECT "kq_clothing"."id", "kq_clothing"."clothing_type", "kq_clothing"."color", "kq_clothing"."size", "kq_clothing"."description" FROM "kq_clothing""#;
    let (_, reload) = sent(&log, shirt.reload().on(db)).await?;
    assert_eq!(
        reload,
        [format!("{select} WHERE {} LIMIT {}", both(1), ph(3))]
    );

    // `find` reads the key, not the constraints.
    let (_, find) = sent(&log, Clothing::find(shirt.id).on(db)).await?;
    assert_eq!(
        find,
        [format!(
            r#"{select} WHERE "kq_clothing"."id" = {} LIMIT {}"#,
            ph(1),
            ph(2)
        )]
    );

    let (lovely, update) = sent(
        &log,
        shirt
            .clone()
            .change()
            .set(Clothing::description, "Lovely green t-shirt")
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(
        update,
        [format!(
            r#"UPDATE "kq_clothing" SET "description" = {} WHERE {}"#,
            ph(1),
            both(2)
        )]
    );

    // A constraint column changes: SET names the new value, WHERE the one the record was read with.
    let (blue, moved) = sent(
        &log,
        lovely
            .clone()
            .change()
            .set(Clothing::color, "blue")
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(blue.color, "blue");
    assert_eq!(
        moved,
        [format!(
            r#"UPDATE "kq_clothing" SET "color" = {} WHERE {}"#,
            ph(1),
            both(2)
        )]
    );
    assert_eq!(Clothing::find(shirt.id).on(db).await?.color, "blue");

    let ((), delete) = sent(&log, blue.destroy().on(db)).await?;
    assert_eq!(
        delete,
        [format!(r#"DELETE FROM "kq_clothing" WHERE {}"#, both(1))]
    );
    assert_eq!(Clothing::query().count().on(db).await?, 0);
    Ok(())
}

/// A nullable constraint column is matched with `IS NULL`: a comment off its blog is still found
/// again, updated and deleted by its address.
async fn guide_nullable_constraint(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let comment = Comment::new()
        .set(Comment::blog_id, Some(7))
        .set(Comment::body, "Great")
        .create()
        .on(db)
        .await?;
    assert_eq!(comment.blog_id, Some(7));

    // Taken off its blog: the write addresses the row by the blog it had.
    let (orphan, off) = sent(
        &log,
        comment
            .clone()
            .change()
            .set(Comment::blog_id, None)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(orphan.blog_id, None);
    assert!(off[0].contains(r#""kq_comments"."blog_id" = "#), "{off:?}");

    // The record now holds NULL: reload, update and delete use `IS NULL`.
    let (read, reload) = sent(&log, orphan.reload().on(db)).await?;
    assert_eq!(read, orphan);
    assert!(
        reload[0].contains(r#""kq_comments"."blog_id" IS NULL AND "kq_comments"."id" = "#),
        "{reload:?}"
    );
    let (renamed, update) = sent(
        &log,
        orphan
            .change()
            .set(Comment::body, "Still great")
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(renamed.body.as_deref(), Some("Still great"));
    assert!(
        update[0].contains(r#"WHERE "kq_comments"."blog_id" IS NULL AND "kq_comments"."id" = "#),
        "{update:?}"
    );
    assert_eq!(
        Comment::find(comment.id).on(db).await?.body.as_deref(),
        Some("Still great")
    );
    let ((), delete) = sent(&log, renamed.destroy().on(db)).await?;
    assert!(
        delete[0].contains(r#""kq_comments"."blog_id" IS NULL"#),
        "{delete:?}"
    );
    assert_eq!(Comment::query().count().on(db).await?, 0);
    Ok(())
}

/// A relation read from a create shape (Rails `Cpk::Book.new(id: [1, 10]).chapters`): the values the
/// shape holds name the rows; a column the shape does not set reaches nothing.
#[model(table_name = "kq_authors")]
#[has_many(notes: Note, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<String>,
}

#[model(table_name = "kq_notes")]
#[belongs_to(author: Author)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Author>,
    pub body: Option<String>,
}

/// A `disable_joins` through, read from a draft: one statement per link, no join.
#[model(table_name = "kq_writers")]
#[has_many(articles: Article, foreign_key = writer_id)]
#[has_many(remarks: Remark, through = articles, source = remarks, disable_joins)]
#[has_one(newest_article: Article, foreign_key = writer_id, scope = |q| q.order(Article::id.desc()))]
#[has_one(first_remark: Remark, through = newest_article, source = remarks)]
pub struct Writer {
    pub id: Id<Writer>,
}

#[model(table_name = "kq_articles")]
#[has_many(remarks: Remark, foreign_key = article_id)]
pub struct Article {
    pub id: Id<Article>,
    pub writer_id: Id<Writer>,
}

#[model(table_name = "kq_remarks")]
pub struct Remark {
    pub id: Id<Remark>,
    pub article_id: Id<Article>,
}

/// A foreign key derived from `query_constraints` (Rails `derive_fk_query_constraints`): the key's place
/// takes `<owner>_id` and the other constraint column keeps its name on the target.
#[model(table_name = "kq_threads", query_constraints = (blog_id, id))]
#[has_many(replies: Reply)]
pub struct Thread {
    pub id: Id<Thread>,
    pub blog_id: i32,
}

#[model(table_name = "kq_replies")]
pub struct Reply {
    pub id: Id<Reply>,
    pub blog_id: i32,
    pub thread_id: Id<Thread>,
}

/// The same derivation over a key that is not called `id`: Rails names the foreign key
/// `model_name.foreign_key`, so the target's column is `folder_id`, not `folder_folder_no`.
#[model(table_name = "kq_folders", query_constraints = (shop_id, folder_no))]
#[has_many(items: FolderItem)]
pub struct Folder {
    #[primary_key]
    #[column(default)]
    pub folder_no: i64,
    pub shop_id: i32,
}

#[model(table_name = "kq_folder_items")]
pub struct FolderItem {
    pub id: Id<FolderItem>,
    pub shop_id: i32,
    pub folder_id: i64,
}

/// Guard rows of `Changes::cascade`: an owner whose link is its nullable `code`, children that are
/// plain, scoped (`kind = 'keep'`) and polymorphic (`Mark` belongs to a `Bin` or a `Pallet`).
#[model(table_name = "kq_bins")]
#[has_many(parts: Part, foreign_key = bin_code, primary_key = code)]
#[has_many(kept_parts: Part, foreign_key = bin_code, primary_key = code,
    scope = |q| q.filter(Part::kind.eq("keep")))]
#[has_many(marks: Mark, as = owner)]
pub struct Bin {
    pub id: Id<Bin>,
    pub code: Option<String>,
}

#[model(table_name = "kq_parts")]
pub struct Part {
    pub id: Id<Part>,
    pub bin_code: Option<String>,
    pub kind: String,
}

#[model(table_name = "kq_pallets")]
#[has_many(marks: Mark, as = owner)]
pub struct Pallet {
    pub id: Id<Pallet>,
}

#[model(table_name = "kq_marks")]
pub struct Mark {
    pub id: Id<Mark>,
    #[polymorphic(Bin, Pallet)]
    pub owner: Owner,
}

/// A `belongs_to` over a composite key whose foreign key is nullable, for `.set(belongs_to, &record)`.
#[model(table_name = "kq_posts2", primary_key = (blog_id, id))]
pub struct Post2 {
    pub blog_id: i32,
    pub id: i64,
}

#[model(table_name = "kq_remarks2")]
#[belongs_to(post: Post2, foreign_key = (blog_id, post_id))]
pub struct Remark2 {
    pub id: Id<Remark2>,
    pub blog_id: Option<i32>,
    pub post_id: Option<i64>,
    pub body: Option<String>,
}

/// A nullable key component: the key is `(Option<i32>, i64)`, a NULL component is `IS NULL` in
/// `find`, `reload`, `update`, `delete` and a key list, and a row with one is read back.
async fn guide_nullable_key(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let orphan = Post::new().set(Post::body, "Alone").create().on(db).await?;
    assert_eq!(orphan.blog_id, None);
    let homed = Post::new()
        .set(Post::blog_id, Some(3))
        .set(Post::body, "Home")
        .create()
        .on(db)
        .await?;
    assert_eq!(orphan.key().0, (None, orphan.id));
    assert_eq!(homed.key().0, (Some(3), homed.id));

    let (found, find) = sent(&log, Post::find((None, orphan.id)).on(db)).await?;
    assert_eq!(found, orphan);
    assert!(
        find[0].contains(r#"WHERE "kq_posts"."blog_id" IS NULL AND "kq_posts"."id" = "#),
        "{find:?}"
    );
    // A key that names the wrong half is no row, as no NULL component equals a value.
    assert!(Post::find((Some(3), orphan.id)).on(db).await.is_err());
    let many = Post::find_many([(None, orphan.id), (Some(3), homed.id)])
        .on(db)
        .await?;
    assert_eq!(many, [orphan.clone(), homed.clone()]);
    assert!(Post::query().contains((None, orphan.id)).on(db).await?);

    let (moved, update) = sent(
        &log,
        orphan
            .clone()
            .change()
            .set(Post::body, "Still alone")
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(moved.body.as_deref(), Some("Still alone"));
    assert!(
        update[0].contains(r#"WHERE "kq_posts"."blog_id" IS NULL AND "kq_posts"."id" = "#),
        "{update:?}"
    );
    assert_eq!(moved.reload().on(db).await?, moved);
    moved.destroy().on(db).await?;
    assert_eq!(Post::query().count().on(db).await?, 1);
    Ok(())
}

/// `Author::new().id(..).related(Author::notes)` reads the notes of the author with that id without
/// saving anything; without the id it reaches nothing, and a note's draft reads its author by the
/// foreign key it holds.
async fn guide_draft_reads(db: &Db) -> Result<()> {
    let author = Author::new()
        .set(Author::name, "Ada")
        .create()
        .on(db)
        .await?;
    let note = Note::new()
        .set(Note::author_id, author.id)
        .set(Note::body, "hello")
        .create()
        .on(db)
        .await?;
    let by_key = Author::new()
        .set(Author::id, author.id)
        .related(Author::notes)
        .all()
        .on(db)
        .await?;
    assert_eq!(by_key, std::slice::from_ref(&note));
    let none = Author::new().related(Author::notes).all().on(db).await?;
    assert_eq!(none, Vec::<Note>::new());
    let wrote = Author::query().count().on(db).await?;
    assert_eq!(wrote, 1);
    let owner = Note::new()
        .set(Note::author_id, author.id)
        .related(Note::author)
        .first()
        .on(db)
        .await?;
    assert_eq!(owner, Some(author));
    Ok(())
}

/// A `has_one` through whose source is a `has_many` reads the first row (Rails
/// `has_one :recent_response, through: :recent_post, source: :comments`): a read, a preload.
async fn guide_has_one_through_many(db: &Db) -> Result<()> {
    let writer = Writer::new().create().on(db).await?;
    let bare = Writer::new().create().on(db).await?;
    let article = Article::new()
        .set(Article::writer_id, writer.id)
        .create()
        .on(db)
        .await?;
    let first = Remark::new()
        .set(Remark::article_id, article.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, article.id)
        .create()
        .on(db)
        .await?;
    // A second article of the same writer: `newest_article` is one row and its remark is the
    // first of that article, so a plain read of every remark would answer another row.
    let newer = Article::new()
        .set(Article::writer_id, writer.id)
        .create()
        .on(db)
        .await?;
    let newest_first = Remark::new()
        .set(Remark::article_id, newer.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, newer.id)
        .create()
        .on(db)
        .await?;
    let read = writer.related(Writer::first_remark).first().on(db).await?;
    assert_eq!(read, Some(newest_first.clone()));
    assert_ne!(read, Some(first.clone()));
    assert_eq!(
        bare.related(Writer::first_remark).first().on(db).await?,
        None
    );
    // Two more writers with two articles each. The first one's remarks are inserted newest article
    // first (key order agrees with `newest_article`), the second one's oldest article first (key order
    // disagrees), so neither a plain key-ordered read nor a read of every article's remarks answers both.
    let fwd = Writer::new().create().on(db).await?;
    let fwd_old = Article::new()
        .set(Article::writer_id, fwd.id)
        .create()
        .on(db)
        .await?;
    let fwd_new = Article::new()
        .set(Article::writer_id, fwd.id)
        .create()
        .on(db)
        .await?;
    let rev = Writer::new().create().on(db).await?;
    let rev_old = Article::new()
        .set(Article::writer_id, rev.id)
        .create()
        .on(db)
        .await?;
    let rev_new = Article::new()
        .set(Article::writer_id, rev.id)
        .create()
        .on(db)
        .await?;
    let fwd_first = Remark::new()
        .set(Remark::article_id, fwd_new.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, fwd_new.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, fwd_old.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, rev_old.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, rev_old.id)
        .create()
        .on(db)
        .await?;
    let rev_first = Remark::new()
        .set(Remark::article_id, rev_new.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, rev_new.id)
        .create()
        .on(db)
        .await?;
    // The newest article has no remark at all: a preload goes link by link (Rails' preloader), so the
    // older article's remarks are not an answer (a single read joins every article and does reach them).
    let hollow = Writer::new().create().on(db).await?;
    let hollow_old = Article::new()
        .set(Article::writer_id, hollow.id)
        .create()
        .on(db)
        .await?;
    Article::new()
        .set(Article::writer_id, hollow.id)
        .create()
        .on(db)
        .await?;
    Remark::new()
        .set(Remark::article_id, hollow_old.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        fwd.related(Writer::first_remark).first().on(db).await?,
        Some(fwd_first.clone())
    );
    assert_eq!(
        rev.related(Writer::first_remark).first().on(db).await?,
        Some(rev_first.clone())
    );
    let loaded = Writer::query()
        .includes(Writer::first_remark)
        .preload_onto(vec![
            writer.clone(),
            bare.clone(),
            fwd.clone(),
            rev.clone(),
            hollow.clone(),
        ])
        .on(db)
        .await?;
    assert_eq!(loaded.len(), 5);
    assert_eq!(loaded[0].first_remark(), Some(&newest_first));
    assert_eq!(loaded[1].first_remark(), None);
    assert_eq!(loaded[2].first_remark(), Some(&fwd_first));
    assert_eq!(loaded[3].first_remark(), Some(&rev_first));
    assert_eq!(loaded[4].first_remark(), None);
    Ok(())
}

/// A draft reads a `disable_joins` relation as a record does.
async fn guide_draft_disable_joins(db: &Db) -> Result<()> {
    let writer = Writer::new().create().on(db).await?;
    let article = Article::new()
        .set(Article::writer_id, writer.id)
        .create()
        .on(db)
        .await?;
    let remark = Remark::new()
        .set(Remark::article_id, article.id)
        .create()
        .on(db)
        .await?;
    let held = Writer::new()
        .set(Writer::id, writer.id)
        .related(Writer::remarks)
        .all()
        .on(db)
        .await?;
    assert_eq!(held, [remark]);
    let none = Writer::new().related(Writer::remarks).all().on(db).await?;
    assert_eq!(none, Vec::<Remark>::new());
    Ok(())
}

/// The derived link: `blog_id` and `thread_id` both name the owner, so a reply of another blog with the
/// same thread id is not the thread's.
async fn guide_derived_fk(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let thread = Thread::new()
        .set(Thread::blog_id, 1)
        .create()
        .on(db)
        .await?;
    let other = Thread::new()
        .set(Thread::blog_id, 2)
        .create()
        .on(db)
        .await?;
    let mine = Reply::new()
        .set(Reply::blog_id, 1)
        .set(Reply::thread_id, thread.id)
        .create()
        .on(db)
        .await?;
    Reply::new()
        .set(Reply::blog_id, 2)
        .set(Reply::thread_id, thread.id)
        .create()
        .on(db)
        .await?;
    let theirs = Reply::new()
        .set(Reply::blog_id, 2)
        .set(Reply::thread_id, other.id)
        .create()
        .on(db)
        .await?;
    let (held, sql) = sent(&log, thread.related(Thread::replies).all().on(db)).await?;
    assert_eq!(held, [mine]);
    assert!(
        sql[0].contains(r#""kq_replies"."blog_id" = "#)
            && sql[0].contains(r#""kq_replies"."thread_id" = "#),
        "{sql:?}"
    );
    assert_eq!(other.related(Thread::replies).all().on(db).await?, [theirs]);
    Ok(())
}

/// The derived name with a key that is not `id`: `folder_id` plus the other constraint column, and
/// the link reads the owner's `(shop_id, folder_no)`.
async fn guide_derived_fk_named_key(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let folder = Folder::new()
        .set(Folder::shop_id, 1)
        .create()
        .on(db)
        .await?;
    let other = Folder::new()
        .set(Folder::shop_id, 2)
        .create()
        .on(db)
        .await?;
    let mine = FolderItem::new()
        .set(FolderItem::shop_id, 1)
        .set(FolderItem::folder_id, folder.folder_no)
        .create()
        .on(db)
        .await?;
    FolderItem::new()
        .set(FolderItem::shop_id, 2)
        .set(FolderItem::folder_id, folder.folder_no)
        .create()
        .on(db)
        .await?;
    let theirs = FolderItem::new()
        .set(FolderItem::shop_id, 2)
        .set(FolderItem::folder_id, other.folder_no)
        .create()
        .on(db)
        .await?;
    let (held, sql) = sent(&log, folder.related(Folder::items).all().on(db)).await?;
    assert_eq!(held, [mine]);
    assert!(
        sql[0].contains(r#""kq_folder_items"."shop_id" = "#)
            && sql[0].contains(r#""kq_folder_items"."folder_id" = "#)
            && !sql[0].contains("folder_folder_no"),
        "{sql:?}"
    );
    assert_eq!(other.related(Folder::items).all().on(db).await?, [theirs]);
    Ok(())
}

/// `Changes::cascade`: a key change on the owner rewrites the child's link columns in the same
/// save, one statement per cascaded relation, and only when a linked column moved.
async fn guide_cascade_key_change(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let folder = Folder::new()
        .set(Folder::shop_id, 1)
        .create()
        .on(db)
        .await?;
    let item = FolderItem::new()
        .set(FolderItem::shop_id, 1)
        .set(FolderItem::folder_id, folder.folder_no)
        .create()
        .on(db)
        .await?;
    let other = Folder::new()
        .set(Folder::shop_id, 1)
        .create()
        .on(db)
        .await?;
    let stranger = FolderItem::new()
        .set(FolderItem::shop_id, 1)
        .set(FolderItem::folder_id, other.folder_no)
        .create()
        .on(db)
        .await?;
    // A column outside the link: no statement for the child.
    let (renamed, quiet) = sent(
        &log,
        folder
            .clone()
            .change()
            .set(Folder::shop_id, 1)
            .cascade(Folder::items)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(quiet.len(), 0, "{quiet:?}");
    assert_eq!(renamed.shop_id, 1);
    let (moved, sql) = sent(
        &log,
        renamed
            .change()
            .set(Folder::shop_id, 3)
            .cascade(Folder::items)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(moved.shop_id, 3);
    assert_eq!(sql.len(), 2, "{sql:?}");
    assert!(
        sql[1].starts_with(r#"UPDATE "kq_folder_items" SET "shop_id" = "#)
            && sql[1].contains(r#"WHERE "kq_folder_items"."shop_id" = "#)
            && sql[1].contains(r#""kq_folder_items"."folder_id" = "#),
        "{sql:?}"
    );
    let reread = FolderItem::find(item.id).on(db).await?;
    assert_eq!((reread.shop_id, reread.folder_id), (3, folder.folder_no));
    let untouched = FolderItem::find(stranger.id).on(db).await?;
    assert_eq!(
        (untouched.shop_id, untouched.folder_id),
        (1, other.folder_no)
    );
    Ok(())
}

/// The guards of `cascade`: a NULL old key matches no row (zero statements), a polymorphic link
/// keeps the other type's rows, a scoped link keeps the rows its scope excludes.
async fn guide_cascade_guards(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    // NULL old key: the orphan (bin_code IS NULL) is not carried to the new code.
    let nameless = Bin::new().create().on(db).await?;
    let orphan = Part::new().set(Part::kind, "keep").create().on(db).await?;
    let (coded, sql) = sent(
        &log,
        nameless
            .change()
            .set(Bin::code, "A")
            .cascade(Bin::parts)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert_eq!(coded.code, Some("A".to_owned()));
    assert_eq!(Part::find(orphan.id).on(db).await?.bin_code, None);
    // Scoped link: only the `keep` child follows the code.
    let kept = Part::new()
        .set(Part::bin_code, "A")
        .set(Part::kind, "keep")
        .create()
        .on(db)
        .await?;
    let dropped = Part::new()
        .set(Part::bin_code, "A")
        .set(Part::kind, "drop")
        .create()
        .on(db)
        .await?;
    let (moved, _) = sent(
        &log,
        coded
            .change()
            .set(Bin::code, "B")
            .cascade(Bin::kept_parts)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(moved.code, Some("B".to_owned()));
    assert_eq!(
        Part::find(kept.id).on(db).await?.bin_code,
        Some("B".to_owned())
    );
    assert_eq!(
        Part::find(dropped.id).on(db).await?.bin_code,
        Some("A".to_owned())
    );
    // Polymorphic link: a pallet's mark with the same id stays.
    let bin = Bin::new().set(Bin::code, "P").create().on(db).await?;
    let pallet = Pallet::new()
        .set(Pallet::id, Id::new(*bin.id.get()))
        .create()
        .on(db)
        .await?;
    assert_eq!(bin.id.get(), pallet.id.get());
    let own = Mark::new()
        .set(Mark::owner, Owner::from(bin.id))
        .create()
        .on(db)
        .await?;
    let foreign = Mark::new()
        .set(Mark::owner, Owner::from(pallet.id))
        .create()
        .on(db)
        .await?;
    let (rekeyed, _) = sent(
        &log,
        bin.change()
            .rekey(Id::new(40))
            .cascade(Bin::marks)
            .update()
            .on(db),
    )
    .await?;
    assert_eq!(*rekeyed.id.get(), 40);
    assert_eq!(
        Mark::find(own.id).on(db).await?.owner,
        Owner::from(rekeyed.id)
    );
    assert_eq!(
        Mark::find(foreign.id).on(db).await?.owner,
        Owner::from(pallet.id)
    );
    Ok(())
}

/// `.set(belongs_to, &record)` on a composite, nullable foreign key; a held column is overwritten.
async fn guide_draft_set(db: &Db) -> Result<()> {
    let post = Post2::new()
        .set(Post2::blog_id, 4)
        .set(Post2::id, 9)
        .create()
        .on(db)
        .await?;
    let remark = Remark2::new()
        .set(Remark2::blog_id, Some(1))
        .set(Remark2::body, "x")
        .set(Remark2::post, &post)
        .create()
        .on(db)
        .await?;
    assert_eq!((remark.blog_id, remark.post_id), (Some(4), Some(9)));
    assert_eq!(
        remark.related(Remark2::post).first().on(db).await?,
        Some(post)
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_query_constraints(db, dialect).await?;
    guide_nullable_constraint(db).await?;
    guide_nullable_key(db).await?;
    guide_draft_reads(db).await?;
    guide_draft_disable_joins(db).await?;
    guide_has_one_through_many(db).await?;
    guide_derived_fk(db).await?;
    guide_derived_fk_named_key(db).await?;
    guide_draft_set(db).await?;
    guide_cascade_key_change(db).await?;
    guide_cascade_guards(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("kq_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    raw::execute("DROP TABLE kq_clothing").run().on(&db).await?;
    raw::execute("DROP TABLE kq_comments").run().on(&db).await?;
    raw::execute("DROP TABLE kq_posts").run().on(&db).await?;
    raw::execute("DROP TABLE kq_authors").run().on(&db).await?;
    for t in ["kq_threads", "kq_replies", "kq_posts2", "kq_remarks2"] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await?;
    }
    raw::execute("DROP TABLE kq_writers").run().on(&db).await?;
    raw::execute("DROP TABLE kq_articles").run().on(&db).await?;
    raw::execute("DROP TABLE kq_remarks").run().on(&db).await?;
    raw::execute("DROP TABLE kq_notes").run().on(&db).await?;
    raw::execute("DROP TABLE kq_folders").run().on(&db).await?;
    raw::execute("DROP TABLE kq_folder_items")
        .run()
        .on(&db)
        .await?;
    for t in ["kq_bins", "kq_parts", "kq_pallets", "kq_marks"] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
