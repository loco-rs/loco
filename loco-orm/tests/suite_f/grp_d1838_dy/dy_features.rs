//! Unit DY (D240): dirty-tracking remainders (`rekey`, cloneable changesets, create-shape
//! changes, association changes, `touch_saved`) and the small query features. Behaviour runs on
//! SQLite always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §131.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, LikePattern};

/// `Person`: a lock version, a name, no timestamps.
#[model(table_name = "dy_people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    #[lock_version]
    pub lock_version: i32,
}

/// `Parent`: a plain target.
#[model(table_name = "dy_parents")]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

/// `Node`: `belongs_to :parent`.
#[model(table_name = "dy_nodes")]
#[belongs_to(parent: Parent, foreign_key = parent_id)]
pub struct Node {
    pub id: Id<Node>,
    pub parent_id: Option<Id<Parent>>,
    pub name: String,
}

/// `Cpk::Book`: a composite key `(author_id, id)`.
#[model(table_name = "dy_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i32,
    pub id: i32,
    pub title: String,
}

/// `serialize :content, coder: JSON` over a `text` column: a typed document in plain text.
#[model(table_name = "dy_documents")]
pub struct Document {
    pub id: Id<Document>,
    pub content: Option<Json<std::collections::BTreeMap<String, String>>>,
}

/// `Reply`: `validates_uniqueness_of :content, scope: :title`.
#[model(table_name = "dy_replies")]
pub struct Reply {
    pub id: Id<Reply>,
    pub title: Option<String>,
    #[validate(uniqueness(scope = title))]
    pub content: Option<String>,
}

/// `Topic`: a title and a timestamp pair.
#[model(table_name = "dy_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[lock_version]
    pub lock_version: i32,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE dy_people (id INTEGER PRIMARY KEY AUTOINCREMENT, first_name TEXT NOT NULL, lock_version INTEGER NOT NULL DEFAULT 0)",
            "CREATE TABLE dy_parents (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE dy_nodes (id INTEGER PRIMARY KEY AUTOINCREMENT, parent_id INTEGER, name TEXT NOT NULL)",
            "CREATE TABLE dy_books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, title TEXT NOT NULL, PRIMARY KEY (author_id, id))",
            "CREATE TABLE dy_documents (id INTEGER PRIMARY KEY AUTOINCREMENT, content TEXT)",
            "CREATE TABLE dy_replies (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, content TEXT)",
            "CREATE TABLE dy_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00', lock_version INTEGER NOT NULL DEFAULT 0)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE dy_people (id bigserial PRIMARY KEY, first_name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)",
            "CREATE TABLE dy_parents (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE dy_nodes (id bigserial PRIMARY KEY, parent_id bigint, name text NOT NULL)",
            "CREATE TABLE dy_books (author_id integer NOT NULL, id integer NOT NULL, title text NOT NULL, PRIMARY KEY (author_id, id))",
            "CREATE TABLE dy_documents (id bigserial PRIMARY KEY, content text)",
            "CREATE TABLE dy_replies (id bigserial PRIMARY KEY, title text, content text)",
            "CREATE TABLE dy_topics (id bigserial PRIMARY KEY, title text, updated_at timestamp NOT NULL DEFAULT '2000-01-01 00:00:00', lock_version integer NOT NULL DEFAULT 0)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

// ---- rekey ----------------------------------------------------------------------------

