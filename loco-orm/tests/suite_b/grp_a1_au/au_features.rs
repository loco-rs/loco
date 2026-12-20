//! Unit AU (D209): `Graph::through`, the position of a `has_one/has_many` autosave in a model's
//! callback chain, and association callbacks. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §110 is `guide_example`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Destroy, Graph, Member, Owner};

fn note_before_add(owner: Owner<'_, Post>, member: Member<'_, Reader>) -> Result<()> {
    trace(match (owner, member) {
        (Owner::New, _) => "before_add new owner",
        (_, Member::New(values)) if values.get(Reader::skimmer) == Some(true) => {
            "before_add new skimmer"
        }
        (_, Member::New(_)) => "before_add new",
        (_, Member::Stored(_)) => "before_add stored",
    });
    if owner
        .stored()
        .is_some_and(|post| post.title.as_deref() == Some("veto"))
    {
        return Err(Error::aborted::<Post>(Op::Create));
    }
    Ok(())
}

fn note_after_add(owner: Owner<'_, Post>, member: Member<'_, Reader>) -> Result<()> {
    trace(match (owner, member) {
        (Owner::New, _) => "after_add new owner",
        (_, Member::New(_)) => "after_add new",
        (_, Member::Stored(_)) => "after_add stored",
    });
    if owner
        .stored()
        .is_some_and(|post| post.title.as_deref() == Some("after veto"))
    {
        return Err(Error::aborted::<Post>(Op::Create));
    }
    Ok(())
}

fn note_before_remove(owner: Owner<'_, Post>, _: Member<'_, Reader>) -> Result<()> {
    trace("before_remove");
    if owner
        .stored()
        .is_some_and(|post| post.title.as_deref() == Some("keep"))
    {
        return Err(Error::aborted::<Post>(Op::Delete));
    }
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn note_after_remove(_: Owner<'_, Post>, _: Member<'_, Reader>) -> Result<()> {
    trace("after_remove");
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn person_added(_: Owner<'_, Post>, member: Member<'_, Person>) -> Result<()> {
    trace(match member {
        Member::New(_) => "person add new",
        Member::Stored(_) => "person add stored",
    });
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn person_removed(_: Owner<'_, Post>, _: Member<'_, Person>) -> Result<()> {
    trace("person remove");
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn tag_added(_: Owner<'_, Post>, _: Member<'_, Tag>) -> Result<()> {
    trace("tag add");
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn tag_removed(_: Owner<'_, Post>, _: Member<'_, Tag>) -> Result<()> {
    trace("tag remove");
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn audited_before_remove(_: Owner<'_, Post>, _: Member<'_, AuditedReader>) -> Result<()> {
    trace("before_remove");
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn audited_after_remove(_: Owner<'_, Post>, _: Member<'_, AuditedReader>) -> Result<()> {
    trace("after_remove");
    Ok(())
}

/// A reader whose own delete is observable: its hook logs when the row goes.
#[model(table_name = "au_readers", callbacks)]
pub struct AuditedReader {
    pub id: Id<AuditedReader>,
    pub post_id: Option<i64>,
}

impl Callbacks for AuditedReader {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _: &E) -> Result<()> {
        if op == Op::Delete {
            trace("row deleted");
        }
        Ok(())
    }
}

#[model(table_name = "au_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
}

#[model(table_name = "au_posts")]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(
    watchers: Reader,
    foreign_key = post_id,
    autosave,
    before_add = note_before_add,
    after_add = note_after_add,
    before_remove = note_before_remove,
    after_remove = note_after_remove
)]
#[has_many(people: Person, through = readers, source = person)]
#[has_many(
    audited: AuditedReader,
    foreign_key = post_id,
    before_remove = audited_before_remove,
    after_remove = audited_after_remove
)]
#[has_many(
    tracked_people: Person,
    through = readers,
    source = person,
    before_add = person_added,
    before_remove = person_removed,
    after_remove = person_removed
)]
#[has_and_belongs_to_many(
    tags: Tag,
    join_table = "au_posts_tags",
    foreign_key = "post_id",
    association_foreign_key = "tag_id",
    after_add = tag_added,
    before_remove = tag_removed,
    after_remove = tag_removed
)]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
}

