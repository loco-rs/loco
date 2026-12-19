//! Unit HY (D260): `belongs_to .. required`. A save checks in its validation phase that the
//! parent exists ("Parent must exist"), by one `SELECT` when the key is new or changed and by none
//! when it did not move (`required = always` looks anyway). SQLite always, Postgres when
//! `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, Graph};

#[model(table_name = "hr_parents")]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

/// `belongs_to :parent, required: true`.
#[model(table_name = "hr_ships")]
#[belongs_to(parent: Parent, foreign_key = parent_id, required)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub parent_id: Option<Id<Parent>>,
}

/// The same with `belongs_to_required_validates_foreign_key = true`.
#[model(table_name = "hr_ships")]
#[belongs_to(parent: Parent, foreign_key = parent_id, required = always)]
pub struct Strict {
    pub id: Id<Strict>,
    pub name: Option<String>,
    pub parent_id: Option<Id<Parent>>,
}

/// `belongs_to :parent, -> { where(name: "Open") }, required: true`: a parent the scope hides is missing.
#[model(table_name = "hr_ships")]
#[belongs_to(parent: Parent, foreign_key = parent_id, required, scope = |q| q.filter(Parent::name.eq("Open")))]
pub struct Scoped {
    pub id: Id<Scoped>,
    pub name: Option<String>,
    pub parent_id: Option<Id<Parent>>,
}

#[model(table_name = "hr_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i32,
    pub id: i32,
}

/// A composite foreign key `(shop_id, order_id)`.
#[model(table_name = "hr_lines")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id), required)]
pub struct Line {
    pub id: Id<Line>,
    pub shop_id: Option<i32>,
    pub order_id: Option<i32>,
    pub title: Option<String>,
}

#[model(table_name = "hr_cats")]
pub struct Cat {
    pub id: Id<Cat>,
}

#[model(table_name = "hr_dogs")]
pub struct Dog {
    pub id: Id<Dog>,
}

/// `belongs_to :subject, polymorphic: true, required: true`.
#[model(table_name = "hr_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: Option<String>,
    #[polymorphic(Cat, Dog, required)]
    pub subject: TagSubject,
}