#[tokio::test]
async fn guide_rekey() {
    for db in databases("dy_rekey").await {
        let one = Person::new()
            .set(Person::first_name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let two = Person::new()
            .set(Person::first_name, "Mary")
            .create()
            .on(&db)
            .await
            .unwrap();
        let change = one.clone().change().rekey(Id::new(42));
        assert_eq!(change.attribute_was(Person::id), Some(one.id));
        assert_eq!(change.attribute(Person::id), Some(Id::new(42)));
        assert!(change.will_save_change_to(Person::id));
        let saved = change.update().on(&db).await.unwrap();
        assert_eq!(saved.id, Id::new(42));
        assert_eq!(
            Person::find(Id::new(42)).on(&db).await.unwrap().first_name,
            "David"
        );
        assert!(Person::find(one.id)
            .on(&db)
            .await
            .unwrap_err()
            .is_not_found());
        // The key of another row is a unique violation.
        let clash = two.change().rekey(Id::new(42)).update().on(&db).await;
        assert!(clash.unwrap_err().is_unique_violation());
    }
}

#[tokio::test]
async fn rekey_of_a_composite_key_takes_the_tuple() {
    for db in databases("dy_rekey_cpk").await {
        let book = Book::new()
            .set(Book::author_id, 3)
            .set(Book::id, 4)
            .set(Book::title, "t")
            .create()
            .on(&db)
            .await
            .unwrap();
        let change = book.clone().change().rekey((42, 42));
        assert_eq!(change.attribute_was(Book::id), Some(4));
        assert_eq!(change.attribute(Book::id), Some(42));
        assert_eq!(change.attribute(Book::author_id), Some(42));
        let saved = change.update().on(&db).await.unwrap();
        assert_eq!((saved.author_id, saved.id), (42, 42));
        assert!(Book::find((3, 4)).on(&db).await.unwrap_err().is_not_found());
    }
}

// ---- changesets survive a rolled-back write -------------------------------------------

#[tokio::test]
async fn a_changeset_cloned_before_a_rolled_back_write_still_holds_its_changes() {
    for db in databases("dy_rollback").await {
        let person = Person::new()
            .set(Person::first_name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let pending = person
            .clone()
            .change()
            .set(Person::first_name, "Ruby on Rails");
        let outcome: Result<()> = db
            .transaction(async |tx| {
                pending.clone().update().on(tx).await?;
                tx.set_rollback_only();
                Ok(())
            })
            .await;
        outcome.unwrap();
        // The row did not change; the changeset still reports the change.
        assert_eq!(
            Person::find(person.id).on(&db).await.unwrap().first_name,
            "David"
        );
        assert_eq!(
            pending.attribute_change(Person::first_name),
            Some((Some("David".to_owned()), Some("Ruby on Rails".to_owned())))
        );
    }
}

#[tokio::test]
async fn guide_rolled_back() {
    for db in databases("dy_rolled_back").await {
        let topic = Topic::new()
            .set(Topic::title, "The Fifth Topic")
            .create()
            .on(&db)
            .await
            .unwrap();
        // Two saves in one transaction, rolled back.
        let saved = db
            .transaction(async |tx| {
                let first = topic
                    .clone()
                    .change()
                    .set(Topic::title, Some("Ruby on Rails".to_owned()))
                    .update_saved()
                    .on(tx)
                    .await?;
                let second = Clone::clone(&*first)
                    .change()
                    .set(Topic::title, Some("Another Title".to_owned()))
                    .update_saved()
                    .on(tx)
                    .await?;
                tx.set_rollback_only();
                Ok::<_, Error>(first.and_then(second))
            })
            .await
            .unwrap();
        assert_eq!(
            Topic::find(topic.id).on(&db).await.unwrap().title,
            Some("The Fifth Topic".to_owned())
        );
        // The record is dirty again, with the earlier `was` and the later `now`.
        let dirty = saved.rolled_back(topic.clone());
        assert_eq!(
            dirty.attribute_change(Topic::title),
            Some((
                Some("The Fifth Topic".to_owned()),
                Some("Another Title".to_owned())
            ))
        );
        // `topic.save` after the rollback.
        let retried = dirty.update_saved().on(&db).await.unwrap();
        assert_eq!(
            retried.saved_change_to(Topic::title),
            Some((
                Some("The Fifth Topic".to_owned()),
                Some("Another Title".to_owned())
            ))
        );
        assert_eq!(
            Topic::find(topic.id).on(&db).await.unwrap().title,
            Some("Another Title".to_owned())
        );
        // A write put back where it began is no change at all.
        let topic = Topic::find(topic.id).on(&db).await.unwrap();
        let back = db
            .transaction(async |tx| {
                let there = topic
                    .clone()
                    .change()
                    .set(Topic::title, Some("Elsewhere".to_owned()))
                    .update_saved()
                    .on(tx)
                    .await?;
                let again = Clone::clone(&*there)
                    .change()
                    .set(Topic::title, topic.title.clone())
                    .update_saved()
                    .on(tx)
                    .await?;
                Ok::<_, Error>(there.and_then(again))
            })
            .await
            .unwrap();
        assert!(back.saved_change_to(Topic::title).is_none());
    }
}

// ---- create-shape changes --------------------------------------------------------------

#[tokio::test]
async fn a_create_shape_reports_what_it_would_change() {
    let shape = Parent::new().set(Parent::name, "DHH");
    assert!(shape.will_save_change_to(Parent::name));
    assert!(!shape.will_save_change_to(Parent::id));
    assert_eq!(
        shape.attribute_change(Parent::name),
        Some((None, Some("DHH".to_owned())))
    );
    assert_eq!(shape.changes().len(), 1);
    for db in databases("dy_shape").await {
        let saved = Parent::new()
            .set(Parent::name, "DHH")
            .create_saved()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            saved.saved_change_to(Parent::name),
            Some((None, Some("DHH".to_owned())))
        );
    }
}

// ---- association changes ---------------------------------------------------------------

#[tokio::test]
async fn association_changed_reads_the_foreign_key() {
    for db in databases("dy_assoc").await {
        let a = Parent::new()
            .set(Parent::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        let b = Parent::new()
            .set(Parent::name, "b")
            .create()
            .on(&db)
            .await
            .unwrap();
        let node = Node::new()
            .set(Node::name, "n")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(!node.clone().change().association_changed(Node::parent));
        assert!(node
            .clone()
            .change()
            .set(Node::parent_id, Some(a.id))
            .association_changed(Node::parent));
        let saved = node
            .assoc(Node::parent)
            .set_saved(&a)
            .on(&db)
            .await
            .unwrap();
        assert!(saved.association_previously_changed(Node::parent));
        let same = saved
            .into_record()
            .assoc(Node::parent)
            .set_saved(&a)
            .on(&db)
            .await
            .unwrap();
        assert!(!same.association_previously_changed(Node::parent));
        let moved = same
            .into_record()
            .assoc(Node::parent)
            .set_saved(&b)
            .on(&db)
            .await
            .unwrap();
        assert!(moved.association_previously_changed(Node::parent));
    }
}

// ---- touch_saved -----------------------------------------------------------------------

#[tokio::test]
async fn touch_saved_reports_the_stamp_and_the_lock_version() {
    for db in databases("dy_touch").await {
        let topic = Topic::new()
            .set(Topic::title, "t")
            .create()
            .on(&db)
            .await
            .unwrap();
        let pending = topic
            .clone()
            .change()
            .set(Topic::title, Some("other".to_owned()));
        let saved = topic.touch_saved().on(&db).await.unwrap();
        let mut names: Vec<_> = saved
            .saved_changes()
            .iter()
            .map(|c| c.column().name())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["lock_version", "updated_at"]);
        // The touch did not write the pending title, and the changeset still holds it.
        assert_eq!(saved.title, Some("t".to_owned()));
        assert!(pending.will_save_change_to(Topic::title));
    }
}

// ---- like escape character -------------------------------------------------------------

#[allow(
    clippy::unused_async,
    reason = "callers await it, like the other async test helpers"
)]
async fn sanitize_checks() {
    use loco_orm::sanitize_like;
    assert_eq!(sanitize_like("100%", '\\'), "100\\%");
    assert_eq!(
        sanitize_like("snake_cased_string", '!'),
        "snake!_cased!_string"
    );
    assert_eq!(sanitize_like("great!", '!'), "great!!");
    // A wildcard as the escape character escapes itself and the other wildcard.
    assert_eq!(sanitize_like("1_000%", '_'), "1__000_%");
    assert_eq!(sanitize_like("1_000%", '%'), "1%_000%%");
}