#[model(table_name = "au_people")]
pub struct Person {
    pub id: Id<Person>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "au_readers")]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(person: Person, foreign_key = person_id)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
    pub person_id: Option<Id<Person>>,
    pub skimmer: Option<bool>,
}

/// A reader that is never valid: the join record's own rule.
#[model(table_name = "au_readers")]
#[belongs_to(person: Person, foreign_key = person_id)]
pub struct BadReader {
    pub id: Id<BadReader>,
    pub post_id: Option<i64>,
    pub person_id: Option<Id<Person>>,
    #[validate(presence)]
    pub skimmer: Option<bool>,
}

#[model(table_name = "au_posts")]
#[has_many(readers: BadReader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person)]
pub struct StrictPost {
    pub id: Id<StrictPost>,
    pub title: Option<String>,
}

// ---- the position of an autosave in the chain (D209) -------------------------------------------

static TRACE: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
/// One run at a time: both dialects share the trace.
static SERIAL: scratch::Serial = scratch::Serial::new("au_features_SERIAL");

fn trace(event: &'static str) {
    TRACE.lock().unwrap().push(event);
}

fn trace_taken() -> Vec<&'static str> {
    std::mem::take(&mut *TRACE.lock().unwrap())
}

/// `after_create :before_iris; has_one :iris; after_create :after_iris`, as `eye.rb`.
#[model(table_name = "au_eyes", callbacks)]
#[has_one(iris: Iris, foreign_key = eye_id, autosave)]
#[has_one(lens: Lens, foreign_key = eye_id, autosave)]
pub struct Eye {
    pub id: Id<Eye>,
    pub name: Option<String>,
}

impl Callbacks for Eye {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| {
                trace("create: before iris");
                Ok(())
            })
            .after_update(|_| {
                trace("update: before iris");
                Ok(())
            })
            .autosave(Self::iris)
            .after_create(|_| {
                trace("create: after iris");
                Ok(())
            })
            .after_update(|_| {
                trace("update: after iris");
                Ok(())
            })
            .after_save(|_| {
                trace("save");
                Ok(())
            });
    }
}

#[model(table_name = "au_irises", callbacks)]
#[belongs_to(eye: Eye, foreign_key = eye_id)]
pub struct Iris {
    pub id: Id<Iris>,
    pub eye_id: Option<Id<Eye>>,
    pub color: Option<String>,
}

impl Callbacks for Iris {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| {
                trace("iris created");
                Ok(())
            })
            .after_update(|_| {
                trace("iris updated");
                Ok(())
            });
    }
}

/// A relation of `Eye` with no marker: saved after the whole chain.
#[model(table_name = "au_lenses", callbacks)]
#[belongs_to(eye: Eye, foreign_key = eye_id)]
pub struct Lens {
    pub id: Id<Lens>,
    pub eye_id: Option<Id<Eye>>,
}

impl Callbacks for Lens {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_create(|_| {
            trace("lens created");
            Ok(())
        });
    }
}

const SQLITE_DDL: [&str; 8] = [
    "CREATE TABLE au_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE au_posts_tags (post_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE TABLE au_eyes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE au_irises (id INTEGER PRIMARY KEY AUTOINCREMENT, eye_id INTEGER, color TEXT)",
    "CREATE TABLE au_lenses (id INTEGER PRIMARY KEY AUTOINCREMENT, eye_id INTEGER)",
    "CREATE TABLE au_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)",
    "CREATE TABLE au_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE au_readers (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, person_id INTEGER, skimmer INTEGER)",
];

