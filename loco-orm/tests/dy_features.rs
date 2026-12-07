//! Unit DY (D240): dirty-tracking remainders (`rekey`, cloneable changesets, create-shape
//! changes, association changes, `touch_saved`) and the small query features. Behaviour runs on
//! SQLite always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §131.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

/// `Person`: a lock version, a name, no timestamps.
#[model(table = "dy_people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    #[lock_version]
    pub lock_version: i32,
}

/// `Parent`: a plain target.
#[model(table = "dy_parents")]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

/// `Node`: `belongs_to :parent`.
#[model(table = "dy_nodes")]
#[belongs_to(parent: Parent, foreign_key = parent_id)]
pub struct Node {
    pub id: Id<Node>,
    pub parent_id: Option<Id<Parent>>,
    pub name: String,
}

/// `Cpk::Book`: a composite key `(author_id, id)`.
#[model(table = "dy_books", key = (author_id, id))]
pub struct Book {
    pub author_id: i32,
    pub id: i32,
    pub title: String,
}

/// `Topic`: a title and a timestamp pair.
#[model(table = "dy_topics")]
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
            "CREATE TABLE dy_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00', lock_version INTEGER NOT NULL DEFAULT 0)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE dy_people (id bigserial PRIMARY KEY, first_name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)",
            "CREATE TABLE dy_parents (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE dy_nodes (id bigserial PRIMARY KEY, parent_id bigint, name text NOT NULL)",
            "CREATE TABLE dy_books (author_id integer NOT NULL, id integer NOT NULL, title text NOT NULL, PRIMARY KEY (author_id, id))",
            "CREATE TABLE dy_topics (id bigserial PRIMARY KEY, title text, updated_at timestamp NOT NULL DEFAULT '2000-01-01 00:00:00', lock_version integer NOT NULL DEFAULT 0)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

// ---- rekey ----------------------------------------------------------------------------

#[tokio::test]
async fn rekey_writes_the_new_key_where_the_stored_one() {
    for db in databases("dy_rekey").await {
        let one = Person::new().first_name("David").create(&db).await.unwrap();
        let two = Person::new().first_name("Mary").create(&db).await.unwrap();
        let change = one.clone().change().rekey(Id::new(42));
        assert_eq!(change.attribute_was(Person::id), Some(one.id));
        assert_eq!(change.attribute(Person::id), Some(Id::new(42)));
        assert!(change.will_save_change_to(Person::id));
        let saved = change.update(&db).await.unwrap();
        assert_eq!(saved.id, Id::new(42));
        assert!(Person::find(Id::new(42), &db).await.is_ok());
        assert!(Person::find(one.id, &db).await.unwrap_err().is_not_found());
        // The key of another row is a unique violation.
        let clash = two.change().rekey(Id::new(42)).update(&db).await;
        assert!(clash.unwrap_err().is_unique_violation());
    }
}

#[tokio::test]
async fn rekey_of_a_composite_key_takes_the_tuple() {
    for db in databases("dy_rekey_cpk").await {
        let book = Book::new().author_id(3).id(4).title("t").create(&db).await.unwrap();
        let change = book.clone().change().rekey((42, 42));
        assert_eq!(change.attribute_was(Book::id), Some(4));
        assert_eq!(change.attribute(Book::id), Some(42));
        assert_eq!(change.attribute(Book::author_id), Some(42));
        let saved = change.update(&db).await.unwrap();
        assert_eq!((saved.author_id, saved.id), (42, 42));
        assert!(Book::find((3, 4), &db).await.unwrap_err().is_not_found());
    }
}

// ---- changesets survive a rolled-back write -------------------------------------------

#[tokio::test]
async fn a_changeset_cloned_before_a_rolled_back_write_still_holds_its_changes() {
    for db in databases("dy_rollback").await {
        let person = Person::new().first_name("David").create(&db).await.unwrap();
        let pending = person.clone().change().first_name("Ruby on Rails");
        let outcome: Result<()> = db
            .transaction(async |tx| {
                pending.clone().update(tx).await?;
                tx.set_rollback_only();
                Ok(())
            })
            .await;
        outcome.unwrap();
        // The row did not change; the changeset still reports the change.
        assert_eq!(
            Person::find(person.id, &db).await.unwrap().first_name,
            "David"
        );
        assert_eq!(
            pending.attribute_change(Person::first_name),
            Some((Some("David".to_owned()), Some("Ruby on Rails".to_owned())))
        );
        // The retry saves and reports the same pair.
        let saved = pending.update_saved(&db).await.unwrap();
        assert_eq!(
            saved.saved_change_to(Person::first_name),
            Some((Some("David".to_owned()), Some("Ruby on Rails".to_owned())))
        );
    }
}

// ---- create-shape changes --------------------------------------------------------------

#[tokio::test]
async fn a_create_shape_reports_what_it_would_change() {
    let shape = Parent::new().name("DHH");
    assert!(shape.will_save_change_to(Parent::name));
    assert!(!shape.will_save_change_to(Parent::id));
    assert_eq!(
        shape.attribute_change(Parent::name),
        Some((None, Some("DHH".to_owned())))
    );
    assert_eq!(shape.changes().len(), 1);
    for db in databases("dy_shape").await {
        let saved = Parent::new().name("DHH").create_saved(&db).await.unwrap();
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
        let a = Parent::new().name("a").create(&db).await.unwrap();
        let b = Parent::new().name("b").create(&db).await.unwrap();
        let node = Node::new().name("n").create(&db).await.unwrap();
        assert!(!node.clone().change().association_changed(Node::parent));
        assert!(node
            .clone()
            .change()
            .parent_id(Some(a.id))
            .association_changed(Node::parent));
        let saved = node.assoc(Node::parent).set_saved(&a, &db).await.unwrap();
        assert!(saved.association_previously_changed(Node::parent));
        let same = saved.into_record().assoc(Node::parent).set_saved(&a, &db).await.unwrap();
        assert!(!same.association_previously_changed(Node::parent));
        let moved = same.into_record().assoc(Node::parent).set_saved(&b, &db).await.unwrap();
        assert!(moved.association_previously_changed(Node::parent));
    }
}

// ---- touch_saved -----------------------------------------------------------------------

#[tokio::test]
async fn touch_saved_reports_the_stamp_and_the_lock_version() {
    for db in databases("dy_touch").await {
        let topic = Topic::new().title("t").create(&db).await.unwrap();
        let pending = topic.clone().change().title(Some("other".to_owned()));
        let saved = topic.touch_saved(&db).await.unwrap();
        let mut names: Vec<_> = saved.saved_changes().iter().map(|c| c.column().name()).collect();
        names.sort_unstable();
        assert_eq!(names, ["lock_version", "updated_at"]);
        // The touch did not write the pending title, and the changeset still holds it.
        assert_eq!(saved.title, Some("t".to_owned()));
        assert!(pending.will_save_change_to(Topic::title));
    }
}