async fn like_checks() {
    for db in databases("dy_like").await {
        for name in ["50% off", "50x off", "snake_case", "snakeXcase"] {
            Parent::new()
                .set(Parent::name, name)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let hits =
            |term: &str| Parent::query().filter(Parent::name.like(LikePattern::literal(term, '!')));
        let percent = hits("50% off")
            .order(Parent::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(percent.len(), 1);
        assert_eq!(percent[0].name, "50% off");
        let under = hits("snake_case")
            .order(Parent::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(under.len(), 1);
        assert_eq!(under[0].name, "snake_case");
    }
}

// ---- optimizer hints --------------------------------------------------------------------

#[allow(
    clippy::unused_async,
    reason = "callers await it, like the other async test helpers"
)]
async fn hints_checks() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = Parent::query()
            .optimizer_hints("**//BADHINT//**")
            .to_sql(dialect)
            .unwrap();
        assert!(sql.starts_with("SELECT /*+ ** //BADHINT// ** */ "), "{sql}");
        let sql = Parent::query()
            .optimizer_hints("/*+ BADHINT */")
            .to_sql(dialect)
            .unwrap();
        assert!(sql.starts_with("SELECT /*+ BADHINT */ "), "{sql}");
        // A repeated hint is written once, also across a merge, and several are joined by a space.
        let merged = Parent::query()
            .optimizer_hints("OMGHINT")
            .merge(Parent::query().optimizer_hints("OMGHINT"))
            .optimizer_hints("OTHER")
            .to_sql(dialect)
            .unwrap();
        assert!(
            merged.starts_with("SELECT /*+ OMGHINT OTHER */ "),
            "{merged}"
        );
        assert_eq!(merged.matches("OMGHINT").count(), 1);
    }
}