const POSTGRES_DDL: [&str; 16] = [
    "DROP TABLE IF EXISTS au_posts_tags",
    "DROP TABLE IF EXISTS au_tags",
    "CREATE TABLE au_tags (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE au_posts_tags (post_id bigint NOT NULL, tag_id bigint NOT NULL)",
    "DROP TABLE IF EXISTS au_lenses",
    "DROP TABLE IF EXISTS au_irises",
    "DROP TABLE IF EXISTS au_eyes",
    "CREATE TABLE au_eyes (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE au_irises (id bigserial PRIMARY KEY, eye_id bigint, color text)",
    "CREATE TABLE au_lenses (id bigserial PRIMARY KEY, eye_id bigint)",
    "DROP TABLE IF EXISTS au_readers",
    "DROP TABLE IF EXISTS au_people",
    "DROP TABLE IF EXISTS au_posts",
    "CREATE TABLE au_posts (id bigserial PRIMARY KEY, title text)",
    "CREATE TABLE au_people (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE au_readers (id bigserial PRIMARY KEY, post_id bigint, person_id bigint, skimmer boolean)",
];

/// Every statement the pool sends once [`Seen::on`] was called, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// The statements, placeholders folded to `?`, `RETURNING` and transaction control dropped.
fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .filter(|s| !s.starts_with("SAVEPOINT") && !s.starts_with("RELEASE"))
        .collect()
}

/// `post.people = [person]; post.save`: the post, the person, then the join row with both keys.
async fn guide_example(db: &Db) -> Result<Post> {
    Graph::create(Post::new().set(Post::title, "Hello"))
        .through(Post::people, Person::new().set(Person::name, "Sean"))
        .save()
        .on(db)
        .await
}

async fn names(post: &Post, db: &Db) -> Result<Vec<Option<String>>> {
    Ok(post
        .related(Post::people)
        .order(Person::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect())
}

#[allow(unused_variables)]
async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let serial = SERIAL.lock().await;
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);

    // A new owner with a new target: the post, the person, one join row with both ids.
    seen.take();
    let post = guide_example(db).await?;
    assert_eq!(
        plain(seen.take()),
        [
            "INSERT INTO \"au_posts\" (\"title\") VALUES (?)",
            "INSERT INTO \"au_people\" (\"name\") VALUES (?)",
            "INSERT INTO \"au_readers\" (\"post_id\", \"person_id\") VALUES (?, ?)",
        ]
    );
    assert_eq!(names(&post, db).await?, [Some("Sean".to_owned())]);
    let reader = Reader::query().first().on(db).await?.expect("a join row");
    assert_eq!(reader.post_id, Some(post.id));
    let sean = Person::query().first().on(db).await?.expect("a person");
    assert_eq!(reader.person_id, Some(sean.id));

    // A stored target is linked once, however often the graph is saved.
    for _ in 0..2 {
        Graph::of(&post)
            .through(Post::people, Graph::of(&sean))
            .save()
            .on(db)
            .await?;
    }
    assert_eq!(Reader::query().count().on(db).await?, 1);

    // A stored owner takes a second new target; the join row carries its own columns.
    Graph::of(&post)
        .through_with(
            Post::people,
            Person::new().set(Person::name, "Bob"),
            Reader::new().set(Reader::skimmer, true),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        names(&post, db).await?,
        [Some("Sean".to_owned()), Some("Bob".to_owned())]
    );
    assert_eq!(
        Reader::query()
            .filter(Reader::skimmer.eq(true))
            .count()
            .on(db)
            .await?,
        1
    );

    // `Destroy` unlinks and keeps the person.
    Graph::of(&post)
        .through(Post::people, Destroy(sean.clone()))
        .save()
        .on(db)
        .await?;
    assert_eq!(names(&post, db).await?, [Some("Bob".to_owned())]);
    assert_eq!(Person::query().count().on(db).await?, 2);

    // An invalid target fails the graph and nothing is written.
    let posts = Post::query().count().on(db).await?;
    let bad =
        Graph::create(Post::new().set(Post::title, "Ghost")).through(Post::people, Person::new());
    assert!(bad.validate().is_err());
    assert!(bad.save().on(db).await.is_err());
    assert_eq!(Post::query().count().on(db).await?, posts);

    // The join record's own rules count: nothing is written, the relation is `is invalid`.
    let strict = Graph::create(StrictPost::new().set(StrictPost::title, "Strict"))
        .through(StrictPost::people, Person::new().set(Person::name, "Lary"));
    let errors = strict.validate().unwrap_err();
    assert_eq!(errors.full_messages(), ["Readers is invalid"]);
    assert!(matches!(
        strict.save().on(db).await,
        Err(Error::Validation(_))
    ));
    assert_eq!(Post::query().count().on(db).await?, posts);
    assert_eq!(Person::query().count().on(db).await?, 2);

    // The autosave of `iris` runs where the chain marks it; `lens` has no marker and runs last.
    trace_taken();
    let eye = Graph::create(Eye::new().set(Eye::name, "Argus"))
        .has_one(Eye::iris, Iris::new().set(Iris::color, "honey"))
        .has_one(Eye::lens, Lens::new())
        .save()
        .on(db)
        .await?;
    assert_eq!(
        trace_taken(),
        [
            "create: before iris",
            "iris created",
            "create: after iris",
            "save",
            "lens created"
        ]
    );
    let iris = Iris::query().first().on(db).await?.expect("an iris");
    assert_eq!(iris.eye_id, Some(eye.id));

    // The same on update: the iris changes between the two callbacks.
    Graph::of(&eye)
        .has_one(
            Eye::iris,
            Graph::update(iris.change().set(Iris::color, "green")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        trace_taken(),
        [
            "update: before iris",
            "iris updated",
            "update: after iris",
            "save"
        ]
    );
    association_callbacks(db).await
}