/// `#[polymorphic(.., required = false)]` turns the rule off again: no lookup, no error.
#[model(table_name = "hr_opt_tags")]
pub struct OptTag {
    pub id: Id<OptTag>,
    #[polymorphic(Cat, Dog, required = false)]
    pub subject: OptTagSubject,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE hr_parents (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE hr_ships (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, parent_id INTEGER)",
            "CREATE TABLE hr_orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE hr_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER, order_id INTEGER, title TEXT)",
            "CREATE TABLE hr_cats (id INTEGER PRIMARY KEY AUTOINCREMENT)",
            "CREATE TABLE hr_dogs (id INTEGER PRIMARY KEY AUTOINCREMENT)",
            "CREATE TABLE hr_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT, subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)",
            "CREATE TABLE hr_opt_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE hr_parents (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE hr_ships (id bigserial PRIMARY KEY, name text, parent_id bigint)",
            "CREATE TABLE hr_orders (shop_id integer NOT NULL, id integer NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE hr_lines (id bigserial PRIMARY KEY, shop_id integer, order_id integer, title text)",
            "CREATE TABLE hr_cats (id bigserial PRIMARY KEY)",
            "CREATE TABLE hr_dogs (id bigserial PRIMARY KEY)",
            "CREATE TABLE hr_tags (id bigserial PRIMARY KEY, label text, subject_type text NOT NULL, subject_id bigint NOT NULL)",
            "CREATE TABLE hr_opt_tags (id bigserial PRIMARY KEY, subject_type text NOT NULL, subject_id bigint NOT NULL)",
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

/// The `SELECT`/`INSERT`/`UPDATE` statements sent since the last call, by their verb and table.
fn listen(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
    seen
}

fn verbs(seen: &Mutex<Vec<String>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
        .into_iter()
        .filter_map(|sql| {
            let verb = sql.split_whitespace().next()?.to_owned();
            let table = [
                "hr_parents",
                "hr_ships",
                "hr_orders",
                "hr_lines",
                "hr_cats",
                "hr_dogs",
                "hr_opt_tags",
                "hr_tags",
            ]
            .into_iter()
            .find(|t| sql.contains(t))?;
            matches!(verb.as_str(), "SELECT" | "INSERT" | "UPDATE")
                .then(|| format!("{verb} {table}"))
        })
        .collect()
}

fn messages(error: &Error) -> Vec<String> {
    match error {
        Error::Validation(errors) => errors.full_messages(),
        other => panic!("not a validation error: {other}"),
    }
}

#[tokio::test]
async fn a_missing_parent_is_must_exist() {
    for db in databases("hr_missing").await {
        let seen = listen(&db);
        // No such parent: the row is not written.
        let error = Ship::new()
            .set(Ship::name, "Medusa")
            .set(Ship::parent_id, Some(Id::new(99)))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Parent must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_parents"]);
        assert_eq!(Ship::query().count().on(&db).await.unwrap(), 0);
        verbs(&seen);
        // A NULL key is missing without asking the database.
        let error = Ship::new()
            .set(Ship::name, "Medusa")
            .set(Ship::parent_id, None)
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Parent must exist"]);
        assert!(verbs(&seen).is_empty());
    }
}

#[tokio::test]
async fn the_parent_is_looked_up_only_when_the_key_is_new_or_changed() {
    for db in databases("hr_lookup").await {
        let david = Parent::new()
            .set(Parent::name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let jamis = Parent::new()
            .set(Parent::name, "Jamis")
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = listen(&db);
        // A new record: the parent first, then the row.
        let ship = Ship::new()
            .set(Ship::name, "Medusa")
            .set(Ship::parent_id, Some(david.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_parents", "INSERT hr_ships"]);
        // An unrelated change sends no parent lookup.
        let ship = ship
            .change()
            .set(Ship::name, "Leviathan")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["UPDATE hr_ships"]);
        // Setting the key to the value it already holds is no change: no lookup, no statement.
        let ship = ship
            .change()
            .set(Ship::parent_id, Some(david.id))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), Vec::<String>::new());
        // A key change looks the new parent up.
        let ship = ship
            .change()
            .set(Ship::parent_id, Some(jamis.id))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_parents", "UPDATE hr_ships"]);
        // Setting the key to a missing parent fails and writes nothing.
        let error = ship
            .clone()
            .change()
            .set(Ship::parent_id, Some(Id::new(99)))
            .update()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Parent must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_parents"]);
        // `skip_validation` (Rails `save(validate: false)`) runs no rule at all.
        let ship = Ship::find(ship.id).on(&db).await.unwrap();
        verbs(&seen);
        ship.change()
            .set(Ship::parent_id, Some(Id::new(99)))
            .skip_validation()
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["UPDATE hr_ships"]);
    }
}

#[tokio::test]
async fn always_looks_the_unchanged_parent_up_too() {
    for db in databases("hr_always").await {
        let david = Parent::new()
            .set(Parent::name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let ship = Strict::new()
            .set(Strict::name, "Medusa")
            .set(Strict::parent_id, Some(david.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = listen(&db);
        ship.change()
            .set(Strict::name, "Leviathan")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_parents", "UPDATE hr_ships"]);
    }
}

#[tokio::test]
async fn validate_with_asks_only_after_a_key_change() {
    for db in databases("hr_validate").await {
        let david = Parent::new()
            .set(Parent::name, "David")
            .create()
            .on(&db)
            .await
            .unwrap();
        let ship = Ship::new()
            .set(Ship::name, "Medusa")
            .set(Ship::parent_id, Some(david.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = listen(&db);
        ship.clone()
            .change()
            .set(Ship::name, "Leviathan")
            .validate_with()
            .on(&db)
            .await
            .unwrap();
        assert!(verbs(&seen).is_empty());
        let error = ship
            .change()
            .set(Ship::parent_id, Some(Id::new(99)))
            .validate_with()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Parent must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_parents"]);
    }
}

#[tokio::test]
async fn a_parent_attached_in_the_same_graph_exists_by_the_time_the_child_is_checked() {
    for db in databases("hr_graph").await {
        // The child's key is not set when the graph is built; the parent is written first.
        let ship = Graph::create(Ship::new().set(Ship::name, "Revenge"))
            .belongs_to(Ship::parent, Parent::new().set(Parent::name, "Teach"))
            .save()
            .on(&db)
            .await
            .unwrap();
        assert!(ship.parent_id.is_some());
        assert_eq!(Parent::query().count().on(&db).await.unwrap(), 1);
    }
}

#[tokio::test]
async fn a_composite_foreign_key_is_looked_up_by_every_column() {
    for db in databases("hr_composite").await {
        Order::new()
            .set(Order::shop_id, 1)
            .set(Order::id, 2)
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = listen(&db);
        let line = Line::new()
            .set(Line::shop_id, Some(1))
            .set(Line::order_id, Some(2))
            .set(Line::title, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_orders", "INSERT hr_lines"]);
        // Unchanged key columns: no lookup.
        let line = line
            .change()
            .set(Line::title, "b")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["UPDATE hr_lines"]);
        // One column of the key changes: the pair no longer names an order.
        let error = line
            .clone()
            .change()
            .set(Line::order_id, Some(999_999))
            .validate_with()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Order must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_orders"]);
        // One NULL component is missing without a statement.
        let error = line
            .change()
            .set(Line::order_id, None)
            .validate_with()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Order must exist"]);
        assert!(verbs(&seen).is_empty());
    }
}

#[tokio::test]
async fn the_relation_scope_narrows_the_parent() {
    for db in databases("hr_scope").await {
        let open = Parent::new()
            .set(Parent::name, "Open")
            .create()
            .on(&db)
            .await
            .unwrap();
        let shut = Parent::new()
            .set(Parent::name, "Shut")
            .create()
            .on(&db)
            .await
            .unwrap();
        Scoped::new()
            .set(Scoped::name, "a")
            .set(Scoped::parent_id, Some(open.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        let error = Scoped::new()
            .set(Scoped::name, "b")
            .set(Scoped::parent_id, Some(shut.id))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Parent must exist"]);
    }
}

#[tokio::test]
async fn a_polymorphic_target_must_exist_in_the_table_its_type_names() {
    for db in databases("hr_morph").await {
        let cat = Cat::new().create().on(&db).await.unwrap();
        let seen = listen(&db);
        // A missing target: nothing is written.
        let error = Tag::new()
            .set(Tag::label, "a")
            .set(Tag::subject, TagSubject::from(Id::<Cat>::new(99)))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Subject must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_cats"]);
        assert_eq!(Tag::query().count().on(&db).await.unwrap(), 0);
        verbs(&seen);
        // An existing target: the lookup, then the row.
        let tag = Tag::new()
            .set(Tag::label, "a")
            .set(Tag::subject, TagSubject::from(cat.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_cats", "INSERT hr_tags"]);
        // An unrelated change sends no lookup.
        let tag = tag
            .change()
            .set(Tag::label, "b")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["UPDATE hr_tags"]);
        // The type changes to a table that has no row of that id: the target is looked up in
        // the table the new type names.
        let error = tag
            .change()
            .set(
                Tag::subject,
                TagSubject::from(Id::<Dog>::new(*cat.id.get())),
            )
            .update()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(messages(&error), ["Subject must exist"]);
        assert_eq!(verbs(&seen), ["SELECT hr_dogs"]);
    }
}

/// Rails `attribute_changed?`: setting the value a column already holds is no change, so it
/// sends no lookup; a changed type with the same key value is a change on its own.
#[tokio::test]
async fn a_polymorphic_lookup_follows_the_type_even_when_the_key_value_is_the_same() {
    for db in databases("hr_morph_same").await {
        let cat = Cat::new().create().on(&db).await.unwrap();
        let dog = Dog::new().create().on(&db).await.unwrap();
        assert_eq!(*cat.id.get(), *dog.id.get());
        let tag = Tag::new()
            .set(Tag::label, "a")
            .set(Tag::subject, TagSubject::from(cat.id))
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = listen(&db);
        // The same type and key again: unchanged, so no lookup and no statement at all.
        let tag = tag
            .change()
            .set(Tag::subject, TagSubject::from(cat.id))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), Vec::<String>::new());
        // Only the type differs (both tables hold that id): the new table is looked up.
        let tag = tag
            .change()
            .set(Tag::subject, TagSubject::from(dog.id))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["SELECT hr_dogs", "UPDATE hr_tags"]);
        assert_eq!(tag.subject, TagSubject::from(dog.id));
    }
}

/// A polymorphic target attached in the same graph is written first, so the lookup of the
/// required reference finds it.
#[tokio::test]
async fn a_polymorphic_target_attached_in_the_same_graph_exists_when_the_tag_is_checked() {
    for db in databases("hr_morph_graph").await {
        let tag = Graph::create(Tag::new().set(Tag::label, "g"))
            .belongs_to_morph(Tag::subject, Cat::new())
            .save()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(Cat::query().count().on(&db).await.unwrap(), 1);
        assert_eq!(tag.label.as_deref(), Some("g"));
    }
}

#[tokio::test]
async fn morph_to_required_false_checks_nothing() {
    for db in databases("hr_morph_off").await {
        let seen = listen(&db);
        let tag = OptTag::new()
            .set(OptTag::subject, OptTagSubject::from(Id::<Cat>::new(404)))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&seen), ["INSERT hr_opt_tags"]);
        assert_eq!(tag.subject, OptTagSubject::from(Id::<Cat>::new(404)));
    }
}