#[tokio::test]
async fn a_hinted_query_still_runs() {
    for db in databases("dy_hint").await {
        Parent::new()
            .set(Parent::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        let rows = Parent::query()
            .optimizer_hints("NO_INDEX(dy_parents)")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
    }
}

// ---- raw connection ---------------------------------------------------------------------

fn listen(db: &Db) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
    seen
}

fn control(seen: &std::sync::Mutex<Vec<String>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
        .into_iter()
        .filter(|s| s.starts_with("BEGIN") || s == "COMMIT")
        .collect()
}

#[tokio::test]
async fn guide_raw_connection() {
    for db in databases("dy_raw").await {
        let seen = listen(&db);
        // An empty block sends nothing while transactions are lazy.
        db.transaction::<_, _, Error>(async |_| Ok(()))
            .await
            .unwrap();
        assert!(control(&seen).is_empty());
        // Inside a block, the connection needs the transaction to exist first.
        db.transaction::<_, _, Error>(async |tx| {
            let raw = tx.raw_connection().await?;
            raw.execute("SELECT 1").await?;
            Ok(())
        })
        .await
        .unwrap();
        let sent = control(&seen);
        assert!(
            sent.first().is_some_and(|s| s.starts_with("BEGIN")),
            "{sent:?}"
        );
        assert_eq!(sent.last().map(String::as_str), Some("COMMIT"));
        // Taking the connection from the pool turns lazy transactions off.
        let _connection = db.raw_connection();
        db.transaction::<_, _, Error>(async |_| Ok(()))
            .await
            .unwrap();
        let eager = control(&seen);
        assert_eq!(eager.len(), 2, "{eager:?}");
        // Until they are switched back on.
        db.enable_lazy_transactions();
        db.transaction::<_, _, Error>(async |_| Ok(()))
            .await
            .unwrap();
        assert!(control(&seen).is_empty());
    }
}

// ---- serialized JSON over a text column --------------------------------------------------

#[tokio::test]
async fn a_json_document_in_a_text_column_plucks_back_typed() {
    for db in databases("dy_json").await {
        let document: std::collections::BTreeMap<String, String> =
            [("foo".to_owned(), "bar".to_owned())].into();
        let stored = Document::new()
            .set(Document::content, Some(Json(document.clone())))
            .create()
            .on(&db)
            .await
            .unwrap();
        let plucked = Document::query()
            .filter(Document::id.eq(stored.id))
            .select(Document::content)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(plucked, vec![Some(Json(document))]);
    }
}

// ---- unique with a scope column ----------------------------------------------------------

#[tokio::test]
async fn unique_scoped_by_a_column_rejects_the_same_pair_only() {
    for db in databases("dy_scope").await {
        Reply::new()
            .set(Reply::title, "r1")
            .set(Reply::content, "hello world")
            .create()
            .on(&db)
            .await
            .unwrap();
        let again = Reply::new()
            .set(Reply::title, "r1")
            .set(Reply::content, "hello world")
            .create()
            .on(&db)
            .await;
        let Err(Error::Validation(errors)) = again else {
            panic!("the same title and content must fail validation: {again:?}");
        };
        assert_eq!(errors.full_messages(), ["Content has already been taken"]);
        // Another scope value is another set of rows.
        Reply::new()
            .set(Reply::title, "r2")
            .set(Reply::content, "hello world")
            .create()
            .on(&db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn guide_hints_and_like() {
    hints_checks().await;
    like_checks().await;
    sanitize_checks().await;
}

// ---- timestamps with an index ----------------------------------------------------------

#[tokio::test]
async fn timestamps_index_creates_one_index_per_column() {
    use loco_orm::migrate::prelude::*;
    use loco_orm::migrate::{Direction, Migrations, Migrator};
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let db = common::sqlite().await;
        let plan = Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "m",
                common::F(|s: &mut Schema| {
                    s.create_table("foos", |t| {
                        t.timestamps().null().index();
                    });
                }),
            ),
        )
        .plan(Direction::Up, dialect)
        .unwrap();
        let indexes: Vec<&String> = plan
            .iter()
            .filter(|l| l.starts_with("CREATE INDEX"))
            .collect();
        assert_eq!(indexes.len(), 2, "{plan:?}");
        assert!(
            indexes[0].contains(r#""index_foos_on_created_at""#),
            "{plan:?}"
        );
        assert!(
            indexes[1].contains(r#""index_foos_on_updated_at""#),
            "{plan:?}"
        );
    }
}