/// `before_add`, `after_add`, `before_remove` and `after_remove` of a collection (D209).
async fn association_callbacks(db: &Db) -> Result<()> {
    trace_taken();
    // A graph: the callbacks run around the child's write, `before_add` has no row to show.
    let post = Graph::create(Post::new().set(Post::title, "calm"))
        .has_many(Post::watchers, Reader::new())
        .save()
        .on(db)
        .await?;
    // The owner is new: Rails runs both callbacks at `build`, before anything is written.
    assert_eq!(
        trace_taken(),
        ["before_add new owner", "after_add new owner"]
    );
    let reader = Reader::query()
        .order(Reader::id)
        .last()
        .on(db)
        .await?
        .expect("a reader");
    assert_eq!(reader.post_id, Some(post.id));

    // The attachments of a graph are counted before anything is saved.
    let draft = Graph::create(Post::new().set(Post::title, "calm"))
        .has_many(Post::watchers, Reader::new())
        .has_many(Post::watchers, Reader::new());
    assert_eq!(draft.attached(Post::watchers), 2);
    assert_eq!(draft.attached(Post::readers), 0);
    let through = Graph::create(Post::new().set(Post::title, "calm"))
        .through(Post::people, Person::new().set(Person::name, "Ann"));
    assert_eq!(through.attached(Post::readers), 1);
    assert_eq!(through.attached(Post::people), 1);

    // The explicit writers run them too.
    let made = post
        .assoc(Post::watchers)
        .create(Reader::new())
        .on(db)
        .await?;
    assert_eq!(trace_taken(), ["before_add new", "after_add stored"]);
    post.assoc(Post::watchers).delete(&made).on(db).await?;
    assert_eq!(trace_taken(), ["before_remove", "after_remove"]);
    post.assoc(Post::watchers).push(&reader).on(db).await?;
    assert_eq!(trace_taken(), ["before_add stored", "after_add stored"]);

    // `clear` is Rails' `delete_all`: no remove callbacks. `replace` tells them about each child.
    post.assoc(Post::watchers).clear().on(db).await?;
    assert_eq!(trace_taken(), Vec::<&str>::new());
    let again = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    post.assoc(Post::watchers).replace(&[]).on(db).await?;
    assert_eq!(trace_taken(), ["before_remove", "after_remove"]);
    post.assoc(Post::watchers)
        .replace(std::slice::from_ref(&again))
        .on(db)
        .await?;
    assert_eq!(trace_taken(), ["before_add stored", "after_add stored"]);

    // An `after_add` that fails undoes the row it follows.
    let strict = Post::new()
        .set(Post::title, "after veto")
        .create()
        .on(db)
        .await?;
    let before_rows = Reader::query().count().on(db).await?;
    let failed = strict
        .assoc(Post::watchers)
        .create(Reader::new())
        .on(db)
        .await;
    assert!(matches!(failed, Err(Error::Aborted { .. })));
    assert_eq!(Reader::query().count().on(db).await?, before_rows);
    trace_taken();

    // `Destroy` under an `autosave` relation is a remove.
    Graph::of(&post)
        .has_many(Post::watchers, Destroy(reader.clone()))
        .save()
        .on(db)
        .await?;
    assert_eq!(trace_taken(), ["before_remove", "after_remove"]);
    assert!(Reader::find(reader.id).on(db).await.is_err());

    // Several records: every `before_remove`, the deletes, then every `after_remove`.
    let a = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    let b = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    let c = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    trace_taken();
    post.assoc(Post::watchers)
        .destroy_many(&[a.clone(), b.clone()])
        .on(db)
        .await?;
    assert_eq!(
        trace_taken(),
        [
            "before_remove",
            "before_remove",
            "after_remove",
            "after_remove"
        ]
    );
    assert!(Reader::find(a.id).on(db).await.is_err());
    assert!(Reader::find(b.id).on(db).await.is_err());
    post.assoc(Post::watchers).destroy_all().on(db).await?;
    assert_eq!(trace_taken(), ["before_remove", "after_remove"]);
    assert!(Reader::find(c.id).on(db).await.is_err());
    let d = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    let e = Reader::new()
        .set(Reader::post_id, post.id)
        .create()
        .on(db)
        .await?;
    trace_taken();
    post.assoc(Post::watchers).set_ids([e.id]).on(db).await?;
    assert_eq!(trace_taken(), ["before_remove", "after_remove"]);
    assert_eq!(Reader::find(d.id).on(db).await?.post_id, None);

    // The delete happens between the callbacks: before-all, each row's delete, after-all.
    let audited_post = Post::new()
        .set(Post::title, "audited")
        .create()
        .on(db)
        .await?;
    let x = AuditedReader::new()
        .set(AuditedReader::post_id, audited_post.id.into_inner())
        .create()
        .on(db)
        .await?;
    let y = AuditedReader::new()
        .set(AuditedReader::post_id, audited_post.id.into_inner())
        .create()
        .on(db)
        .await?;
    trace_taken();
    audited_post
        .assoc(Post::audited)
        .destroy_many(&[x, y])
        .on(db)
        .await?;
    assert_eq!(
        trace_taken(),
        [
            "before_remove",
            "before_remove",
            "row deleted",
            "row deleted",
            "after_remove",
            "after_remove"
        ]
    );

    // A `before_add` reads the columns of a record that has no row yet.
    let reading = Post::new()
        .set(Post::title, "reading")
        .create()
        .on(db)
        .await?;
    trace_taken();
    reading
        .assoc(Post::watchers)
        .create(Reader::new().set(Reader::skimmer, true))
        .on(db)
        .await?;
    assert_eq!(
        trace_taken(),
        ["before_add new skimmer", "after_add stored"]
    );

    // A record attached and taken back before the save is not written.
    let kept = Reader::query().count().on(db).await?;
    let draft = Graph::create(Post::new().set(Post::title, "detached"))
        .has_many(Post::watchers, Reader::new().set(Reader::skimmer, true))
        .has_many(Post::watchers, Reader::new().set(Reader::skimmer, false))
        .detach(Post::watchers, Reader::new().set(Reader::skimmer, false));
    assert_eq!(draft.attached(Post::watchers), 1);
    trace_taken();
    let detached = draft.save().on(db).await?;
    assert_eq!(Reader::query().count().on(db).await?, kept + 1);
    // The row that survives is the one that stayed attached: `skimmer(true)`.
    let survivors = Reader::query()
        .filter(Reader::post_id.eq(detached.id))
        .all()
        .on(db)
        .await?;
    assert_eq!(survivors.len(), 1);
    assert_eq!(survivors[0].skimmer, Some(true));
    trace_taken();

    // A `before_remove` that fails leaves the rows in place.
    let keeper = Post::new().set(Post::title, "keep").create().on(db).await?;
    let held = Reader::new()
        .set(Reader::post_id, keeper.id)
        .create()
        .on(db)
        .await?;
    trace_taken();
    let refused = keeper.assoc(Post::watchers).destroy(&held).on(db).await;
    assert!(matches!(refused, Err(Error::Aborted { .. })));
    assert_eq!(trace_taken(), ["before_remove"]);
    assert_eq!(Reader::find(held.id).on(db).await?.post_id, Some(keeper.id));

    // The through and habtm writers run them too.
    let ann = Person::new()
        .set(Person::name, "Ann")
        .create()
        .on(db)
        .await?;
    let host = Post::new().set(Post::title, "host").create().on(db).await?;
    trace_taken();
    host.assoc(Post::tracked_people).push(&ann).on(db).await?;
    assert_eq!(trace_taken(), ["person add stored"]);
    host.assoc(Post::tracked_people).delete(&ann).on(db).await?;
    assert_eq!(trace_taken(), ["person remove", "person remove"]);
    assert_eq!(
        Reader::query()
            .filter(Reader::post_id.eq(host.id))
            .count()
            .on(db)
            .await?,
        0
    );
    let tag = Tag::new().set(Tag::name, "red").create().on(db).await?;
    host.assoc(Post::tags).push(&tag).on(db).await?;
    assert_eq!(trace_taken(), ["tag add"]);
    host.assoc(Post::tags).delete(&tag).on(db).await?;
    assert_eq!(trace_taken(), ["tag remove", "tag remove"]);
    host.assoc(Post::tags).push(&tag).on(db).await?;
    host.assoc(Post::tags).clear().on(db).await?;
    assert_eq!(trace_taken(), ["tag add"]);
    host.assoc(Post::tags)
        .replace(std::slice::from_ref(&tag))
        .on(db)
        .await?;
    assert_eq!(trace_taken(), ["tag add"]);
    host.assoc(Post::tags).replace(&[]).on(db).await?;
    assert_eq!(trace_taken(), ["tag remove", "tag remove"]);

    // A `before_add` that fails aborts the add: no row is written.
    let vetoing = Post::new().set(Post::title, "veto").create().on(db).await?;
    let before = Reader::query().count().on(db).await?;
    let vetoed = Graph::of(&vetoing)
        .has_many(Post::watchers, Reader::new())
        .save()
        .on(db)
        .await;
    assert!(matches!(vetoed, Err(Error::Aborted { .. })));
    assert_eq!(trace_taken(), ["before_add new"]);
    assert_eq!(Reader::query().count().on(db).await?, before);
    Ok(())
}

/// The checks are one long async fn, whose future is larger than a test thread's default stack
/// in a debug build (D771): run each on a thread with room for it.
fn on_big_stack<F, Fut>(make: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<()>>,
{
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(make())
        })
        .expect("thread")
        .join()
        .expect("the checks panicked")
}

#[test]
fn sqlite() -> Result<()> {
    on_big_stack(|| async {
        let db = Db::connect("sqlite::memory:").await?;
        Box::pin(every_check(&db, &SQLITE_DDL)).await
    })
}

#[test]
fn postgres() -> Result<()> {
    on_big_stack(postgres_run)
}

async fn postgres_run() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("au_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    for statement in [
        "DROP TABLE au_posts_tags",
        "DROP TABLE au_tags",
        "DROP TABLE au_lenses",
        "DROP TABLE au_irises",
        "DROP TABLE au_eyes",
        "DROP TABLE au_readers",
        "DROP TABLE au_people",
        "DROP TABLE au_posts",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
